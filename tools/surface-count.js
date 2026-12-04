#!/usr/bin/env node
/**
 * surface-count.js —— **面计数：三个数，三个口径**（2026-12-04）。
 *
 * 为什么要这个工具：今天我用手写 grep 数了三次，得到三个不同的数（6/3/3 vs 真值 5/0/4）——
 * 一次把 clap 自动生成的 `help` 算子命令、一次把**测试夹具**里的 `TcpListener::bind` 算成监听面、
 * 一次只数了一个文件还去重前后混着说。**没有口径的数是假读数**，所以口径必须打印在数字旁边。
 *
 * 口径（逐条写死，改口径就是改这个文件）：
 *   CLI 子命令：`cellrix-cli --help` 的 Commands 段，**排除 clap 自动生成的 `help`**
 *   HTTP 监听面：`TcpListener::bind` / `axum::serve`，**排除** `#[cfg(test)]` 之后的行、**排除** UDS 的 `UnixListener`
 *   路由数（anaphase）：`src/main.rs` 的 `.route(` 调用数
 *   路由数（Tuck）：`lib.rs` + `router.rs` 的 `.route("…")`，**按路径去重**
 *
 * 退出码（沿用本仓口径）：0 全部可量且一致 · 1 与期望值不符 · 4 兄弟仓不在本环境（不可量，非绿）
 * 用法：node tools/surface-count.js [--expect 5,19,4,0] [--root ..]
 */
const fs = require('fs');
const path = require('path');
const cp = require('child_process');

const arg = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
const ROOT = path.resolve(arg('--root', path.join(__dirname, '..')));
const EXPECT = arg('--expect', '5,19,4,0').split(',').map(x => parseInt(x, 10));

const read = (p) => { try { return fs.readFileSync(p, 'utf8'); } catch { return null; } };
const productionOnly = (text) => { const i = text.indexOf('#[cfg(test)]'); return i < 0 ? text : text.slice(0, i); };

/* —— 1. Cellrix CLI 子命令 —— */
function cliSubcommands() {
  const bin = path.join(ROOT, 'target/debug/cellrix-cli');
  if (!fs.existsSync(bin)) return null;
  const out = cp.execFileSync(bin, ['--help'], { encoding: 'utf8' });
  const section = out.slice(out.indexOf('Commands:'));
  const lines = section.split('\n').slice(1);
  const cmds = [];
  for (const l of lines) {
    if (/^\s*$/.test(l)) break;
    const m = l.match(/^\s{2}([a-z][a-z0-9-]*)\s/);
    if (m && m[1] !== 'help') cmds.push(m[1]); // ← 口径：排除 clap 自动生成的 help
  }
  return cmds;
}

/* —— 2. Cellrix HTTP 监听面 —— */
function httpListenSurfaces() {
  const roots = ['cli/src', 'transport/src', 'ui/src', 'protocol/src'];
  let hits = 0;
  for (const r of roots) {
    const walk = (dir) => {
      let es = [];
      try { es = fs.readdirSync(dir, { withFileTypes: true }); } catch { return; }
      for (const e of es) {
        const p = path.join(dir, e.name);
        if (e.isDirectory()) { if (!['tests', 'target'].includes(e.name)) walk(p); continue; }
        if (!e.name.endsWith('.rs')) continue;
        const text = read(p);
        if (text == null) continue;
        const prod = productionOnly(text).split('\n');
        for (const line of prod) {
          const code = line.split('//')[0];
          if (/TcpListener::bind|axum::serve/.test(code)) hits++; // UDS 的 UnixListener 不计（不是 HTTP 面）
        }
      }
    };
    walk(path.join(ROOT, r));
  }
  return hits;
}

/* —— 3. anaphase 路由 —— */
function anaphaseRoutes() {
  const p = path.join(ROOT, '..', 'anaphase-helix', 'src', 'main.rs');
  const text = read(p);
  if (text == null) return null;
  return (text.match(/\.route\(/g) || []).length;
}

/* —— 4. Tuck 路由（路径去重） —— */
function tuckRoutes() {
  const files = ['lib.rs', 'router.rs'].map(f => path.join(ROOT, '..', 'Tuck', 'crates', 'tuck-gateway', 'src', f));
  const texts = files.map(read);
  if (texts.some(t => t == null)) return null;
  const paths = new Set();
  for (const t of texts) for (const m of t.matchAll(/\.route\(\s*"([^"]+)"/g)) paths.add(m[1]);
  return paths.size;
}

if (require.main === module) {
  const subs = cliSubcommands();
  const http = httpListenSurfaces();
  const aph = anaphaseRoutes();
  const tuck = tuckRoutes();

  /* 行序与既有账本一致：CLI · anaphase · Tuck · HTTP（既有口径写的就是这个顺序，
   * 顺序变了期望值也要跟着变 —— 所以把它固定在这里并写清）。 */
  const rows = [
    ['Cellrix CLI 子命令（排除 clap 的 help）', subs == null ? null : subs.length, subs && subs.join('/')],
    ['anaphase 路由（main.rs 的 .route( 计数）', aph, ''],
    ['Tuck 路由（lib.rs+router.rs，路径去重）', tuck, ''],
    ['Cellrix HTTP 监听面（排除 cfg(test) 与 UDS）', http, ''],
  ];
  for (const [label, v, detail] of rows) {
    const shown = v == null ? 'UNMEASURABLE（兄弟仓/二进制不在）' : v;
    console.log(`  ${label} = ${shown}${detail ? '   [' + detail + ']' : ''}`);
  }
  if (rows.some(r => r[1] == null)) { console.log('  ⚠ 有项不可量 ⇒ 非绿非红（rc=4）'); process.exit(4); }
  const got = rows.map(r => r[1]);
  const same = got.every((v, i) => v === EXPECT[i]);
  console.log(`  口径对账：期望 [${EXPECT.join(',')}] · 实得 [${got.join(',')}] ⇒ ${same ? '一致' : '**不一致**'}`);
  process.exit(same ? 0 : 1);
}

module.exports = { cliSubcommands, httpListenSurfaces, anaphaseRoutes, tuckRoutes, productionOnly };
