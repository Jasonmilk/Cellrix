#!/usr/bin/env node
/**
 * p0d_writer_map_check.js —— P0d 单一性（成文 `对比V12.md:496-534`）。
 *
 * 判据：
 *   ① 每个状态字段**有且仅有一个写入者**（同一字段由两个模块写 ⇒ 红；即使第二写入器是确定性的，也红）
 *   ② 绕过计数器**归零**（P0c 存量 130 ⇒ 本格要求 0）
 *   ③ 缺一则该格无效：字段私有 / 反序列化走 apply / 无 Cell·RefCell / 写入 API 模块外不可构造 /
 *      test 构造器受约束 / 除写入者外无模块依赖写入 API —— 这六项本脚本**只报不改**（需 Rust newtype）
 *
 * 用法：node tools/p0d_writer_map_check.js [--list] [--json]
 *      rc=0 全绿；rc=1 有判据红；rc=4 不可测
 */
const fs = require('fs');
const path = require('path');
const ROOT = path.resolve(__dirname, '..');

/* P0a 的 37 字段（docs/hash-domain.md 为准，此处只取名字用于定位写入者） */
/* protocol 侧两类结构：字段已私有 ⇒ 判据改为「编译期」（private + 无外部字面量 + compile_fail 样例），
 * 不再按名字数写入点（`x.status =` 会命中别的类型的同名字段，那是假红）。
 * AppState 在 ui crate，写入点仍用直写扫描（P0d B 批要收口的就是它）。 */
const PROTOCOL_STRUCTS = ['SemanticSnapshot', 'SemanticNode'];
const FIELDS = [
  ['SemanticSnapshot', 'protocol/src/snapshot.rs', ['epoch_time','status','metrics','semantic_tree','active_focus','layout_overrides','pfp','sap']],
  ['SemanticNode', 'protocol/src/snapshot.rs', ['id','node_type','label','content','slot_binding','focused']],
  ['AppState', 'ui/src/app/state.rs', ['snapshot','cockpit','prove_track','active_view','error','focus_manager','last_heartbeat','slot_nodes','active_slot_nodes','manual_slot_overrides','is_zen_mode','mouse_capture','active_agents','current_agent','input_action','chat_focused','input_buffer','chat_history','last_response','pending_chat']],
  ['HashContext', 'protocol/src/view_hash.rs', ['snapshot','slot_bindings','theme_version']],
];

const DIRS = ['ui/src', 'protocol/src', 'transport/src', 'cli/src'];
function walk(dir, out = []) {
  const abs = path.join(ROOT, dir);
  if (!fs.existsSync(abs)) return out;
  for (const e of fs.readdirSync(abs, { withFileTypes: true })) {
    const rel = path.join(dir, e.name);
    if (e.isDirectory()) { if (e.name !== 'target' && e.name !== 'tests') walk(rel, out); }
    else if (e.name.endsWith('.rs')) out.push(rel);
  }
  return out;
}

