// R2 behavior harness: timeout / queue / a11y checks against the real page template
// extracted from cli/src/serve.rs, with /api/* intercepted by fixture.mjs.
import {CDP} from './cdp_driver.mjs';
import {fixtureInit} from './fixture.mjs';
import {readFileSync, writeFileSync} from 'node:fs';
import http from 'node:http';
import {fileURLToPath} from 'node:url';

const repo = new URL('../../../../../', import.meta.url);
const rs = readFileSync(new URL('cli/src/serve.rs', repo), 'utf8');
const marker = 'let html = r##"';
const a = rs.indexOf(marker) + marker.length;
const b = rs.indexOf('"##;', a);
if (a < marker.length || b < 0) throw new Error('page template markers not found');
const raw = rs.slice(a, b)
  .replace('__REFRESH_MS__', '100')
  .replace('__SEND_KEY__', 'enter');
const evidenceDir = fileURLToPath(new URL('.', import.meta.url));
const shot = (name) => new URL('../' + name, import.meta.url).pathname;
const server = http.createServer((req, res) => {
  res.writeHead(200, {'content-type': 'text/html; charset=utf-8'});
  res.end(raw);
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const base = `http://127.0.0.1:${server.address().port}/`;
const c = await CDP.launch('/tmp/cellrix-ui/chrome-r2-' + process.pid);
const results = {};
const failures = [];
const ok = (cond, label, detail) => {
  if (!cond) {
    failures.push(label + (detail ? ': ' + detail : ''));
    console.error('FAIL', label, detail || '');
  } else {
    console.log('PASS', label, detail || '');
  }
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function ready(extra = '', viewport = {width: 1440, height: 900}) {
  await c.newPage(base, viewport, fixtureInit() + extra);
  await c.waitFor('typeof lastState!=="undefined" && lastState && document.querySelectorAll("#messages .msg").length===4', 8000);
  await sleep(250);
}
async function setInput(text) {
  await c.eval(`(()=>{const el=document.querySelector('#inp'); el.value=${JSON.stringify(text)}; el.dispatchEvent(new Event('input',{bubbles:true}));})()`);
}
async function clickSend() { await c.eval(`document.querySelector('#send').click()`); }
async function clickRetrySend() { await c.eval(`document.querySelector('[data-retry-send]').click()`); }
async function clickQueue() { await c.eval(`document.querySelector('#queueBtn').click()`); }
async function waitSettledNoError() {
  await c.waitFor(`!sending && !document.querySelector('.senderror') && document.querySelector('#send').textContent==='发送'`, 8000);
}

try {
  // ---------- A1: ok:false ----------
  await ready();
  await c.eval(`window.__actionMode='fail'`);
  await setInput('失败草稿A');
  await clickSend();
  await c.waitFor(`!sending && !!document.querySelector('.senderror')`, 5000);
  const a1 = JSON.parse(await c.eval(`JSON.stringify({
    code: sendError && sendError.code, detail: sendError && sendError.detail, recoverable: sendError && sendError.recoverable,
    inp: document.querySelector('#inp').value,
    alertCount: document.querySelectorAll('[role="alert"]').length,
    errorText: document.querySelector('.senderror').innerText,
    diag: document.querySelector('.errraw').textContent,
    bodies: window.__actionBodies, log: window.__actionLog,
    retryBtn: !!document.querySelector('[data-retry-send]')
  })`));
  console.log('A1_OK_FALSE', JSON.stringify(a1));
  ok(a1.code === 'send_failed', 'ok:false maps to send_failed');
  ok(a1.inp === '失败草稿A', 'ok:false preserves draft');
  ok(a1.alertCount === 1 && a1.errorText.includes('发送失败') && a1.errorText.includes('草稿已保留'), 'ok:false shows one role=alert with kept-draft hint');
  ok(a1.diag.includes('code: send_failed') && a1.diag.includes('recoverable: true'), 'ok:false diagnosis carries code/recoverable');
  ok(a1.bodies.length === 1 && a1.bodies[0].action_id === 'send_message' && a1.bodies[0].parameters.message === '失败草稿A', 'ok:false send body carries message');
  await c.screenshot(shot('r2-error-ok-false-1440.png'));
  // retry while still failing: draft must survive again
  await clickRetrySend();
  await c.waitFor(`window.__actionBodies.length===2 && !sending`, 5000);
  const a1b = JSON.parse(await c.eval(`JSON.stringify({inp:document.querySelector('#inp').value, code:sendError&&sendError.code, bodies:window.__actionBodies.map(b=>b.parameters&&b.parameters.message)})`));
  console.log('A1_RETRY_FAIL', JSON.stringify(a1b));
  ok(a1b.inp === '失败草稿A' && a1bcodeOk(a1b), 'failed retry keeps matching draft text');
  function a1bcodeOk(x) { return x.code === 'send_failed' && x.bodies.length === 2 && x.bodies[0] === '失败草稿A' && x.bodies[1] === '失败草稿A'; }
  // retry succeeds
  await c.eval(`window.__actionMode='ok'`);
  await clickRetrySend();
  await c.waitFor(`window.__actionBodies.length===3 && window.__pendingActions.length===1`, 5000);
  await c.eval(`window.__pendingActions.shift()()`);
  await c.waitFor(`!sending && document.querySelectorAll('#messages .msg').length===6 && !document.querySelector('.senderror')`, 8000);
  const a1c = JSON.parse(await c.eval(`JSON.stringify({inp:document.querySelector('#inp').value, msgs:document.querySelectorAll('#messages .msg').length, text:document.querySelector('#messages').innerText, log:window.__actionLog})`));
  console.log('A1_RETRY_OK', JSON.stringify({inp:a1c.inp, msgs:a1c.msgs, log:a1c.log, hasNew:a1c.text.includes('已收到：失败草稿A')}));
  ok(a1c.msgs === 6 && a1c.text.includes('已收到：失败草稿A') && a1c.log.length === 3, 'retry after ok:false succeeds with same prompt');
  results.a1 = a1;

  // ---------- A2: network_error ----------
  await ready();
  await c.eval(`window.__actionMode='network'`);
  await setInput('网络失败草稿B');
  await clickSend();
  await c.waitFor(`!sending && !!document.querySelector('.senderror')`, 5000);
  const a2 = JSON.parse(await c.eval(`JSON.stringify({code:sendError&&sendError.code, detail:sendError&&sendError.detail, inp:document.querySelector('#inp').value, errorText:document.querySelector('.senderror').innerText, diag:document.querySelector('.errraw').textContent, bodies:window.__actionBodies})`));
  console.log('A2_NETWORK', JSON.stringify(a2));
  ok(a2.code === 'network_error', 'network reject maps to network_error');
  ok(a2.inp === '网络失败草稿B' && a2.errorText.includes('连接不上 Cellrix 服务'), 'network error preserves draft and explains service unreachable');
  ok(a2.diag.includes('code: network_error') && a2.bodies.length === 1 && a2.bodies[0].parameters.message === '网络失败草稿B', 'network error diagnosis/body correct');
  await c.eval(`window.__actionMode='ok'`);
  await clickRetrySend();
  await c.waitFor(`window.__pendingActions.length===1 && window.__actionBodies.length===2`, 5000);
  await c.eval(`window.__pendingActions.shift()()`);
  await c.waitFor(`!sending && document.querySelectorAll('#messages .msg').length===6 && !document.querySelector('.senderror')`, 8000);
  ok((JSON.parse(await c.eval(`JSON.stringify(window.__actionBodies.map(b=>b.parameters.message))`)))[1] === '网络失败草稿B', 'network retry sends same prompt');
  results.a2 = a2;

  // ---------- A3: 20s timeout ----------
  await ready();
  await c.eval(`window.__actionMode='hang'`);
  await setInput('超时草稿C');
  const t0 = Date.now();
  await clickSend();
  await c.waitFor(`sending===true && document.querySelector('#send').disabled`, 2000);
  await c.waitFor(`!sending && !!document.querySelector('.senderror')`, 26000);
  const elapsed = Date.now() - t0;
  const a3 = JSON.parse(await c.eval(`JSON.stringify({code:sendError&&sendError.code, detail:sendError&&sendError.detail, inp:document.querySelector('#inp').value, errorText:document.querySelector('.senderror').innerText, diag:document.querySelector('.errraw').textContent, bodies:window.__actionBodies, note:document.querySelector('#note').textContent, retryBtn:!!document.querySelector('[data-retry-send]')})`));
  console.log('A3_TIMEOUT', JSON.stringify({elapsedMs: elapsed, ...a3}));
  ok(elapsed >= 19500 && elapsed <= 25000, 'timeout fires at ~20s', `elapsed=${elapsed}`);
  ok(a3.code === 'timeout' && a3.errorText.includes('网络请求超时，消息没有确认送达'), 'timeout code/reason explicit');
  ok(a3.inp === '超时草稿C' && a3.retryBtn, 'timeout preserves draft and offers retry');
  ok(a3.diag.includes('code: timeout') && a3.bodies.length === 1 && a3.bodies[0].parameters.message === '超时草稿C', 'timeout diagnosis/body correct');
  await c.screenshot(shot('r2-timeout-error-1440.png'));
  await c.eval(`window.__actionMode='ok'`);
  await clickRetrySend();
  await c.waitFor(`window.__pendingActions.length===1 && window.__actionBodies.length===2`, 5000);
  await c.eval(`window.__pendingActions.shift()()`);
  await c.waitFor(`!sending && document.querySelectorAll('#messages .msg').length===6 && !document.querySelector('.senderror')`, 8000);
  const a3b = JSON.parse(await c.eval(`JSON.stringify({bodies:window.__actionBodies.map(b=>b.parameters.message), text:document.querySelector('#messages').innerText})`));
  ok(a3b.bodies[1] === '超时草稿C' && a3b.text.includes('已收到：超时草稿C'), 'timeout retry sends same prompt and settles');
  results.a3 = {...a3, elapsedMs: elapsed};

  // ---------- B1: 20-item queue cap + processing ----------
  await ready();
  await setInput('队列首条');
  await clickSend();
  await c.waitFor(`window.__pendingActions.length===1 && sending`, 3000);
  for (let i = 1; i <= 20; i++) {
    await setInput('排队-' + i);
    await clickQueue();
    const q = JSON.parse(await c.eval(`JSON.stringify({n:sendQueue.length, inp:document.querySelector('#inp').value})`));
    if (q.n !== i || q.inp !== '') { throw new Error(`queue add ${i} failed: ${JSON.stringify(q)}`); }
  }
  await setInput('排队-21');
  await clickQueue();
  const b1full = JSON.parse(await c.eval(`JSON.stringify({n:sendQueue.length, note:document.querySelector('#note').textContent, inp:document.querySelector('#inp').value, log:window.__actionLog, bodies:window.__actionBodies.map(b=>b.parameters.message)})`));
  console.log('B1_FULL', JSON.stringify(b1full));
  ok(b1full.n === 20 && b1full.note === '队列已满（最多 20 条）' && b1full.inp === '排队-21', '21st queued message rejected at 20 cap with hint and retained draft');
  ok(b1full.log.length === 1, 'queueing never bypasses active send / sends early');
  await c.screenshot(shot('r2-queue-full-1440.png'));
  // release first; queue shifts by one; replenish to prove cap recovers
  await c.eval(`window.__pendingActions.shift()()`);
  await c.waitFor(`window.__pendingActions.length===1 && window.__actionLog.length===2`, 5000);
  const b1next = JSON.parse(await c.eval(`JSON.stringify({n:sendQueue.length, body:window.__actionBodies[1].parameters.message, inp:document.querySelector('#inp').value})`));
  console.log('B1_NEXT', JSON.stringify(b1next));
  ok(b1next.n === 19 && b1next.body === '排队-1', 'after first turn finishes queue sends next in order');
  await setInput('补位');
  await clickQueue();
  const b1repl = JSON.parse(await c.eval(`JSON.stringify({n:sendQueue.length, inp:document.querySelector('#inp').value})`));
  ok(b1repl.n === 20 && b1repl.inp === '', 'queue accepts a new item after one slot frees');
  // drain remaining queued items: 排队-1..20 + 补位 while action body currently carries 排队-1
  const queued = Array.from({length: 20}, (_, i) => '排队-' + (i + 1)).concat(['补位']);
  const expected = ['队列首条', ...queued];
  for (let qi = 0; qi < queued.length; qi++) {
    const idx = qi + 1;
    await c.waitFor(`window.__actionBodies.length===${idx + 1} && window.__pendingActions.length===1`, 5000);
    const cur = await c.eval(`window.__actionBodies[${idx}].parameters.message`);
    if (cur !== queued[qi]) throw new Error(`queue order mismatch at ${qi}: ${cur} != ${queued[qi]}`);
    await c.eval(`window.__pendingActions.shift()()`);
    if (qi === queued.length - 1) await waitSettledNoError();
  }
  const b1done = JSON.parse(await c.eval(`JSON.stringify({bodies:window.__actionBodies.map(b=>b.parameters.message), log:window.__actionLog, sendQueue:sendQueue.slice(), msgs:document.querySelectorAll('#messages .msg').length, text:document.querySelector('#messages').innerText, sending:sending})`));
  console.log('B1_DONE', JSON.stringify({count:b1done.bodies.length, orderOk:JSON.stringify(b1done.bodies)===JSON.stringify(expected), logCount:b1done.log.length, msgs:b1done.msgs, queue:b1done.sendQueue.length, sending:b1done.sending}));
  ok(JSON.stringify(b1done.bodies) === JSON.stringify(expected), 'all queued messages sent in exact order without duplicates');
  ok(b1done.msgs === 48 && b1done.sendQueue.length === 0 && !b1done.sending && b1done.log.length === 22, 'queue drains to empty with 22 sends / 48 DOM messages');
  ok(expected.every((m) => b1done.text.includes('已收到：' + m)), 'every queued message got one new projected turn');
  results.b1 = {full: b1full, next: b1next, bodies: b1done.bodies, msgs: b1done.msgs};

  // ---------- B2: failure keeps sendQueue, no out-of-order/early send ----------
  await ready();
  await setInput('失败链-首条');
  await clickSend();
  await c.waitFor(`window.__pendingActions.length===1 && sending`, 3000);
  await setInput('失败链-A'); await clickQueue();
  await setInput('失败链-B'); await clickQueue();
  await c.eval(`window.__actionMode='fail'`);
  await c.eval(`window.__pendingActions.shift()()`);
  await c.waitFor(`!sending && !!document.querySelector('.senderror')`, 8000);
  const b2fail = JSON.parse(await c.eval(`JSON.stringify({bodies:window.__actionBodies.map(b=>b.parameters.message), log:window.__actionLog, queue:sendQueue.slice(), inp:document.querySelector('#inp').value, note:document.querySelector('#note').textContent, code:sendError&&sendError.code, msgs:document.querySelectorAll('#messages .msg').length, text:document.querySelector('#messages').innerText})`));
  console.log('B2_FAIL', JSON.stringify({...b2fail, text:b2fail.text.slice(-120)}));
  ok(JSON.stringify(b2fail.bodies) === JSON.stringify(['失败链-首条','失败链-A']), 'failed queued item does not allow next queue item to send early');
  ok(b2fail.code === 'send_failed' && b2fail.queue.length === 1 && b2fail.queue[0] === '失败链-B', 'sendQueue preserved with remaining item after failure');
  ok(b2fail.inp === '失败链-A' && b2fail.note.includes('发送失败；已排队 1 条尚未发送'), 'failed queued prompt restored to draft and remaining count shown');
  ok(b2fail.msgs === 6 && !b2fail.text.includes('已收到：失败链-A') && !b2fail.text.includes('已收到：失败链-B'), 'failed queued sender did not append synthetic reply');
  await c.eval(`window.__actionMode='ok'`);
  await clickRetrySend();
  await c.waitFor(`window.__pendingActions.length===1 && window.__actionBodies.length===3`, 5000);
  await c.eval(`window.__pendingActions.shift()()`);
  await c.waitFor(`window.__pendingActions.length===1 && window.__actionBodies.length===4`, 5000);
  const b2b = JSON.parse(await c.eval(`JSON.stringify({bodies:window.__actionBodies.map(b=>b.parameters.message), queue:sendQueue.slice()})`));
  ok(b2b.bodies[2] === '失败链-A' && b2b.bodies[3] === '失败链-B' && b2b.queue.length === 0, 'retry failed queued prompt first, then preserved next item');
  await c.eval(`window.__pendingActions.shift()()`);
  await waitSettledNoError();
  await c.waitFor(`document.querySelectorAll('#messages .msg').length===10`, 8000);
  const b2done = JSON.parse(await c.eval(`JSON.stringify({msgs:document.querySelectorAll('#messages .msg').length, text:document.querySelector('#messages').innerText, log:window.__actionLog, bodies:window.__actionBodies.map(b=>b.parameters.message)})`));
  console.log('B2_DONE', JSON.stringify({msgs:b2done.msgs, log:b2done.log, bodies:b2done.bodies, hasA:b2done.text.includes('已收到：失败链-A'), hasB:b2done.text.includes('已收到：失败链-B')}));
  ok(b2done.msgs === 10 && b2done.log.length === 4 && b2done.text.includes('已收到：失败链-A') && b2done.text.includes('已收到：失败链-B'), 'after explicit retry queue completes in order with no duplicate delivery');
  results.b2 = {fail: b2fail, done: b2done.bodies};

  // ---------- C: a11y / live region + mutation evidence ----------
  await ready();
  const attrs = JSON.parse(await c.eval(`JSON.stringify({
    messages: {role:document.querySelector('#messages').getAttribute('role'), live:document.querySelector('#messages').getAttribute('aria-live'), relevant:document.querySelector('#messages').getAttribute('aria-relevant'), atomic:document.querySelector('#messages').getAttribute('aria-atomic')},
    live: {role:document.querySelector('#live').getAttribute('role'), live:document.querySelector('#live').getAttribute('aria-live'), atomic:document.querySelector('#live').getAttribute('aria-atomic')},
    assertive: document.querySelectorAll('[aria-live="assertive"]').length
  })`));
  console.log('C_ATTRS', JSON.stringify(attrs));
  ok(attrs.messages.role === 'log' && attrs.messages.live === 'polite' && attrs.messages.relevant === 'additions text', 'transcript is polite log');
  ok(attrs.live.live === 'polite' && attrs.assertive === 0, 'streaming region is polite, no assertive region');
  // start a pending send to get live stream, then observe streaming DOM mutations
  await setInput('流式无障碍检查');
  await clickSend();
  await c.waitFor(`window.__pendingActions.length===1 && sending && !!live`, 3000);
  await c.eval(`(()=>{
    window.__mut={messages:[],live:[]};
    const watch=(id,key)=>{ const el=document.getElementById(id); new MutationObserver(ms=>{ for(const m of ms) window.__mut[key].push({type:m.type, added:m.addedNodes.length, removed:m.removedNodes.length}); }).observe(el,{childList:true,subtree:true,characterData:true}); };
    watch('messages','messages'); watch('live','live');
    window.__mut.messages=[]; window.__mut.live=[];
  })()`);
  const streamRes = JSON.parse(await c.eval(`(async()=>{
    for(let i=0;i<5;i++){ onLiveEvent({data:JSON.stringify({event:'text_message_content',data:{message_id:'stream',delta:'片'}})}); await new Promise(r=>setTimeout(r,80)); }
    return JSON.stringify({liveText:document.querySelector('#live').innerText, mut:window.__mut});
  })()`));
  console.log('C_STREAM_MUT', JSON.stringify({liveText:streamRes.liveText.replace(/\s+/g,' ').slice(0,120), liveMutations:streamRes.mut.live.length, messageMutations:streamRes.mut.messages.length, sample:streamRes.mut.live.slice(0,3)}));
  ok(streamRes.liveText.includes('片片片片片'), 'live stream appends all deltas');
  ok(streamRes.mut.live.length >= 5, 'each streaming delta rewrites the #live block (observed child-list mutations)', JSON.stringify(streamRes.mut.live.slice(0,5)));
  console.log('C_STREAM_NOTE', JSON.stringify({messageRewritesObserved:streamRes.mut.messages.length, sample:streamRes.mut.messages.slice(0,2)}));
  // finish send; observe full transcript rewrite
  await c.eval(`window.__mut={messages:[],live:[]}`);
  await c.eval(`window.__pendingActions.shift()()`);
  await waitSettledNoError();
  await c.waitFor(`document.querySelectorAll('#messages .msg').length===6`, 8000);
  const settleMut = JSON.parse(await c.eval(`JSON.stringify(window.__mut)`));
  console.log('C_SETTLE_MUT', JSON.stringify({messagesMutations:settleMut.messages.length, sample:settleMut.messages.slice(0,5), liveMutations:settleMut.live.length}));
  ok(settleMut.messages.length > 0, 'settling re-renders #messages via innerHTML replacement (observed mutations)', JSON.stringify(settleMut.messages.slice(0,4)));
  // ok:false error: alert appears; repeated renderMessages recreates alert node
  await c.eval(`window.__actionMode='fail'`);
  await setInput('错误播报检查');
  await clickSend();
  await c.waitFor(`!sending && !!document.querySelector('.senderror')`, 5000);
  const errState = JSON.parse(await c.eval(`JSON.stringify({alertCount:document.querySelectorAll('[role="alert"]').length, alertText:document.querySelector('.senderror').innerText.slice(0,80)})`));
  console.log('C_ALERT', JSON.stringify(errState));
  ok(errState.alertCount === 1 && errState.alertText.includes('发送失败'), 'error renders exactly one role=alert');
  const alertRecreate = JSON.parse(await c.eval(`(async()=>{ window.__alertRef=document.querySelector('.senderror'); window.__mut={messages:[],live:[]}; renderMessages(lastState); renderMessages(lastState); await new Promise(r=>setTimeout(r,50)); return JSON.stringify({replaced:window.__alertRef!==document.querySelector('.senderror'), alertCount:document.querySelectorAll('[role="alert"]').length, mutations:window.__mut.messages.length}); })()`));
  console.log('C_ALERT_RERENDER', JSON.stringify(alertRecreate));
  ok(alertRecreate.replaced && alertRecreate.alertCount === 1 && alertRecreate.mutations >= 1, 'full transcript rewrite replaces alert node on every re-render');
  await c.send('Accessibility.enable');
  const ax = await c.send('Accessibility.getFullAXTree');
  const axInteresting = ax.nodes.filter((n) => {
    const role = n.role && n.role.value;
    const props = n.properties || [];
    return role === 'log' || role === 'alert' || props.some((p) => ['live','atomic','relevant','busy'].includes(p.name));
  }).map((n) => ({
    role: n.role && n.role.value,
    name: (n.name && n.name.value || '').slice(0, 80),
    props: Object.fromEntries((n.properties || []).filter((p) => ['live','atomic','relevant','busy'].includes(p.name)).map((p) => [p.name, p.value && p.value.value]))
  }));
  console.log('C_AX', JSON.stringify(axInteresting));
  ok(axInteresting.some((n) => n.role === 'log' && n.props.live === 'polite'), 'Chromium AX tree exposes transcript as live=polite log');
  ok(axInteresting.some((n) => n.role === 'alert'), 'Chromium AX tree exposes error as alert');
  results.c = {attrs, stream: {liveMutations: streamRes.mut.live.length, sample: streamRes.mut.live.slice(0,5)}, settleMutations: settleMut.messages.length, alertRecreate, ax: axInteresting};
  results.exceptions = c.lastExceptions || [];
  results.failures = failures;
  writeFileSync(evidenceDir + 'r2-behavior.json', JSON.stringify(results, null, 2));
  console.log('RESULT', failures.length ? `FAIL (${failures.length})` : 'PASS');
} catch (e) {
  console.error('HARNESS_FAIL', e.stack || e);
  console.log('EXCEPTIONS', JSON.stringify(c.lastExceptions || []));
  failures.push(String(e));
  results.failures = failures;
  try { writeFileSync(evidenceDir + 'r2-behavior.json', JSON.stringify(results, null, 2)); } catch (_) {}
} finally {
  await c.close();
  server.close();
  process.exit(failures.length ? 1 : 0);
}
