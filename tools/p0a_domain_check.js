#!/usr/bin/env node
/**
 * p0a_domain_check.js —— P0a 的退出条件：脚本枚举全部状态字段，并断言每个都已归类。
 *
 * 判据（成文 对比V12.md:401-433）：
 *   ① 每个状态字段都被归类：在域内 / 债务型排除 / 边界型排除（**表里没有 ⇒ 红**）
 *   ② 债务型排除项**全部带退休日期**（无日期 ⇒ 红；`UNMEASURABLE` 记为"缺"，照样红）
 *   ③ 边界型排除项**全部写明为何永久**（空理由 ⇒ 红）
 * 变异（必须能红）：源码里新增一个未登记字段 ⇒ ① 红。
 *
 * 两个契约，名字不同，不许混读：
 *   · 默认（归类完整性）：① 每字段已归类 + ③ 边界型有理由 ⇒ 这就是本脚本 rc 的判据；
 *   · `--strict`（P0a 闭合）：再加 ② 债务型逐条带**真实日期**（`UNMEASURABLE` 记为缺 ⇒ 红）。
 *     ⇒ **P0a 能否声称闭合，只看 `--strict`；默认绿不代表 P0a 闭合。**
 *
 * 用法：node tools/p0a_domain_check.js [--strict] [--doc docs/hash-domain.md] [--json]
 *      rc=0 该契约下全绿；rc=1 有判据红；rc=4 输入不可用（UNMEASURABLE，不是绿）
 */
const fs = require('fs');
const path = require('path');

const arg = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
const ROOT = path.resolve(__dirname, '..');
const DOC = arg('--doc', path.join(ROOT, 'docs/hash-domain.md'));

/* 被枚举的结构：名字 → 源文件（相对仓库根） */
const STRUCTS = [
  ['SemanticSnapshot', 'protocol/src/snapshot.rs'],
  ['SemanticNode', 'protocol/src/snapshot.rs'],
  ['AppState', 'ui/src/app/state.rs'],
  ['HashContext', 'protocol/src/view_hash.rs'],
];

function fieldsOf(structName, rel) {
  const src = fs.readFileSync(path.join(ROOT, rel), 'utf8');
  const start = src.indexOf(`pub struct ${structName}`);
  if (start < 0) throw new Error(`struct ${structName} not found in ${rel}`);
  const open = src.indexOf('{', start);
  let depth = 0, end = open;
  for (let i = open; i < src.length; i++) {
    if (src[i] === '{') depth++;
    else if (src[i] === '}' && --depth === 0) { end = i; break; }
  }
  const body = src.slice(open + 1, end);
  const out = [];
  for (const line of body.split('\n')) {
    const m = /^\s*pub\s+([a-z_][a-z0-9_]*)\s*:/.exec(line);
    if (m) out.push(m[1]);
  }
  return out;
}

function parseDoc(text) {
  const rows = new Map();          // "Struct.field" -> {cls, extra}
  let cls = null;
  for (const line of text.split('\n')) {
    if (/^##\s+1\./.test(line)) cls = 'in';
    else if (/^##\s+2\./.test(line)) cls = 'debt';
    else if (/^##\s+3\./.test(line)) cls = 'boundary';
    else if (/^##\s+4\./.test(line)) cls = null;
    if (!cls || !line.startsWith('|')) continue;
    const cells = line.split('|').map(s => s.trim());
    if (cells.length < 4) continue;
    const [, s, f] = cells;
    if (!s || s === '结构' || /^-+$/.test(s)) continue;
    rows.set(`${s}.${f}`, { cls, extra: cells.slice(4) });
  }
  return rows;
}

try {
  if (!fs.existsSync(DOC)) { console.error(`UNMEASURABLE: 域定义文件不存在 ${DOC}`); process.exit(4); }
  const rows = parseDoc(fs.readFileSync(DOC, 'utf8'));
  let unclassified = [], noRetire = [], noReason = [], counted = 0;
  for (const [s, rel] of STRUCTS) {
    for (const f of fieldsOf(s, rel)) {
      counted++;
      const key = `${s}.${f}`;
      const row = rows.get(key);
      if (!row) { unclassified.push(key); continue; }
      if (row.cls === 'debt') {
        const date = row.extra[1] || '';
        if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) noRetire.push(`${key}=${date || 'EMPTY'}`);
      }
      if (row.cls === 'boundary') {
        if (!(row.extra[0] || '').trim()) noReason.push(key);
      }
    }
  }
  const strict = process.argv.includes('--strict');
  /* 默认契约 = 归类完整性；--strict 追加"债务型必须带真实日期" */
  const red = unclassified.length + noReason.length + (strict ? noRetire.length : 0);
  if (process.argv.includes('--json')) {
    console.log(JSON.stringify({ counted, rows: rows.size, unclassified, noRetire, noReason }));
  } else {
    console.log(`  枚举字段=${counted} · 表内行=${rows.size}`);
    if (unclassified.length) console.log(`  FAIL 未归类：${unclassified.join(', ')}`);
    if (noRetire.length) console.log(`  ${strict ? 'FAIL' : 'RED(仅 --strict 计入)'} 债务型缺退休日期：${noRetire.join(', ')}`);
    if (noReason.length) console.log(`  FAIL 边界型缺永久理由：${noReason.join(', ')}`);
    console.log(red === 0
      ? `  PASS ${strict ? '归类 + 排除项分型 + 债务型带日期' : '全部字段已归类、边界型有理由'}（${counted} 字段）`
      : `  RED ${red} 处不合规（契约=${strict ? 'strict' : 'default'}）`);
  }
  process.exit(red === 0 ? 0 : 1);
} catch (e) {
  console.error('UNMEASURABLE:', e.message);
  process.exit(4);
}