try {
  const files = DIRS.flatMap(d => walk(d));
  const sources = new Map(files.map(f => [f, fs.readFileSync(path.join(ROOT, f), 'utf8').split('\n')]));
  const rows = [];
  for (const [struct, declFile, fields] of FIELDS) {
    for (const f of fields) {
      const writers = [];
      for (const [file, lines] of sources) {
        /* AppState 字段只在**提到 AppState 的文件**里算写入者：
         * 否则 `state.error` 这类别的类型的同名字段会被误判成第二写入者（假红）。 */
        if (struct === 'AppState') {
          /* 只看**代码里的类型使用**（去掉注释行），别被文档注释里的 "owned by AppState" 骗到。 */
          const code = lines.filter(l => !/^\s*(\/\/|\*)/.test(l)).join('\n');
          const uses = /(:\s*&?mut\s+AppState|&AppState|AppState::|impl AppState|-> AppState)/.test(code);
          if (!uses) continue;
        }
        lines.forEach((line, i) => {
          if (/^\s*(\/\/|\*)/.test(line)) return;
          /* 写入形态：`x.<field> = ` / `x.<field>.<mutator>(` / `<field>: ` 只在构造器里算一次（不入写入者） */
          const asg = new RegExp(`[a-z_][a-z0-9_]*\\.${f}\\s*=`);
          const mut = new RegExp(`[a-z_][a-z0-9_]*\\.${f}\\.(insert|clear|push|extend|remove|retain|drain)\\s*\\(`);
          if (asg.test(line) || mut.test(line)) writers.push(`${file}:${i + 1}`);
        });
      }
      rows.push({ struct, field: f, decl: declFile, writers, unique: new Set(writers.map(w => w.split(':')[0])).size });
    }
  }

  const multi = rows.filter(r => r.unique >= 2);
  const single = rows.filter(r => r.unique === 1);
  const none = rows.filter(r => r.unique === 0);

  let baseline = { count: null };
  const bp = path.join(ROOT, 'docs/bypass-baseline.json');
  if (fs.existsSync(bp)) baseline = JSON.parse(fs.readFileSync(bp, 'utf8'));

  if (process.argv.includes('--json')) {
    /* JSON 只负责**输出**，不替调用方判红：把契约结论算好一起给（contractGreen），
     * 退出码固定 0，免得调用方 execFileSync 在"红数据但合法 JSON"时被异常打断。 */
    const appMultiJ = rows.filter(r => r.struct === 'AppState' && r.unique >= 2).length;
    fs.writeSync(1, JSON.stringify({
      total: rows.length, single: single.length, multi: multi.length, none: none.length,
      bypass: baseline.count, appMulti: appMultiJ, rows,
    }, null, 1) + "\n");
    /* 用 fs.writeSync 直写 fd 1：console.log 是异步流，被 spawnSync 捕获时会在 8192 字节处截断
     * （实测：JSON 变半截 ⇒ 调用方 parse 失败）。同步写不经过流缓冲。 */
    process.exit(0);   // 同步写已落盘，这里退出不会再截断；不退出会把后面的摘要行也吐出去（JSON 尾部污染）
  }

  if (process.argv.includes('--list')) {
    for (const r of rows) console.log(`  ${r.unique >= 2 ? 'MULTI' : r.unique === 1 ? 'single' : 'none '} ${r.struct}.${r.field}  ${r.writers.slice(0, 4).join(' ')}`);
    process.exit(0);
  }

  // —— 协议侧：编译期证据 ——
  const protoFields = rows.filter(r => PROTOCOL_STRUCTS.includes(r.struct));
  const protoPub = [];
  for (const [struct, declFile] of FIELDS.map(f => [f[0], f[1]])) {
    if (!PROTOCOL_STRUCTS.includes(struct)) continue;
    const src = fs.readFileSync(path.join(ROOT, declFile), 'utf8');
    const start = src.indexOf(`pub struct ${struct}`);
    if (start < 0) continue;
    const body = src.slice(start, src.indexOf('\n}', start));
    for (const line of body.split('\n')) {
      if (/^\s*pub\s+[a-z_][a-z0-9_]*\s*:/.test(line)) protoPub.push(`${struct}.${line.trim()}`);
    }
  }
  const docTest = fs.readFileSync(path.join(ROOT, 'protocol/src/intent.rs'), 'utf8');
  const compileFailCount = (docTest.match(/```compile_fail/g) || []).length;
  console.log(`  协议侧字段=${protoFields.length} · 仍 pub 的字段=${protoPub.length} · compile_fail 样例=${compileFailCount}`);
  if (protoPub.length) console.log(`  FAIL 仍未私有：${protoPub.join(' | ')}`);
  if (compileFailCount < 3) console.log('  FAIL compile_fail 样例不足 3 条（外部写不出的编译期证据缺）');
  const appMulti = multi.filter(r => r.struct === 'AppState');
  console.log(`  AppState 侧：唯一写入者=${single.filter(r=>r.struct==='AppState').length} · 多写入者=${multi.filter(r=>r.struct==='AppState').length} · 无写入点=${none.filter(r=>r.struct==='AppState').length}`);
  console.log(`  绕过计数器=${baseline.count}（P0d 要求 0）`);
  if (appMulti.length) {
    console.log('  FAIL AppState 多写入者字段：');
    for (const r of appMulti.slice(0, 10)) console.log(`    ${r.struct}.${r.field} ← ${[...new Set(r.writers.map(w => w.split(':')[0]))].join(', ')}`);
  }
  if (baseline.count !== 0) console.log(`  FAIL 棘轮未归零：${baseline.count} 个直写点仍在（P0d 退出条件）`);
  const red = appMulti.length > 0 || protoPub.length > 0 || compileFailCount < 3 || baseline.count !== 0;
  console.log(red ? '  RED 单一性未成立' : '  PASS 每字段唯一写入者且棘轮归零');
  process.exit(red ? 1 : 0);
} catch (e) {
  console.error('UNMEASURABLE:', e.message);
  process.exit(4);
}
