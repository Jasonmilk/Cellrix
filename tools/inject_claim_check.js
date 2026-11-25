#!/usr/bin/env node
/**
 * inject_claim_check.js —— 「记忆注入」断言的环境守护（双向 + 环境快照）。
 *
 * 背景：A 级更正已确立 —— `nodes 恒 0 / injected 从未 >0` **只对 `/tmp` 支成立**，原因是 `mind` 未配置，
 * 既不是「能力不存在」也不是「被移除」。本判据守的就是这条边界，防两个方向被写坏：
 *   ① 把**未配置**读成「注入已发生」（假绿）
 *   ② 把**未配置**读成「能力不存在」（假红/强否定被钉回）
 *
 * 关键设计（按审查意见）：
 *   · `configured` **每轮从活体 health 读**，不写死常量 —— 将来转 true 时旧结论自动失效；
 *   · 双向：false 时两种断言都红；true 且有注入行时「注入已发生」**不红**（否则该绿时反而红）；
 *   · 消息里不许出现「能力不存在」这种持久化结论，只描述当轮事实。
 *
 * 用法：
 *   node tools/inject_claim_check.js --claim injected|absent|nonexistent [--events <dir>] [--url ...]
 *                                  [--configured true|false]  ← 仅测试用，默认读活体
 *   rc=0 断言与当轮环境一致；rc=1 断言与环境矛盾（红）；rc=4 环境不可读（UNMEASURABLE）
 */
const fs = require('fs');
const path = require('path');
const cp = require('child_process');

const arg = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
const URL_ = arg('--url', 'http://localhost:50061');
const EVENTS = arg('--events', process.env.ANAPHASE_EVENTS_DIR || '/tmp/t2round/events');
const CLAIM = arg('--claim', 'nonexistent');
const FORCE = arg('--configured', null);

function readConfigured() {
  if (FORCE === 'true') return { configured: true, source: '--configured（测试用覆写）' };
  if (FORCE === 'false') return { configured: false, source: '--configured（测试用覆写）' };
  const out = cp.execFileSync('curl', ['-sS', '-m', '8', `${URL_}/v1/health`], { encoding: 'utf8' });
  const v = JSON.parse(out);
  const mind = (v.checks || []).find(c => c.name === 'mind');
  if (!mind) throw new Error('health 里没有 mind 项');
  return { configured: mind.configured === true, source: `活体 ${URL_}/v1/health` };
}

function injectedRows() {
  if (!fs.existsSync(EVENTS)) return null;
  if (!fs.statSync(EVENTS).isDirectory()) {
    throw new Error(`--events 必须是 store 目录（当前是文件）：${EVENTS}`);
  }
  let rows = 0, total = 0;
  for (const f of fs.readdirSync(EVENTS).filter(f => f.endsWith('.events.jsonl'))) {
    for (const line of fs.readFileSync(path.join(EVENTS, f), 'utf8').split('\n')) {
      if (!line.trim()) continue;
      let d; try { d = JSON.parse(line); } catch { continue; }
      if (d.type !== 'context/inject') continue;
      total++;
      const v = (d.data || {}).injected_chars;
      if (typeof v === 'number' && v > 0) rows++;
    }
  }
  return { rows, total };
}

let env;
try { env = readConfigured(); } catch (e) {
  console.log(`  UNMEASURABLE  环境不可读：${String(e.message).slice(0, 100)}`);
  process.exit(4);
}
let ev;
try { ev = injectedRows(); } catch (e) {
  console.log(`  UNMEASURABLE  语料不可读：${String(e.message).slice(0, 100)}`);
  process.exit(4);
}
const storeNote = ev ? `store=${EVENTS} · inject 行 ${ev.total} · 其中 injected_chars>0 **${ev.rows}**` : `store=${EVENTS} 不存在`;

const red = [];
if (CLAIM === 'injected' && env.configured === false) {
  red.push('断言「注入已发生」与当轮 `mind.configured=false` 矛盾：未配置 ⇒ 注入不可能发生（这是配置事实，不是能力结论）');
}
if (CLAIM === 'nonexistent') {
  red.push('断言「注入能力不存在」是持久化结论，当轮事实只支持「未配置」；能力与配置是两个轴');
}
if (CLAIM === 'injected' && ev && ev.rows === 0) {
  red.push(`断言「注入已发生」与**声明的语料**矛盾：${EVENTS} 里 injected_chars>0 的行数 = 0`);
}
if (CLAIM === 'absent' && env.configured === true && ev && ev.rows > 0) {
  red.push(`断言「注入未发生」与当轮矛盾：configured=true 且 store 里有 ${ev.rows} 行真注入`);
}

console.log(`  当轮环境：mind.configured=${env.configured}（来源：${env.source}）`);
console.log(`  当轮语料：${storeNote}`);
console.log(`  断言：${CLAIM}`);
for (const r of red) console.log(`  FAIL ${r}`);
if (!red.length) console.log('  PASS 断言与当轮环境一致（未配置 ≠ 能力不存在；该绿时不误红）');
process.exit(red.length ? 1 : 0);
