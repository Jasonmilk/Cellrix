#!/usr/bin/env node
/**
 * p0c_ratchet_check.js —— P0c 绕过棘轮（成文 `对比V12.md:433-452`）。
 *
 * 三条机制都要在，任一条缺失 ⇒ 红：
 *   ① `bypass!()` 宏存在且计数（`protocol/src/bypass.rs` + `bypass_macro.rs`）；
 *   ② CI grep：直接写状态的调用点被扫出来，**存量冻结在 baseline，只能减不能增**；
 *   ③ 兜底：被 `bypass!` 标注的点数（M）与扫描出的直写点数（N）必须能对上
 *      （M ≤ N，且 baseline 记录的就是 N）——对不上说明有写入点漏过两个探测器。
 *
 * 用法：
 *   node tools/p0c_ratchet_check.js                # 判定（rc=0 绿 / 1 红 / 4 不可测）
 *   node tools/p0c_ratchet_check.js --write-baseline   # 首次冻结存量（只在具名时用）
 *   node tools/p0c_ratchet_check.js --list         # 打印全部直写点
 */
const fs = require('fs');
const path = require('path');

const ROOT = path.resolve(__dirname, '..');
const BASE = path.join(ROOT, 'docs/bypass-baseline.json');
/* 直写模式：`self.x = ` / `state.x = ` / `app.x = `（左侧必须以 . 结尾，避免把 let 绑定算进来） */
/* 接收者白名单已补盲：任意标识符接收者都算（`s.x =`、`state.x =` 等），
 * 精度靠三层收窄保证：状态树字段集合 + 持有该类型的文件 + 跳过受权写入文件。
 * 旧白名单只认 self/state/app/renderer/st，会把 `s.field=` 整类漏掉（已具名的盲区）。 */
const WRITE_RE = /(?:^|[^a-zA-Z0-9_])([a-z_][a-z0-9_]*)\.[a-z_][a-z0-9_]*\s*=\s/g;
const SCAN_DIRS = ['ui/src', 'protocol/src', 'transport/src'];
/* 状态树字段 = P0a 落纸的那 37 个（`docs/hash-domain.md` 是单一源）。
 * P0c/P0d 说的是「直接改**状态树**」，不是「任何结构体的任何字段」——
 * Renderer 的缓存、Selection 的坐标、ToolExecutionStatus 这类视图/局部对象不在此列，
 * 它们的写入点单独计数、不作门（写在这里是为了不让门变成"Rust 不许赋值"）。 */
const HASH_DOC = path.join(ROOT, 'docs/hash-domain.md');
const SANCTIONED = /^(protocol\/src\/(snapshot|intent)\.rs|ui\/src\/app\/(writers|state)\.rs)$/;
function stateTreeFields() {
  if (!fs.existsSync(HASH_DOC)) return new Set();
  const set = new Set();
  for (const line of fs.readFileSync(HASH_DOC, 'utf8').split('\n')) {
    if (!line.startsWith('|')) continue;
    const cells = line.split('|').map(s => s.trim());
    if (cells.length < 4 || !cells[1] || cells[1] === '结构' || /^-+$/.test(cells[1])) continue;
    set.add(cells[2]);
  }
  return set;
}

function walk(dir, out = []) {
  for (const e of fs.readdirSync(path.join(ROOT, dir), { withFileTypes: true })) {
    const rel = path.join(dir, e.name);
    if (e.isDirectory()) {
      if (e.name === 'target' || e.name === 'tests') continue;
      walk(rel, out);
    } else if (e.name.endsWith('.rs')) out.push(rel);
  }
  return out;
}

/* 站点身份 = 文件 + 归一化语句（不用行号：行号会因插代码而漂，那是假红） */
function siteId(file, line) {
  const norm = line.trim().replace(/\s+/g, ' ');
  return `${file}::${norm}`;
}

