#!/usr/bin/env node
/**
 * version_matrix_check.js —— 跨仓版本矩阵 + append-only 基线（判红，可自测）。
 *
 * 为什么有它：在它之前，**没有任何一处**能回答"这一组仓是不是配套"。
 * 今天之前所有跨仓读数都靠人肉 `git rev-parse` 粘进报告 —— 粘错一位没人知道。
 *
 * 判什么：
 *   ① 每个仓的 sha 与**活的 git** 逐行相等（改一位 ⇒ 红）；
 *   ② `protocol_version` 与 `transport/src/version.rs` 的常量相等；
 *   ③ append-only 文件**未被改写**：首行 sha256(前 16 位) 相等 且 行数 ≥ 记录值
 *      （增长是预期行为，改写才是违规）。
 *
 * 不判什么：仓之间的语义配套（那是人读矩阵后判断的），也不判"该不该升级"。
 *
 * 退出码：0 全符 · 1 有漂移（逐行具名）· 4 兄弟仓不在本环境（不可量，非绿）
 * 用法：node tools/version_matrix_check.js [--matrix docs/version-matrix.json] [--selftest] [--refresh]
 */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const cp = require('child_process');

const ROOT = path.resolve(__dirname, '..');
const arg = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
const MATRIX = path.resolve(ROOT, arg('--matrix', 'docs/version-matrix.json'));

const sha256_16 = (buf) => crypto.createHash('sha256').update(buf).digest('hex').slice(0, 16);

function liveSha(repoPath, branch) {
  const r = cp.spawnSync('git', ['-C', path.resolve(ROOT, repoPath), 'rev-parse', branch], { encoding: 'utf8' });
  if (r.status !== 0) return null;
  return r.stdout.trim();
}

/* 不用正则：这是**定长前缀 + 数字 + 分号**的结构化读取，字符串扫描更稳且不可能回溯。
 * （owner 2026-12-05：正则易错 ⇒ 能不用就不用；必须用时按 S3 带测试。） */
function protocolVersion() {
  const p = path.join(ROOT, 'transport/src/version.rs');
  if (!fs.existsSync(p)) return null;
  const NEEDLE = 'pub const PROTOCOL_VERSION: u32 = ';
  for (const line of fs.readFileSync(p, 'utf8').split('\n')) {
    const i = line.indexOf(NEEDLE);
    if (i < 0) continue;
    const rest = line.slice(i + NEEDLE.length);
    const end = rest.indexOf(';');
    if (end <= 0) continue;
    const digits = rest.slice(0, end).trim();
    if (!/^\d+$/.test(digits)) return null; // 单字符类判据，非解析
    return parseInt(digits, 10);
  }
  return null;
}

function checkMatrix(matrix, root) {
  const red = [];
  let unmeasurable = 0;

  for (const r of matrix.repos) {
    const live = liveSha(r.path, r.branch);
    if (live == null) { unmeasurable += 1; continue; }
    /* **自指**：本仓那一行记录的是"上一次确认时"的 HEAD，而每次提交都会移动它 ⇒
     * 判它必然红一次，且红了之后刷新再提交又红 —— 那是把判据做成跑步机。
     * 口径：本仓行只作"记录"，不参与比对（与 branch-map 对自指行的处理同一口径）；
     * 兄弟仓行照判，改一位照样红。需要强制比本仓时加 `--strict-self`。 */
    const isSelf = path.resolve(root, r.path) === path.resolve(root);
    if (isSelf && !process.argv.includes('--strict-self')) continue;
    if (live !== r.sha) red.push(`sha 漂移：${r.name} 记录 ${r.sha} ≠ 实取 ${live}`);
  }

  const pv = protocolVersion();
  if (pv != null && matrix.protocol_version !== pv) {
    red.push(`PROTOCOL_VERSION 记录 ${matrix.protocol_version} ≠ 源码 ${pv}`);
  }

  for (const a of matrix.append_only || []) {
    const p = path.join(root, a.file);
    if (!fs.existsSync(p)) { red.push(`append-only 文件不见了：${a.file}`); continue; }
    const text = fs.readFileSync(p);
    const firstLine = text.slice(0, text.indexOf(0x0a) + 1);
    const got = sha256_16(firstLine);
    if (a.first_line_sha256 && got !== a.first_line_sha256) {
      red.push(`append-only **被改写**：${a.file} 首行哈希 ${got} ≠ 记录 ${a.first_line_sha256}`);
    }
    const lines = text.toString('utf8').split('\n').filter((l) => l !== '').length;
    if (typeof a.min_lines === 'number' && lines < a.min_lines) {
      red.push(`append-only **变短**：${a.file} 现存 ${lines} 行 < 记录下限 ${a.min_lines}`);
    }
  }
  return { red, unmeasurable };
}

