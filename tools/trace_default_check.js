#!/usr/bin/env node
/**
 * trace_default_check.js —— 「trace 默认状态」断言 ↔ 成文标注 ↔ 当轮配置 三者一致性。
 *
 * 为什么只做 trace：五项 `configured=false` 里只有它有成文「预期状态」标注
 * （`anaphase-helix/docs/PLAN.md:38`「`reasoning_trace_path` 可选开启」+
 *   `docs/archive/growth/2026-09-14-record-oldest.md:167`「None=默认关闭」）。
 * 其余四项**无标注** ⇒ 一律 UNMEASURABLE，不判"预期/非预期"（配置意图不替裁）。
 *
 * 判据（双向）：
 *   · 断言「默认关闭」：要求**标注存在**且**当轮 configured=false**；configured=true ⇒ 红（断言被现况反驳）
 *   · 断言「默认开启」：要求**标注不存在或说默认开**且**configured=true**；否则红
 *   · 不依赖活体且无 `--configured` ⇒ rc=4 UNMEASURABLE（不猜）
 *
 * 用法：node tools/trace_default_check.js --claim off|on [--anaphase <repo>] [--url ...] [--configured true|false]
 */
const fs = require('fs');
const path = require('path');
const cp = require('child_process');

const arg = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
const ROOT = path.resolve(__dirname, '..');
const ANA = arg('--anaphase', path.resolve(ROOT, '../anaphase-helix'));
const URL_ = arg('--url', 'http://localhost:50061');
const CLAIM = arg('--claim', 'off');
const FORCE = arg('--configured', null);

/* 成文标注：在 PLAN.md 里找「可选开启」类句子（找不到 = 无标注） */
function annotation() {
  const plan = path.join(ANA, 'docs/PLAN.md');
  if (!fs.existsSync(plan)) return null;
  const lines = fs.readFileSync(plan, 'utf8').split('\n');
  for (let i = 0; i < lines.length; i++) {
    if (/reasoning_trace_path/.test(lines[i]) && /(可选开启|默认关闭|opt-?in)/i.test(lines[i])) {
      return { file: `${ANA}/docs/PLAN.md`, line: i + 1, text: lines[i].trim().slice(0, 90) };
    }
  }
  return null;
}

function liveConfigured() {
  if (FORCE === 'true') return { v: true, src: '--configured（测试覆写）' };
  if (FORCE === 'false') return { v: false, src: '--configured（测试覆写）' };
  const v = JSON.parse(cp.execFileSync('curl', ['-sS', '-m', '8', `${URL_}/v1/health`], { encoding: 'utf8' }));
  const t = (v.checks || []).find(c => c.name === 'trace');
  if (!t) throw new Error('health 里没有 trace 项');
  return { v: t.configured === true, src: `活体 ${URL_}/v1/health` };
}

const ann = annotation();
let cfg;
try { cfg = liveConfigured(); } catch (e) {
  console.log(`  UNMEASURABLE  当轮配置读不到：${String(e.message).slice(0, 80)}`);
  process.exit(4);
}

const red = [];
console.log(`  成文标注：${ann ? `${ann.file}:${ann.line} 「${ann.text}」` : '（无）'}`);
console.log(`  当轮配置：trace.configured=${cfg.v}（${cfg.src}）`);
console.log(`  断言：默认${CLAIM === 'on' ? '开启' : '关闭'}`);

if (CLAIM === 'off') {
  if (!ann) red.push('断言「默认关闭」但**无成文标注**支撑 ⇒ 该断言目前是自拟口径');
  if (cfg.v) red.push('断言「默认关闭」被当轮反驳：configured=true');
}
if (CLAIM === 'on') {
  if (ann) red.push('断言「默认开启」与成文标注矛盾：标注写的是可选/默认关');
  if (!cfg.v) red.push('断言「默认开启」被当轮反驳：configured=false');
}
for (const r of red) console.log(`  FAIL ${r}`);
if (!red.length) console.log('  PASS 断言 ↔ 标注 ↔ 当轮配置 三者一致');
process.exit(red.length ? 1 : 0);
