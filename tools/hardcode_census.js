#!/usr/bin/env node
/**
 * hardcode_census.js —— **硬编码普查**（只读数，不判红）。
 *
 * 口径（JW-Zen「默认外置」）：**设默认值 ≠ 硬编码；内联字面量才是硬编码。**
 * 判据：任意字面量能定位唯一源、且能被覆盖（显式配置 > 环境注入 > 外置默认 > 拒绝启动）。
 *
 * 因此本工具只做**分类与定位**，不下结论：
 *   · 端口/URL/路径/超时/上限 这些**可配置事实**的内联字面量 ⇒ 列出来，由人看"有没有覆盖链"；
 *   · 协议常量、字符集、测试夹具 ⇒ 允许清单（有理由）。
 *
 * 为什么不自动判红：**是否可覆盖**需要看该值有没有对应 flag/env/config，静态扫描只能给出候选。
 * 先读数、后立门（与行预算棘轮同序）。
 */
const fs = require('fs');
const path = require('path');

const ROOT = path.resolve(__dirname, '..');
const SCAN = ['ui/src', 'protocol/src', 'transport/src', 'cli/src', 'layout/src', 'mock-agent/src'];
const SKIP_DIRS = new Set(['target', 'tests', 'node_modules']);

/* 分类模式（每条都给"为什么这一类值得看"） */
const CATEGORIES = [
  { name: 'URL', re: /"https?:\/\/[^"]*"/g, why: '端点：应来自配置/注入' },
  { name: '/tmp 路径', re: /"\/tmp\/[^"]*"/g, why: '临时路径：应可覆盖（本机 vs CI vs 容器）' },
  { name: '超时/间隔', re: /from_(?:millis|secs)\(\s*\d+\s*\)/g, why: '时间常量：应有配置或命名常量' },
  { name: '端口字面量', re: /:\s*(?:[3-9]\d{4})\b/g, why: '端口：见 canon（端口 SSOT）' },
  { name: '上限/容量', re: /\b(?:cap|limit|max|capacity)\w*\s*[:=]\s*\d+/gi, why: '容量：应有阈值依据' },
];

function walk(dir, out = []) {
  let entries = [];
  try { entries = fs.readdirSync(path.join(ROOT, dir), { withFileTypes: true }); } catch { return out; }
  for (const e of entries) {
    const rel = path.join(dir, e.name);
    if (e.isDirectory()) { if (!SKIP_DIRS.has(e.name)) walk(rel, out); continue; }
    // `*_tests.rs` 也是测试（夹具里的字面量不是配置）
    if (e.name.endsWith('.rs') && !e.name.endsWith('_tests.rs')) out.push(rel);
  }
  return out;
}

/* 只看**生产代码**：`#[cfg(test)]` 之后的不算（测试里的字面量是夹具，不是配置） */
function productionPart(text) {
  const i = text.indexOf('#[cfg(test)]');
  return i < 0 ? text : text.slice(0, i);
}

const files = SCAN.flatMap((d) => walk(d));
const rows = [];
for (const f of files) {
  const text = productionPart(fs.readFileSync(path.join(ROOT, f), 'utf8'));
  const lines = text.split('\n');
  for (const cat of CATEGORIES) {
    lines.forEach((line, i) => {
      const code = line.split('//')[0];
      for (const m of code.match(cat.re) || []) {
        rows.push({ file: f, line: i + 1, cat: cat.name, hit: m.trim(), code: code.trim().slice(0, 80) });
      }
    });
  }
}

const byCat = {};
for (const r of rows) byCat[r.cat] = (byCat[r.cat] || 0) + 1;
console.log(`  扫描 ${files.length} 个生产 .rs 文件 · 候选 ${rows.length} 处`);
for (const c of CATEGORIES) console.log(`    ${c.name.padEnd(10)} ${String(byCat[c.name] || 0).padStart(3)} 处   —— ${c.why}`);

if (process.argv.includes('--list')) {
  console.log('');
  for (const r of rows) console.log(`    ${r.cat}\t${r.file}:${r.line}\t${r.hit}`);
}
console.log('  （这不是判据：默认值合法，要看的是"有没有覆盖链"。用 --list 逐条看。）');