function selftest() {
  const os = require('os');
  const d = fs.mkdtempSync(path.join(os.tmpdir(), 'vm-selftest-'));
  const red = [];

  // ① 正常：sha 与文件一致
  const mk = (name, body) => { const p = path.join(d, name); fs.writeFileSync(p, body); return p; };
  const ledger = mk('l.jsonl', '{"a":1}\n{"a":2}\n');
  const good = {
    repos: [], protocol_version: protocolVersion(), append_only: [
      { file: 'l.jsonl', first_line_sha256: sha256_16(Buffer.from('{"a":1}\n')), min_lines: 2 },
    ],
  };
  if (checkMatrix(good, d).red.length !== 0) red.push('正常矩阵不应红');

  // ② 增长不算违规
  fs.appendFileSync(ledger, '{"a":3}\n');
  if (checkMatrix(good, d).red.length !== 0) red.push('append-only 增长被误判为违规');

  // ③ 改写首行必须红
  const rewritten = mk('l2.jsonl', '{"a":9}\n{"a":2}\n');
  const bad = { repos: [], protocol_version: protocolVersion(), append_only: [
    { file: 'l2.jsonl', first_line_sha256: sha256_16(Buffer.from('{"a":1}\n')), min_lines: 2 },
  ] };
  if (!checkMatrix(bad, d).red.some((x) => x.includes('被改写'))) red.push('改写首行没有被抓住');
  void rewritten;

  // ④ 变短必须红
  const short = { repos: [], protocol_version: protocolVersion(), append_only: [
    { file: 'l.jsonl', first_line_sha256: sha256_16(Buffer.from('{"a":1}\n')), min_lines: 99 },
  ] };
  if (!checkMatrix(short, d).red.some((x) => x.includes('变短'))) red.push('变短没有被抓住');

  if (red.length) { red.forEach((r) => console.log('  FAIL ' + r)); return 1; }
  console.log('  PASS 自测：一致不红 / 增长不红 / 改写红 / 变短红');
  return 0;
}

if (require.main === module) {
  if (process.argv.includes('--selftest')) process.exit(selftest());
  if (!fs.existsSync(MATRIX)) { console.error(`★ 输入失效：矩阵不存在（${MATRIX}）`); process.exit(3); }
  const matrix = JSON.parse(fs.readFileSync(MATRIX, 'utf8'));

  if (process.argv.includes('--refresh')) {
    for (const r of matrix.repos) { const s = liveSha(r.path, r.branch); if (s) r.sha = s; }
    matrix.protocol_version = protocolVersion();
    matrix.recorded_at = new Date().toISOString().slice(0, 10);
    for (const a of matrix.append_only || []) {
      const p = path.join(ROOT, a.file);
      if (!fs.existsSync(p)) continue;
      const text = fs.readFileSync(p);
      a.first_line_sha256 = sha256_16(text.slice(0, text.indexOf(0x0a) + 1));
      a.min_lines = text.toString('utf8').split('\n').filter((l) => l !== '').length;
    }
    fs.writeFileSync(MATRIX, JSON.stringify(matrix, null, 2) + '\n');
    console.log('  已刷新（仅当本轮确实确认过这一组时使用）');
    process.exit(0);
  }

  const { red, unmeasurable } = checkMatrix(matrix, ROOT);
  console.log(`  记录于 ${matrix.recorded_at} · 仓 ${matrix.repos.length} · append-only ${(matrix.append_only || []).length}`);
  if (red.length) { red.forEach((r) => console.log('  FAIL ' + r)); process.exit(1); }
  if (unmeasurable === matrix.repos.length) { console.log('  ⚠ 兄弟仓全不在本环境 ⇒ 不可量（非绿）'); process.exit(4); }
  if (unmeasurable > 0) { console.log(`  ⚠ ${unmeasurable} 个仓不在本环境 ⇒ 部分不可量（非绿）`); process.exit(4); }
  console.log('  PASS 矩阵与活 git 逐行相等 · 协议版本相等 · append-only 未被改写');
  process.exit(0);
}

module.exports = { checkMatrix, sha256_16, liveSha, protocolVersion };
