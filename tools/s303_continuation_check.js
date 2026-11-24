#!/usr/bin/env node
/**
 * s303_continuation_check.js —— S303「续接断裂点」的四条判据（真跑）。
 *
 * 判据（成文 = docs/Cellrix-里程碑与验收标准-对比V12.md §3 / S303 · :350-372）：
 *   ① 点最新节点 ⇒ 从最新段继续（不做成新根）
 *   ② 选中任意中间节点 ⇒ 从那里继续（不只有最新可续接）
 *   ③ 手动选定分叉目标后发送 ⇒ 新段 parent == 选定段（不被重置为最新段）
 *   ④ 终帧必须给出 period_id（客户端唯一能精确续接的句柄；只有 job_id 时
 *      多段 job 会解析成 Ambiguous ⇒ 每轮都成新根 = 原缺陷）
 *
 * 变异（必须能红）：把客户端目标函数换成"总是用最新段"⇒ ③ 必须失败。
 *
 * 用法：node tools/s303_continuation_check.js [--events /tmp/t2round/events] [--url http://localhost:50061]
 *      rc=0 全过；rc=1 有判据失败；rc=4 环境不可用（服务或目录缺失 ⇒ UNMEASURABLE，不是绿）
 */
const fs = require('fs');
const path = require('path');

const arg = (name, dflt) => {
  const i = process.argv.indexOf(name);
  return i > 0 ? process.argv[i + 1] : dflt;
};
const URL = arg('--url', 'http://localhost:50061');
const DIR = arg('--events', process.env.ANAPHASE_EVENTS_DIR || '/tmp/t2round/events');

function periods() {
  return fs.readdirSync(DIR)
    .filter(f => f.endsWith('.events.jsonl'))
    .map(f => ({ id: f.replace(/\.events\.jsonl$/, ''), mtime: fs.statSync(path.join(DIR, f)).mtimeMs }))
    .sort((a, b) => b.mtime - a.mtime);
}

function resumeFromOf(periodId) {
  const f = path.join(DIR, periodId + '.events.jsonl');
  for (const line of fs.readFileSync(f, 'utf8').split('\n')) {
    if (!line.trim()) continue;
    let d; try { d = JSON.parse(line); } catch { continue; }
    if (d.type === 'context/inject') return (d.data || {}).resume_from || null;
  }
  return null;
}

function send(target, message) {
  /* curl, not fetch: this endpooint answers as an SSE stream and node's fetch
   * aborts the read on keep-alive teardown, which reads as "fetch failed" even
   * though the round completed. curl gives us the same bytes the browser sees. */
  const body = JSON.stringify(target ? { message, job_id: target } : { message });
  const text = require('child_process').execFileSync('curl', [
    '-sS', '-m', '120', '-X', 'POST', `${URL}/v1/chat`,
    '-H', 'content-type: application/json', '-H', 'accept: text/event-stream',
    '--data-binary', body,
  ], { encoding: 'utf8', maxBuffer: 32 * 1024 * 1024 });
  let done = null;
  for (const frame of text.split('\n\n')) {
    if (!frame.startsWith('data: ')) continue;
    let o; try { o = JSON.parse(frame.slice(6)); } catch { continue; }
    if (o.done) done = o;
  }
  if (!done) throw new Error('no done frame');
  return done;
}

/* 客户端目标函数（与 helix-window/server.js 的 chooseTarget 同形）：钉住优先 */
const chooseTarget = (pinned, last) => pinned || last || null;
/* 变异：把"钉住优先"改成"总是最新"——判据 ③ 必须因此变红 */
const chooseTargetMutant = (pinned, last) => last || null;

(async () => {
  if (!fs.existsSync(DIR)) { console.error(`UNMEASURABLE: 目录不存在 ${DIR}`); process.exit(4); }
  const ps = periods();
  if (ps.length < 3) { console.error(`UNMEASURABLE: 少于 3 段，无法选中间节点（现 ${ps.length}）`); process.exit(4); }
  const latest = ps[0].id, middle = ps[2].id;
  const results = [];
  const check = (name, ok, detail) => { results.push({ name, ok, detail }); };

  // ① 点最新 ⇒ 从最新段继续 + ④ 终帧带 period_id
  const r1 = await send(latest, '答一个字：好');
  const p1 = r1.period_id || null;
  check('④ 终帧 period_id', !!p1, `period_id=${p1 || 'MISSING'}（旧行为只有 job_id=${r1.job_id || '?'}）`);
  check('① 点最新 ⇒ 续接', !!p1 && resumeFromOf(p1) === latest, `new=${p1} resume_from=${p1 ? resumeFromOf(p1) : 'n/a'} 期望=${latest}`);

  // ② 中间节点 ⇒ 从那里继续
  const r2 = await send(middle, '答一个字：好');
  const p2 = r2.period_id || null;
  check('② 中间节点 ⇒ 续接', !!p2 && resumeFromOf(p2) === middle, `new=${p2} resume_from=${p2 ? resumeFromOf(p2) : 'n/a'} 期望=${middle}`);

  // ③ 手动钉住中间节点后再发一次 ⇒ 仍以该段为父（不被"最新段"覆盖）
  const pinnedTarget = middle;
  const target3 = chooseTarget(pinnedTarget, latest);
  const r3 = await send(target3, '答一个字：好');
  const p3 = r3.period_id || null;
  check('③ 钉住不被覆盖', !!p3 && resumeFromOf(p3) === middle,
    `target=${target3} new=${p3} resume_from=${p3 ? resumeFromOf(p3) : 'n/a'} 期望=${middle}`);

  // ③' 客户端代码事实（静态）：发送必须带 job_id；钉住目标不得被 done 覆盖
  const winPath = arg('--window', '/Users/jason/Developer/Jasonmilk/helix-window/server.js');
  if (fs.existsSync(winPath)) {
    const src = fs.readFileSync(winPath, 'utf8');
    const sendsTarget = /job_id:\s*t/.test(src) && /chooseTarget\(pinnedTarget, currentPeriod\)/.test(src);
    const keepsPinned = /if \(!pinnedTarget\) currentPeriod = created/.test(src);
    check('③\' 客户端带 job_id 且不覆盖钉住', sendsTarget && keepsPinned,
      `sendsTarget=${sendsTarget} keepsPinned=${keepsPinned} file=${path.basename(winPath)}`);
  } else {
    check("③' 客户端带 job_id 且不覆盖钉住", false, `UNMEASURABLE: 未找到 ${winPath}`);
  }

  // 变异：同一输入走"总是最新"的目标函数 ⇒ ③ 必须红
  const mutantTarget = chooseTargetMutant(pinnedTarget, latest);
  const r4 = await send(mutantTarget, '答一个字：好');
  const p4 = r4.period_id || null;
  const mutantRed = !!p4 && resumeFromOf(p4) === latest;   // 用了"最新"⇒ 与期望(中间)不同
  check('变异 总是最新 ⇒ 红', mutantRed, `mutant_target=${mutantTarget} new=${p4} resume_from=${p4 ? resumeFromOf(p4) : 'n/a'}`);

  const pass = results.filter(r => r.ok).length;
  for (const r of results) console.log(`  ${r.ok ? 'PASS' : 'FAIL'}  ${r.name}  ${r.detail}`);
  console.log(`  合计 ${pass}/${results.length} · store=${DIR}`);
  process.exit(pass === results.length ? 0 : 1);
})().catch(e => { console.error('UNMEASURABLE:', e.message); process.exit(4); });
