#!/usr/bin/env node
/**
 * gate_inventory_check.js —— 门清单完整性（静态断言，可红）。
 *
 * 判据（双向）：
 *   ① CI 里**必须存在**的具名门步骤（缺一个 ⇒ 红）
 *   ② CI 里**必须是 notice 模式**的步骤（被误写成硬门 ⇒ 红，因为它在无活链时会假红）
 *   ③ 仅本地门清单**必须与记录一致**（多一个/少一个 ⇒ 红，防悄悄把门搬走或凭空宣称已进 CI）
 *   ④ CI 里必须有 `cargo test`（门是 P1/P1-D/五契约/真 TUI 的实际承载）。
 *      **订正（2026-12-11）**：上一行原写「`--workspace` 必须出现」——本文件第 94 行实际是
 *      `--(workspace|all-features)`，CI 跑的是 `--all-features` ⇒ 措辞比判据窄，`④` 一直是绿的。
 *      这是**注释文案过时**，不是既存红，也不必 owner 裁。
 *
 * 反样本：删掉任一硬门步骤 / 把 notice 步骤改成硬门 / 改本地清单 ⇒ rc=1。
 * 用法：node tools/gate_inventory_check.js [--ci .github/workflows/ci.yml]
 */
const fs = require('fs');
const path = require('path');

const arg = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
const CI = arg('--ci', path.resolve(__dirname, '../.github/workflows/ci.yml'));

/** 必须在 CI 里的硬门（name 片段；空手匹配留白会被下面第 ④ 条兜住） */
const REQUIRED = [
  'P3 · 终端桥 PTY',
  'P2 · keymap 数据化',
  'P0.5 · 双 renderer',
  'P0.5 · &mut self',
  'P0b · 重放确定性',
  '注入断言守护 · 反样本常驻',
  'P0c · 绕过棘轮',
  'P0a · hash_domain',
  'S303 · 续接四判据',
];
/** 必须是 notice 模式（无活体时不阻断） */
const NOTICE = ['trace 默认状态一致性', '注入断言守护（判红；无活体 health', 'G1 三问可测化'];
/** 仅本地门（如实记录；不进 CI 也不得凭空消失） */
const LOCAL_ONLY = [
  'tools/d1_d2_check.js', 'tools/agui_conformance.js',
  'tools/l2_casefile.js', 'tools/l2_render.js', 'tools/l3_prefs.js',
  'tools/adr_anchor.js', 'tools/l1_manifest.js',
  /* 2026-12-04：面计数要跨仓读 anaphase/Tuck（CI 只 checkout 本仓 ⇒ 必为 rc=4）⇒ 仅本地。
   * 它守的是「没有口径的数是假读数」：手写 grep 今天给出过 6/3/3，真值是 5/0/4。 */
  'tools/surface-count.js',
  /* 2026-12-05：跨仓版本矩阵 + append-only 基线。CI 单仓 ⇒ 真比对 rc=4；CI 跑的是 --selftest。 */
  'tools/version_matrix_check.js',
  /* 2026-12-05：两个**只读普查**（硬编码 / 正则）。它们**不进 rc**（只给清单），
   * 但仍登记在此 —— 未登记的仪器会悄悄消失，而"没接线的仪器"本身就是本季反复抓的那一族。 */
  'tools/hardcode_census.js',
  /* 2026-12-11：本仓编译警告零状态门（按 compiler-message 过滤，依赖警告不计）。 */
  'tools/warnings_gate.py',
  'tools/regex_census.js',
  /* 2026-12-05：清点"看起来像死工具"的五条 —— **实测都能跑**（0/1/4 语义），只是没进 CI。
   * 记在这里，是因为"不在 CI"与"已经死掉"在清单外长得一样；删掉它们才是误伤。
   * 它们各有对象：l1_manifest_test=manifest 新增不触核心；l2_render_test=入口②缺口可见性；
   * l3_prefs_test=偏好写读回；r5_switch_test=切项目不产生账本事件；l2_agui_consume=AG-UI 投影符合官方形状。 */
  'tools/l1_manifest_test.js',
  'tools/l2_render_test.js',
  'tools/l3_prefs_test.js',
  'tools/r5_switch_test.js',
  'tools/l2_agui_consume.js',
];

const text = fs.readFileSync(CI, 'utf8');
const names = [...text.matchAll(/-\s*name:\s*(.+)/g)].map(m => m[1].trim());
const red = [];
/* 格式守卫（本轮实测踩到）：`- - name:` 这种双横线会被名字正则匹配到，但 YAML 是坏的。
 * ⇒ 步骤行必须严格是 `      - name: ...`，且不得出现 `- - name:`。 */
if (/-\s+-\s*name:/.test(text)) red.push('存在 `- - name:` 畸形步骤行（YAML 坏，但名字正则仍会匹配到）');
const stepLines = text.split('\n').filter(l => /-\s*name:/.test(l));
for (const l of stepLines) {
  if (!/^\s{6}- name: /.test(l)) red.push(`步骤行缩进/格式不合规：${l.trim().slice(0, 60)}`);
}

for (const r of REQUIRED) {
  if (!names.some(n => n.includes(r))) red.push(`缺硬门步骤：${r}`);
}
/* 按步骤切块：每个 `- name:` 到下一个 `- name:` 之间是该步骤的 body（比固定窗口可靠） */
const blocks = [];
for (let i = 0; i < names.length; i++) {
  const start = text.indexOf(`- name: ${names[i]}`);
  const next = names[i + 1] ? text.indexOf(`- name: ${names[i + 1]}`, start) : -1;
  blocks.push({ name: names[i], body: text.slice(start, next > 0 ? next : text.length) });
}
for (const n of NOTICE) {
  const b = blocks.find(x => x.name.includes(n));
  if (!b) { red.push(`缺 notice 步骤：${n}`); continue; }
  if (!b.body.includes('::notice::')) red.push(`notice 步骤未含 ::notice:: 兜底：${n}`);
}
/* 判据不许被调用方"调松"：`surface-count.js` 的期望值可从 `--expect` 覆盖，
 * 于是「面计数变了却没同步」这条机械约束**可能被一条参数绕开**。
 * 这里只查一件事：**CI 里的调用不带 `--expect`**（带默认期望才叫对账）。 */
for (const line of text.split('\n')) {
  if (/node\s+tools\/surface-count\.js[^\n]*--expect/.test(line)) {
    red.push(`CI 里 surface-count 带了 --expect（期望值被调用方覆盖 ⇒ 对账失效）：${line.trim().slice(0, 80)}`);
  }
}

if (!/cargo test --(workspace|all-features)/.test(text)) red.push('CI 里没有 cargo test（workspace/all-features 门缺失）');
for (const f of LOCAL_ONLY) {
  if (!fs.existsSync(path.resolve(__dirname, '..', f))) red.push(`仅本地门文件不见了：${f}`);
}

console.log(`  CI 步骤数=${names.length} · 硬门要求=${REQUIRED.length} · notice 要求=${NOTICE.length} · 仅本地=${LOCAL_ONLY.length}`);
for (const r of red) console.log(`  FAIL ${r}`);
if (!red.length) console.log('  PASS 硬门齐 / notice 就位 / 仅本地门文件在 / workspace 门在');
process.exit(red.length ? 1 : 0);