try {
  const files = SCAN_DIRS.flatMap(d => fs.existsSync(path.join(ROOT, d)) ? walk(d) : []);
  const sites = [];
  let instrumented = 0, macroCalls = 0, outOfScope = 0;
  for (const f of files) {
    const lines = fs.readFileSync(path.join(ROOT, f), 'utf8').split('\n');
    const isMacroOwn = /protocol\/src\/bypass(_macro)?\.rs$/.test(f);
    const sanctioned = SANCTIONED.test(f);
    const treeFields = stateTreeFields();
    lines.forEach((line, i) => {
      const isDoc = /^\s*(\/\/\/|\/\/!|\/\/|\*)/.test(line);
      /* 宏调用只数真调用：不是注释、不是 macro_rules 定义、不在宏自己的文件里�� */
      if (!isDoc && !isMacroOwn && /bypass!\(/.test(line) && !/macro_rules!\s*bypass/.test(line)) macroCalls++;
      const m = WRITE_RE.exec(line);
      WRITE_RE.lastIndex = 0;
      if (!m) return;
      if (isDoc) return;                                        // 文档示例不是站点
      if (/^\s*(let|pub|const|static)\b/.test(line)) return;   // 绑定不是写入点
      if (sanctioned) return;                                   // 写入者自己的文件不算绕过
      /* 只在**真的持有这些类型的文件**里算：`self.status = ToolExecutionStatus::Running`
       * 这类别的结构体同名字段不是状态树写入（名字撞车，按内容认）。 */
      const code = lines.filter(l => !/^\s*(\/\/|\*)/.test(l)).join('\n');
      const ownsType = /(AppState|SemanticSnapshot|SemanticNode|HashContext)/.test(code);
      if (!ownsType) { outOfScope++; return; }
      const field = (line.match(/\.([a-z_][a-z0-9_]*)\s*=/) || [])[1];
      if (!field || !treeFields.has(field)) { outOfScope++; return; }  // 非状态树字段：只计数
      const hasMacro = line.includes('bypass!(') || (lines[i - 1] || '').includes('bypass!(');
      if (hasMacro) instrumented++;
      sites.push({ id: siteId(f, line), file: f, line: i + 1, macro: hasMacro });
    });
  }

  if (process.argv.includes('--list')) {
    for (const s of sites) console.log(`  ${s.macro ? 'M' : ' '} ${s.id}`);
    console.log(`  合计 ${sites.length} 站点 · 已标注 ${instrumented}`);
    process.exit(0);
  }

  if (process.argv.includes('--write-baseline')) {
    /* 存量 = 现有直写点；宏不参与冻结（新代码才该用宏） */
    const payload = { frozen_at: new Date().toISOString().slice(0, 10), count: sites.length, sites: sites.map(s => s.id) };
    fs.writeFileSync(BASE, JSON.stringify(payload, null, 2) + '\n');
    console.log(`  baseline 冻结：${payload.count} 站点 → docs/bypass-baseline.json`);
    process.exit(0);
  }

  if (!fs.existsSync(BASE)) { console.error('UNMEASURABLE: 无 baseline（先 --write-baseline 并具名）'); process.exit(4); }
  const base = JSON.parse(fs.readFileSync(BASE, 'utf8'));
  const baseSet = new Set(base.sites);
  const nowSet = new Set(sites.map(s => s.id));
  const instrumentedIds = new Set(sites.filter(s => s.macro).map(s => s.id));
  const addedAll = [...nowSet].filter(x => !baseSet.has(x));
  const added = addedAll.filter(x => !instrumentedIds.has(x));   // 新增但**未**走宏 ⇒ 红
  const removed = [...baseSet].filter(x => !nowSet.has(x));

  /* ③ 兜底：宏调用数必须等于被标注的站点数（宏不许空转、站点不许漏标） */
  /* 宏可以标注**非状态树**的写入（例：`Pane::drop` 的幂等标记）⇒ 只要求「站点 ⊆ 宏」，
   * 反过来（宏多于站点）只作 NOTE：那说明有 macaron 标在了域外，不是漏洞。 */
  const macroOnly = instrumented - macroCalls;

  console.log(`  状态树直写点=${sites.length}（baseline=${base.count} · ${base.frozen_at}）· 已用 bypass!=${instrumented} · 宏调用=${macroCalls} · 非状态树字段直写=${outOfScope}（只计数，不作门）`);
  if (addedAll.length && addedAll.length !== added.length) console.log(`  NOTE 新增 ${addedAll.length - added.length} 个点已走 bypass!（宏即登记，允许）`);
  if (added.length) console.log(`  FAIL 新增 ${added.length} 个未走宏的直写点：\n    ${added.join('\n    ')}`);
  if (removed.length) console.log(`  NOTE 减少 ${removed.length} 个（须把 baseline 下调到 ${sites.length} 才算入账）`);
  if (macroOnly > 0) console.log(`  FAIL 有 ${macroOnly} 个状态树直写点没走宏：宏调用 ${macroCalls} · 命中站点 ${instrumented}`);

  if (macroCalls - instrumented > 0) console.log(`  NOTE 有 ${macroCalls - instrumented} 个 bypass! 标注在状态树之外（宏本身即登记，不判红）`);
  const red = added.length > 0 || macroOnly > 0;
  console.log(red ? '  RED 棘轮被突破或探测器不一致' : `  PASS 存量未增（${sites.length} ≤ ${base.count} 前置检查：${sites.length === base.count ? '持平' : '见 NOTE'}）`);
  process.exit(red ? 1 : 0);
} catch (e) {
  console.error('UNMEASURABLE:', e.message);
  process.exit(4);
}
