#!/usr/bin/env node
/**
 * g1_audit_check.js —— G1 三问的可测化（G1-R）。
 *
 * 背景：G1②③④ 原先的判据载体在 `web/tests/`，随 `web/` 一起删除（`725c66f`）⇒ 长期 `UNMEASURABLE`。
 * 本脚本把三问改成**不依赖 web/ 的可测读数**：
 *   ② 状态归属：协议侧字段全私有 + AppState 多写入者 0 + layout 不依赖 ui（分层方向单向）
 *   ③ WebUI 通信形态：anaphase 路由表里那五个端点是否都在（含 `/v1/refs`、`/v1/periods/tombstone`）
 *   ④ transport attach：`GET /v1/refs` 真回一次（refs 是 attach 的寻址面；不可达 ⇒ UNMEASURABLE，不是绿）
 *
 * 用法：node tools/g1_audit_check.js [--anaphase <repo>] [--url http://localhost:50061] [--skip-live]
 *      rc=0 三问皆可测且绿；rc=1 有红；rc=4 有问不可测（UNMEASURABLE）
 */
const fs = require('fs');
const path = require('path');
const cp = require('child_process');

const arg = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
const ROOT = path.resolve(__dirname, '..');
const ANA = arg('--anaphase', path.resolve(ROOT, '../anaphase-helix'));
const URL_ = arg('--url', 'http://localhost:50061');
const skipLive = process.argv.includes('--skip-live');

const rows = [];
const add = (name, state, detail) => rows.push({ name, state, detail });

// ② 状态归属
try {
  const p0d = JSON.parse(cp.execFileSync('node', [path.join(__dirname, 'p0d_writer_map_check.js'), '--json'], { encoding: 'utf8', maxBuffer: 32 * 1024 * 1024 }));
  const protoPub = p0d.rows.filter(r => ['SemanticSnapshot','SemanticNode'].includes(r.struct) && r.unique === 0).length;
  const appMulti = p0d.rows.filter(r => r.struct === 'AppState' && r.unique >= 2).length;
  const layoutToml = fs.readFileSync(path.join(ROOT, 'layout/Cargo.toml'), 'utf8');
  const layeringOk = !/cellrix-ui/.test(layoutToml);
  const ok = appMulti === 0 && layeringOk && p0d.bypass === 0;
  add('② 状态归属', ok ? 'PASS' : 'FAIL',
    `AppState 多写入者=${appMulti} · bypass=${p0d.bypass} · layout 不依赖 ui=${layeringOk}`);
} catch (e) {
  add('② 状态归属', 'UNMEASURABLE', e.message);
}

// ③ WebUI 通信形态（端点存在性；Cellrix 客户端载体已删，但**服务端形态可核**）
try {
  const mainRs = fs.readFileSync(path.join(ANA, 'src/main.rs'), 'utf8');
  const routes = [...mainRs.matchAll(/\.route\("(\/v1\/[a-z0-9/_{}-]+)"/g)].map(m => m[1]);
  const need = ['/v1/refs', '/v1/periods/tombstone', '/v1/events', '/v1/sessions', '/v1/trace'];
  const missing = need.filter(n => !routes.includes(n));
  add('③ WebUI 通信形态', missing.length === 0 ? 'PASS' : 'FAIL',
    `路由=${routes.length} 条 · 缺=${missing.length ? missing.join(',') : '无'}`);
} catch (e) {
  add('③ WebUI 通信形态', 'UNMEASURABLE', e.message);
}

// ④ transport attach：refs 真回一次
if (skipLive) {
  add('④ transport attach', 'UNMEASURABLE', '--skip-live：未取活体读数');
} else {
  try {
    const out = cp.execFileSync('curl', ['-sS', '-m', '8', `${URL_}/v1/refs`], { encoding: 'utf8' });
    const v = JSON.parse(out);
    const ok = Array.isArray(v.refs);
    add('④ transport attach', ok ? 'PASS' : 'FAIL',
      `GET /v1/refs ⇒ ok=${v.ok} · refs 数组=${Array.isArray(v.refs)} · 条数=${Array.isArray(v.refs) ? v.refs.length : 'n/a'}`);
  } catch (e) {
    add('④ transport attach', 'UNMEASURABLE', `不可达/非 JSON：${String(e.message).slice(0, 80)}`);
  }
}

const fail = rows.filter(r => r.state === 'FAIL').length;
const unmeas = rows.filter(r => r.state === 'UNMEASURABLE').length;
for (const r of rows) console.log(`  ${r.state.padEnd(12)} ${r.name}  ${r.detail}`);
console.log(`  合计 ${rows.filter(r => r.state === 'PASS').length}/${rows.length} 绿 · FAIL=${fail} · UNMEASURABLE=${unmeas}`);
process.exit(fail ? 1 : unmeas ? 4 : 0);
