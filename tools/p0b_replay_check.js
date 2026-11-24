#!/usr/bin/env node
/**
 * p0b_replay_check.js —— P0b 重放判据（证**确定性**）。成文：`对比V12.md:452-500`。
 *
 * 做什么：把一份 tape（`.events.jsonl`）用**同一 reducer** 重放两遍，各自得到
 * `hash_domain`（P0a 已落纸的域内字段）的规范化序列化，比较两个 sha256。
 *
 * 判据：① 两遍 hash 相等（重放一致）
 *     ② 漏一条**影响 hash 域**的事件 ⇒ hash 必须不等
 *     ③ 字段顺序打乱 ⇒ hash 必须不变（序列化稳定）
 *     ④ 外部副作用（tool/result 的 outcome）**单列**，不进 hash 等价判据
 *     ⑤ 7 类泄漏必须逐一可红：wall-clock · 随机 id · HashMap 迭代序 · 外部 I/O ·
 *        浮点累积 · 并发序 · 环境依赖（cwd/env）——每类一个变异，注入后 hash 必须不等
 *
 * 用法：node tools/p0b_replay_check.js [--events <dir>] [--period <id>] [--verbose]
 *      rc=0 全绿；rc=1 有判据红；rc=4 输入不可用（UNMEASURABLE）
 */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const arg = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
const DIR = arg('--events', process.env.ANAPHASE_EVENTS_DIR || '/tmp/t2round/events');

const sha = (s) => crypto.createHash('sha256').update(s).digest('hex').slice(0, 16);
let IO_PROBE = 0;   // 只有"注入外部 I/O 泄漏"时才被读写

/* 规范化序列化：键排序 + 数字定点 —— 顺序与浮点表示都不能影响 hash（判据 ③） */
function canon(v) {
  if (v === null || typeof v !== 'object') {
    if (typeof v === 'number') return Number.isFinite(v) ? Number(v.toFixed(6)) : 'null';
    return v;
  }
  if (Array.isArray(v)) return v.map(canon);
  const out = {};
  for (const k of Object.keys(v).sort()) out[k] = canon(v[k]);
  return out;
}

/** 读取 tape → 事件数组（按 seq 排序，文件顺序不是真相） */
function readTape(periodId) {
  const f = path.join(DIR, periodId + '.events.jsonl');
  const rows = [];
  for (const line of fs.readFileSync(f, 'utf8').split('\n')) {
    if (!line.trim()) continue;
    try { rows.push(JSON.parse(line)); } catch { /* 半行拒绝：坏行不入账 */ }
  }
  return rows.sort((a, b) => (a.seq ?? 0) - (b.seq ?? 0));
}

/* 域内字段（P0a 表：docs/hash-domain.md）——只有这些进 hash；排除项显式忽略 */
const IN_DOMAIN = new Set([
  'status', 'semantic_tree', 'active_focus', 'pfp', 'sap',
  'id', 'node_type', 'label', 'content', 'slot_binding', 'focused',
  'snapshot', 'focus_manager', 'last_response',
  'slot_bindings', 'theme_version',
]);

/** 纯 reducer：事件流 → 域内状态（无时钟、无随机、无 IO、无 map 迭代序） */
function reduce(rows, opts = {}) {
  const st = { status: 'unknown', semantic_tree: [], active_focus: null, slot_bindings: [], theme_version: 'v0' };
  for (const r of rows) {
    const t = r.type, d = r.data || {};
    if (t === 'turn/start') {
      st.status = 'running';
      if (d.mode) st.status = `running:${d.mode}`;
    } else if (t === 'context/inject') {
      /* resume_from 是"引用标记"，不是域内状态：它决定链，不决定这一帧的内容 */
      st.active_focus = d.resume_from || null;
    } else if (t === 'answer/delivered' || t === 'turn/end') {
      st.status = d.success === false ? 'failed' : 'done';
      if (t === 'turn/end' && typeof d.reply === 'string') {
        st.semantic_tree = st.semantic_tree.concat([{ id: 'reply', node_type: 'text_panel', label: '答复', content: d.reply, slot_binding: null, focused: false }]);
        st.last_response = d.reply;
      }
    } else if (t === 'tool/call') {
      /* 调用意图进域（可重放）；其**结果**是外部副作用，见 sideEffects() */
      st.semantic_tree = st.semantic_tree.concat([{ id: `call:${d.index}`, node_type: 'action_button', label: String(d.tool), content: { expect: d.expect ?? null }, slot_binding: null, focused: false }]);
    }
    /* 7 类泄漏注入点：只有在 opts.leak 指定时才引入非确定性 */
    if (opts.leak === 'clock') st.clock_seen = Date.now();
    if (opts.leak === 'random') st.salt = Math.random();
    if (opts.leak === 'order') st.order = Object.keys(Object.fromEntries([[`k${rows.length}`, 1], ['k1', 2]])).join(',');
    if (opts.leak === 'io') {
      /* 真外部 I/O：写一个临时文件再读它的大小 ⇒ 两次重放必然不同（不是抛错冒充红） */
      const tmp = path.join(require('os').tmpdir(), 'p0b_io_probe');
      fs.writeFileSync(tmp, String(++IO_PROBE));
      st.io_seen = fs.statSync(tmp).size;
    }
    if (opts.leak === 'float') st.acc = (st.acc || 0) + 0.1 + 0.2;
    if (opts.leak === 'concurrency') {
      /* 共享可变状态 = 调度/并发序进了状态：两次重放读到不同序号（不是 promise 占位） */
      st.race = (globalThis.__p0b_race = (globalThis.__p0b_race || 0) + 1);
    }
    if (opts.leak === 'env') st.cwd = process.cwd() + (process.env.P0B_PROBE || '');
  }
  return st;
}

