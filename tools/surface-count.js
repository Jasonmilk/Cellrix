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
/* **2026-12-12：期望值随开面同批改**（owner 要"先看到界面" ⇒ `serve` 子命令 + 1 个回环只读面）。
 * 规则（写在 §4.11.7）：开面/开路由必须与期望值改在**同一提交**，否则本工具当场红。 */
const EXPECT = arg('--expect', '6,19,4,1').split(',').map(x => parseInt(x, 10));

const read = (p) => { try { return fs.readFileSync(p, 'utf8'); } catch { return null; } };
const productionOnly = (text) => { const i = text.indexOf('#[cfg(test)]'); return i < 0 ? text : text.slice(0, i); };

/* —— 1. Cellrix CLI 子命令 —— */
/** 纯函数：从 `--help` 文本里取子命令（可被自测直接喂夹具）。 */
function parseSubcommandsFromHelp(out) {
  const i = out.indexOf('Commands:');
  if (i < 0) return [];
  const lines = out.slice(i).split('\n').slice(1);
  const cmds = [];
  for (const l of lines) {
    if (/^\s*$/.test(l)) break;
    const m = l.match(/^\s{2}([a-z][a-z0-9-]*)\s/);
    if (m && m[1] !== 'help') cmds.push(m[1]); // ← 口径：排除 clap 自动生成的 help
  }
  return cmds;
}

function cliSubcommands(root = ROOT) {
  const bin = path.join(root, 'target/debug/cellrix-cli');
  if (!fs.existsSync(bin)) return null;
  return parseSubcommandsFromHelp(cp.execFileSync(bin, ['--help'], { encoding: 'utf8' }));
}

/* —— 2. Cellrix HTTP 监听面 —— */
function httpListenSurfaces(root = ROOT) {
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
    walk(path.join(root, r));
  }
  return hits;
}

/* —— 3. anaphase 路由 —— */
function anaphaseRoutes(root = ROOT) {
  const p = path.join(root, '..', 'anaphase-helix', 'src', 'main.rs');
  const text = read(p);
  if (text == null) return null;
  return (text.match(/\.route\(/g) || []).length;
}

/* —— 4. Tuck 路由（路径去重） —— */
function tuckRoutes(root = ROOT) {
  const files = ['lib.rs', 'router.rs'].map(f => path.join(root, '..', 'Tuck', 'crates', 'tuck-gateway', 'src', f));
  const texts = files.map(read);
  if (texts.some(t => t == null)) return null;
  const paths = new Set();
  for (const t of texts) for (const m of t.matchAll(/\.route\(\s*"([^"]+)"/g)) paths.add(m[1]);
  return paths.size;
}

/** 自测：用临时夹具证明**口径真的在生效**（CI 能跑；不需要兄弟仓）。 */
function selftest() {
  const os = require('os');
  const d = fs.mkdtempSync(path.join(os.tmpdir(), 'surface-selftest-'));
  const red = [];

  // ① help 文本：clap 的 help 必须被排除
  const help = 'Commands:\n  run       Run the TUI\n  audit     Fetch\n  help      Print help\n\nOptions:\n';
  const subs = parseSubcommandsFromHelp(help);
  if (JSON.stringify(subs) !== JSON.stringify(['run', 'audit'])) red.push(`子命令解析错：${JSON.stringify(subs)}`);

  // ② 监听面：cfg(test) 之后的不计，UDS 不计
  const dir = path.join(d, 'ui', 'src');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'a.rs'), [
    'fn prod() { let l = TcpListener::bind("0.0.0.0:1"); }',
    '#[cfg(test)]',
    'mod tests { fn t() { let l = TcpListener::bind("127.0.0.1:0"); } }',
  ].join('\n'));
  fs.writeFileSync(path.join(dir, 'b.rs'), 'fn u() { let s = UnixListener::bind("/tmp/x"); }\n');
  const http = httpListenSurfaces(d);
  if (http !== 1) red.push(`监听面计数错：期望 1（只有生产那行），实得 ${http}`);

  // ③ 路由：anaphase 按调用数，Tuck 按路径去重
  fs.mkdirSync(path.join(d, '..', 'anaphase-helix', 'src'), { recursive: true });
  fs.writeFileSync(path.join(d, '..', 'anaphase-helix', 'src', 'main.rs'),
    'x.route("/a", p(a)).route("/b", p(b)).route("/c", p(c));\n');
  fs.mkdirSync(path.join(d, '..', 'Tuck', 'crates', 'tuck-gateway', 'src'), { recursive: true });
  fs.writeFileSync(path.join(d, '..', 'Tuck', 'crates', 'tuck-gateway', 'src', 'lib.rs'), '.route("/a", p(a))\n.route("/a", p(a))\n');
  fs.writeFileSync(path.join(d, '..', 'Tuck', 'crates', 'tuck-gateway', 'src', 'router.rs'), '.route("/a", p(a))\n.route("/b", p(b))\n');
  const aph = anaphaseRoutes(d);
  const tuck = tuckRoutes(d);
  if (aph !== 3) red.push(`anaphase 路由计数错：期望 3，实得 ${aph}`);
  if (tuck !== 2) red.push(`Tuck 去重后路径数错：期望 2，实得 ${tuck}`);

  if (red.length) { for (const r of red) console.log(`  FAIL ${r}`); return 1; }
  console.log('  PASS 自测：help 排除 / cfg(test) 排除 / UDS 排除 / Tuck 路径去重');
  return 0;
}

if (require.main === module) {
  if (process.argv.includes('--selftest')) process.exit(selftest());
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

module.exports = { cliSubcommands, httpListenSurfaces, anaphaseRoutes, tuckRoutes, productionOnly, parseSubcommandsFromHelp, selftest };
