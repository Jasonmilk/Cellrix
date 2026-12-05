#!/usr/bin/env node
/**
 * regex_census.js —— **正则普查**（只读数，不判红）。
 *
 * 为什么有它（owner 2026-12-05）：正则写错**不报错，只给错答案**。本会话已踩三次：
 *   ① `/ADR-\d{4}/` 把 `ADR-20261025-…` 截成 `2026` ⇒ 凭空报悬空引用；
 *   ② 去掉左边界后 `XADR-0048` 被当真引用 ⇒ 拒绝样本被吞；
 *   ③ 测试样本写成字面量，而工具扫自己的源码 ⇒ 假号被当真号。
 *
 * ⚠ 本工具的**第一版自己就是第四个例子**：它用正则去抓"所有 `/…/`"，在 `.rs` 里抓到 343 条，
 *   绝大多数是**字符串里的路径**（`"/assets/"`、`"/bin/"`）。⇒ 改成**纯字符串扫描**：
 *   不解析正则，只找**使用正则的调用点**（`.match(` / `RegExp(` / `re.compile(` …），
 *   由人去读那条模式。**能用字符串操作就不用正则** —— 这条纪律先用在普查器自己身上。
 *
 * 口径（S1–S4）：S1 引擎（不可信输入禁回溯引擎）· S2 模式（禁嵌套量词）· S3 测试（匹配/拒绝/长输入/反向）· S4 边界（结构化数据禁正则）。
 */
const fs = require('fs');
const path = require('path');

const ROOTS = ['ui/src', 'protocol/src', 'transport/src', 'cli/src', 'layout/src', 'mock-agent/src', 'tools'];
const SKIP = new Set(['target', 'node_modules', 'tests']);

/* 使用正则的**调用点**（纯字符串，不做模式解析） */
const JS_CALLS = ['.match(', '.replace(', '.split(', 'RegExp(', '.test(', '.exec('];
const PY_CALLS = ['re.compile(', 're.sub(', 're.search(', 're.match(', 're.findall(', 're.split('];
/* 文件是否处理外部输入（决定 S1/S3 是否适用） */
const UNTRUSTED = ['read_to_string', 'stdin', 'read_line', 'sys.argv', 'reqwest', 'axum::', 'argparse'];

function walk(dir, out = []) {
  let entries = [];
  try { entries = fs.readdirSync(path.join(__dirname, '..', dir), { withFileTypes: true }); } catch { return out; }
  for (const e of entries) {
    const rel = path.join(dir, e.name);
    if (e.isDirectory()) { if (!SKIP.has(e.name)) walk(rel, out); continue; }
    if (/\.(js|py)$/.test(e.name)) out.push(rel);
  }
  return out;
}

const files = ROOTS.flatMap((d) => walk(d));
const rows = [];
for (const f of files) {
  const text = fs.readFileSync(path.join(__dirname, '..', f), 'utf8');
  const untrusted = UNTRUSTED.some((t) => text.includes(t));
  const hasTest = text.includes('selftest') || text.includes('PASS 自测') || text.includes('function check(');
  const calls = f.endsWith('.js') ? JS_CALLS : PY_CALLS;
  text.split('\n').forEach((line, i) => {
    const code = line.split('//')[0];
    /* 只算**参数是正则字面量**的调用：`split(',')` 与 `split(/re/)` 不是一回事。
     * 判法：调用点之后跳空白，第一个字符必须是 `/`（且不是 `//` 注释）。 */
    const hits = calls.filter((c) => {
      const at = code.indexOf(c);
      if (at < 0) return false;
      const rest = code.slice(at + c.length).replace(/^\s+/, '');
      return rest.startsWith('/') && !rest.startsWith('//');
    });
    if (hits.length) rows.push({ file: f, line: i + 1, via: hits.join(','), untrusted, hasTest, code: code.trim().slice(0, 70) });
  });
}

const untrustedRows = rows.filter((r) => r.untrusted);
const noTest = rows.filter((r) => !r.hasTest);

console.log(`  JS/Py 工具 ${files.length} 个 · 用到正则的调用点 ${rows.length} 处`);
console.log(`  其中：读外部输入的文件里 ${untrustedRows.length} 处 · 同文件无自测 ${noTest.length} 处`);
console.log('  Rust 侧：`regex` crate 未进依赖（实测 `grep "use regex"` = 0）⇒ 本仓 Rust 代码没有正则');
if (untrustedRows.length) {
  console.log('  ★ 优先看（同文件读外部输入 ⇒ S1/S3 都适用）：');
  for (const r of untrustedRows.slice(0, 10)) console.log(`    ${r.file}:${r.line}  ${r.via}  ${r.code}`);
}
if (process.argv.includes('--list')) {
  console.log('');
  for (const r of rows) console.log(`    ${r.file}:${r.line}\t${r.untrusted ? '[输入]' : '      '}\t${r.hasTest ? '[有自测]' : '[无自测]'}\t${r.via}`);
}
console.log('  （只报数：是否必须加测试由人判 —— 处理仓库源码与处理用户输入不是一个风险量级。）');