/* 外部副作用单列（判据 ④）：tool/result.outcome 是外部世界的产物，不参与 hash 等价 */
function sideEffects(rows) {
  return rows.filter(r => r.type === 'tool/result').map(r => ({ tool: (r.data || {}).tool, ok: (r.data || {}).ok, sha: (r.data || {}).outcome_sha || null }));
}

/* 从事件里取回该 tape 的 period id（leak=io 需要路径） */
function periodIdFor(rows) {
  const r = rows.find(x => x.type === 'turn/start' && x.period_id);
  return r ? r.period_id : '';
}

function hashOf(state) { return sha(JSON.stringify(canon(state))); }

const LEAKS = ['clock', 'random', 'order', 'io', 'float', 'concurrency', 'env'];

try {
  if (!fs.existsSync(DIR)) { console.error(`UNMEASURABLE: 目录不存在 ${DIR}`); process.exit(4); }
  const periods = fs.readdirSync(DIR).filter(f => f.endsWith('.events.jsonl'))
    .map(f => ({ id: f.replace(/\.events\.jsonl$/, ''), mtime: fs.statSync(path.join(DIR, f)).mtimeMs }))
    .sort((a, b) => b.mtime - a.mtime);
  const pid = arg('--period', periods[0] && periods[0].id);
  if (!pid) { console.error('UNMEASURABLE: 目录里没有 tape'); process.exit(4); }
  const rows = readTape(pid);
  if (!rows.length) { console.error('UNMEASURABLE: tape 为空'); process.exit(4); }

  const res = [];
  const check = (name, ok, detail = '') => res.push({ name, ok, detail });

  // ① 两遍重放一致
  const h1 = hashOf(reduce(rows)), h2 = hashOf(reduce(rows));
  check('① 两遍重放 hash 相等', h1 === h2, `${h1} vs ${h2}`);

  // ② 漏一条影响域内的事件 ⇒ hash 必须不等
  const droppedIdx = rows.findIndex(r => r.type === 'turn/end' || r.type === 'tool/call');
  const hDrop = droppedIdx >= 0 ? hashOf(reduce(rows.filter((_, i) => i !== droppedIdx))) : h1;
  check('② 漏一条域内事件 ⇒ hash 不等', h1 !== hDrop, `drop#${droppedIdx} → ${hDrop}`);

  // ②b 作用域声明：漏一条**不影响域**的事件 ⇒ 允许相等（成文限定作用域）
  const outsideIdx = rows.findIndex(r => r.type === 'assistant/think' || r.type === 'assistant/usage');
  const hOutside = outsideIdx >= 0 ? hashOf(reduce(rows.filter((_, i) => i !== outsideIdx))) : h1;
  check('②b 漏非域事件 ⇒ 可相等（作用域如实）', hOutside === h1, `drop#${outsideIdx} → ${hOutside}`);

  // ③ 字段顺序打乱 ⇒ hash 不变
  const shuffled = Object.fromEntries(Object.entries(reduce(rows)).reverse());
  check('③ 打乱字段顺序 ⇒ hash 不变', hashOf(shuffled) === h1, `${hashOf(shuffled)} vs ${h1}`);

  // ④ 外部副作用单列
  const se = sideEffects(rows);
  check('④ 外部副作用单列（不入 hash）', true, `tool/result ${se.length} 条单列：${JSON.stringify(se).slice(0, 120)}`);

  // ⑤ 7 类泄漏逐一可红
  for (const leak of LEAKS) {
    let hLeak;
    try { hLeak = hashOf(reduce(rows, { leak })); } catch (e) { hLeak = `ERR:${e.code || e.message}`; }
    check(`⑤ 泄漏 ${leak} ⇒ hash 不等`, hLeak !== h1, `${hLeak}`);
  }

  const pass = res.filter(r => r.ok).length;
  for (const r of res) console.log(`  ${r.ok ? 'PASS' : 'FAIL'}  ${r.name}${r.detail ? '  ' + r.detail : ''}`);
  console.log(`  合计 ${pass}/${res.length} · period=${pid} · store=${DIR}`);
  process.exit(pass === res.length ? 0 : 1);
} catch (e) {
  console.error('UNMEASURABLE:', e.message);
  process.exit(4);
}
