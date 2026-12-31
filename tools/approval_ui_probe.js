#!/usr/bin/env node
'use strict';
/**
 * Critical approval WebUI 交互探针（真实 cellrix-cli serve + 真实 live-agent + 本地 HTTP 假上游 + 真实 Chrome headless）。
 *
 * 验证：
 * - 428 pending 卡显示字段，所有 428/resume 字段 HTML 转义（恶意标签仅作文本，不生成元素、不执行脚本）
 * - 复制命令只写文本、不发 HTTP、不执行命令
 * - “续接此工具”请求未返回前 disabled/aria-busy，双击只发一次 POST，body 仅 request_id
 * - 200 成功展示工具结果并明确“只完成这一条待批工具调用，原周期仍为 ApprovalPending，原任务未自动完成”
 * - 500+executed=true journal 失败醒目告警、无“重试”按钮、无自动重试
 * - 403 denied 不显示成功；428 仍 pending 保留 pending 卡；全程无自动 chat/resume
 *
 * 用法：node tools/approval_ui_probe.js
 * 前置：cargo build -p cellrix-cli -p live-agent
 */

const assert = require('assert');
const http = require('http');
const net = require('net');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { spawn } = require('child_process');

const ROOT = path.resolve(__dirname, '..');
const CLI_BIN = process.env.CELLRIX_CLI_BIN || path.join(ROOT, 'target/debug/cellrix-cli');
const LIVE_BIN = process.env.CELLRIX_LIVE_BIN || path.join(ROOT, 'target/debug/live-agent');
const CHROME_BIN = process.env.CHROME_BIN || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

function pendingJson(id, overrides = {}) {
  const approval = {
    request_id: id,
    tool: overrides.tool || 'shell.exec',
    expires_at_ms: 1790000000000,
    action_fingerprint: overrides.action_fingerprint || 'sha256:fp_ui_probe',
    critical_reason: overrides.critical_reason || 'manifest_critical',
    operator_hint: overrides.operator_hint || "/abs/tentacle-operator --security-state-dir '/tmp/state dir'",
  };
  return {
    runtime: 'foundation',
    status: 'approval_pending',
    done: false,
    success: false,
    pending: true,
    error: 'approval_pending',
    reason: 'approval_pending',
    approval: { ...approval },
    ...approval,
    resume: { method: 'POST', path: '/v1/approvals/resume', body: { request_id: id } },
  };
}

function startStub() {
  const state = { requests: [], chat: [], resume: [] };
  const server = http.createServer((req, res) => {
    let raw = '';
    req.on('data', (c) => { raw += c; });
    req.on('end', () => {
      state.requests.push({ path: req.url, body: raw, headers: req.headers });
      const send = (status, obj) => {
        const body = typeof obj === 'string' ? obj : JSON.stringify(obj);
        res.writeHead(status, { 'content-type': 'application/json', 'content-length': Buffer.byteLength(body) });
        res.end(body);
      };
      if (req.url === '/v1/agent/snapshot') {
        return send(200, { projection: { semantic_tree: [], metrics: { degraded: 0 } } });
      }
      if (req.url === '/v1/sessions') return send(200, { periods: [] });
      if (req.url === '/v1/chat') {
        const next = state.chat.shift();
        return next ? send(next.status, next.body) : send(500, { error: 'no queued chat reply' });
      }
      if (req.url === '/v1/approvals/resume') {
        const next = state.resume.shift();
        if (!next) return send(500, { error: 'no queued resume reply' });
        const delay = next.delay || 0;
        return setTimeout(() => send(next.status, next.body), delay);
      }
      return send(404, { error: 'not found' });
    });
  });
  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      resolve({
        server,
        state,
        endpoint: `http://127.0.0.1:${port}`,
        count: (p) => state.requests.filter((r) => r.path === p).length,
        bodies: (p) => state.requests.filter((r) => r.path === p).map((r) => r.body),
      });
    });
  });
}

function freePort() {
  return new Promise((resolve, reject) => {
    const s = net.createServer();
    s.once('error', reject);
    s.listen(0, '127.0.0.1', () => {
      const { port } = s.address();
      s.close(() => resolve(port));
    });
  });
}

function spawnServe(stub) {
  return new Promise((resolve, reject) => {
    const exec = `${LIVE_BIN} --mode stdio ${stub.endpoint}`;
    const child = spawn(CLI_BIN, [
      'serve', '--mode', 'stdio', '--exec', exec, '--bind', '127.0.0.1:0', '--refresh-ms', '100',
    ], { stdio: ['ignore', 'pipe', 'ignore'], detached: true });
    let buf = '';
    const timer = setTimeout(() => reject(new Error('serve ready line timeout')), 15000);
    child.stdout.on('data', (chunk) => {
      buf += chunk.toString();
      const line = buf.split('\n')[0];
      const m = /http:\/\/127\.0\.0\.1:(\d+)\//.exec(line);
      if (m) {
        clearTimeout(timer);
        resolve({ child, port: Number(m[1]), ready: line });
      }
    });
    child.once('exit', (code) => {
      clearTimeout(timer);
      reject(new Error(`serve exited early code=${code} out=${buf}`));
    });
  });
}

async function waitJson(url, timeoutMs = 15000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const r = await fetch(url);
      if (r.ok) return await r.json();
    } catch (_) {}
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`waitJson timeout: ${url}`);
}

class Cdp {
  constructor(wsUrl) {
    this.ws = new WebSocket(wsUrl);
    this.id = 0;
    this.pending = new Map();
    this.ready = new Promise((resolve, reject) => {
      this.ws.onopen = resolve;
      this.ws.onerror = reject;
    });
    this.ws.onmessage = (ev) => {
      const txt = typeof ev.data === 'string' ? ev.data : Buffer.from(ev.data).toString();
      const msg = JSON.parse(txt);
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(JSON.stringify(msg.error)));
        else resolve(msg.result);
      }
    };
  }
  async send(method, params = {}) {
    await this.ready;
    const id = ++this.id;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  close() { try { this.ws.close(); } catch (_) {} }
}

async function main() {
  assert(fs.existsSync(CLI_BIN), `missing ${CLI_BIN}; run cargo build -p cellrix-cli -p live-agent`);
  assert(fs.existsSync(LIVE_BIN), `missing ${LIVE_BIN}; run cargo build -p cellrix-cli -p live-agent`);
  assert(fs.existsSync(CHROME_BIN), `missing Chrome: ${CHROME_BIN}`);

  const stub = await startStub();
  const serve = await spawnServe(stub);
  // 触发 serve 建立 live-agent 连接并取得初始快照
  await waitJson(`http://127.0.0.1:${serve.port}/api/state`);

  const chromePort = await freePort();
  const userDir = fs.mkdtempSync(path.join(os.tmpdir(), 'cellrix-approval-ui-'));
  const chrome = spawn(CHROME_BIN, [
    '--headless=new',
    `--remote-debugging-port=${chromePort}`,
    '--remote-allow-origins=*',
    `--user-data-dir=${userDir}`,
    '--no-first-run', '--no-default-browser-check', '--disable-gpu', '--disable-extensions',
    'about:blank',
  ], { stdio: 'ignore', detached: true });

  const terminateGroup = async (child, graceMs = 800) => {
    if (!child || !child.pid) return;
    const signal = (sig) => {
      try { process.kill(-child.pid, sig); }
      catch (_) { try { child.kill(sig); } catch (_) {} }
    };
    signal('SIGTERM');
    await new Promise((resolve) => {
      if (child.exitCode !== null || child.signalCode !== null) return resolve();
      let done = false;
      const timer = setTimeout(() => {
        if (done) return;
        done = true;
        signal('SIGKILL');
        resolve();
      }, graceMs);
      child.once('exit', () => {
        if (done) return;
        done = true;
        clearTimeout(timer);
        resolve();
      });
    });
    // Also reap any descendant that outlived the group leader.
    signal('SIGKILL');
  };

  let cdp;
  const cleanup = async () => {
    try { cdp && cdp.close(); } catch (_) {}
    await Promise.all([terminateGroup(chrome), terminateGroup(serve.child)]);
    try { stub.server.close(); } catch (_) {}
    try { fs.rmSync(userDir, { recursive: true, force: true }); } catch (_) {}
  };

  try {
    const targets = await waitJson(`http://127.0.0.1:${chromePort}/json/list`);
    const page = targets.find((t) => t.type === 'page') || targets[0];
    cdp = new Cdp(page.webSocketDebuggerUrl);
    await cdp.send('Page.enable');
    await cdp.send('Runtime.enable');
    await cdp.send('Page.addScriptToEvaluateOnNewDocument', { source: 'window.__xss = 0;' });
    await cdp.send('Page.navigate', { url: `http://127.0.0.1:${serve.port}/` });

    const evalJs = async (expression, awaitPromise = true) => {
      const res = await cdp.send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise });
      if (res.exceptionDetails) {
        throw new Error('page eval exception: ' + JSON.stringify(res.exceptionDetails));
      }
      return res.result ? res.result.value : undefined;
    };
    const waitFor = async (expr, label, timeoutMs = 15000) => {
      const deadline = Date.now() + timeoutMs;
      while (Date.now() < deadline) {
        const v = await evalJs(expr);
        if (v) return v;
        await new Promise((r) => setTimeout(r, 50));
      }
      throw new Error(`waitFor timeout: ${label} (${expr})`);
    };

    await waitFor(`document.readyState === 'complete' && !!document.getElementById('send')`, 'page loaded');
    await new Promise((r) => setTimeout(r, 300));
    await evalJs(`Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: (t) => { window.__copied = String(t); return Promise.resolve(); } } }); window.__copied = null;`);

    const sendMessage = async (text) => {
      await evalJs(`(() => { const inp = document.getElementById('inp'); inp.value = ${JSON.stringify(text)}; inp.dispatchEvent(new Event('input', { bubbles: true })); document.getElementById('send').click(); })()`);
    };
    const clickResumeOnce = async () => {
      await evalJs(`document.getElementById('approvalResumeBtn').click()`);
    };

    // ---------- 1) 428 pending（恶意字段转义） ----------
    const xssTool = 'shell.exec<img src=x onerror="window.__xss=11">';
    const xssReason = 'manifest_critical<b>bold</b><script>window.__xss=99</script>';
    const xssFp = 'sha256:fp<svg onload="window.__xss=7">';
    const xssHint = "/abs/tentacle-operator --security-state-dir '/tmp/state <i>dir</i>' # <img src=x onerror=\"window.__xss=88\">";
    const p1 = pendingJson('req_ui_1', { tool: xssTool, critical_reason: xssReason, action_fingerprint: xssFp, operator_hint: xssHint });
    stub.state.chat.push({ status: 428, body: p1 });
    await sendMessage('run critical 1');
    await waitFor(`!!document.querySelector('#approvalSlot [data-approval-pending]')`, 'pending card');
    const pendingDom = await evalJs(`(() => {
      const slot = document.getElementById('approvalSlot');
      const btn = document.getElementById('approvalResumeBtn');
      return {
        text: slot.textContent,
        hint: slot.querySelector('[data-operator-hint]').textContent,
        injected: slot.querySelectorAll('img,script,b,i,svg').length,
        xss: window.__xss,
        buttons: Array.from(slot.querySelectorAll('button')).map(b => b.textContent),
        resumeDisabled: btn.disabled,
        resumeBusy: btn.getAttribute('aria-busy'),
      };
    })()`);
    assert.strictEqual(pendingDom.hint, xssHint, 'operator_hint 必须逐字展示');
    assert(pendingDom.text.includes(xssTool), 'tool 文本必须显示（作为文本）');
    assert(pendingDom.text.includes(xssReason), 'critical_reason 文本必须显示（作为文本）');
    assert(pendingDom.text.includes(xssFp), 'action_fingerprint 文本必须显示');
    assert.strictEqual(pendingDom.injected, 0, '恶意标签绝不能生成 DOM 元素');
    assert.strictEqual(pendingDom.xss, 0, '恶意脚本/事件绝不能执行');
    assert.deepStrictEqual(pendingDom.buttons, ['复制命令', '续接此工具']);
    assert.strictEqual(pendingDom.resumeDisabled, false);
    assert.strictEqual(stub.count('/v1/chat'), 1);
    assert.strictEqual(stub.count('/v1/approvals/resume'), 0, '用户动作前不得自动 resume');

    // 复制命令：只复制文本，不发 HTTP，不执行命令
    await evalJs(`document.getElementById('approvalCopyBtn').click()`);
    await waitFor(`typeof window.__copied === 'string'`, 'copy captured');
    assert.strictEqual(await evalJs(`window.__copied`), xssHint, '复制必须得到原始 operator_hint 文本');
    assert.strictEqual(stub.count('/v1/approvals/resume'), 0, '复制命令不得触发 resume HTTP');
    assert.strictEqual(stub.count('/v1/chat'), 1, '复制命令不得触发 chat HTTP');
    await new Promise((r) => setTimeout(r, 350));
    assert.strictEqual(stub.count('/v1/approvals/resume'), 0, '等待期间不得自动轮询/续接');
    assert.strictEqual(await evalJs(`window.__xss`), 0);

    // ---------- 2) 双击续接：请求未返回前禁用，只 POST 一次；200 成功展示工具结果 ----------
    const resultData = 'done <img src=x onerror="window.__xss=55"><script>window.__xss=66</script>';
    stub.state.resume.push({
      status: 200,
      delay: 500,
      body: {
        runtime: 'foundation', status: 'tool_completed', done: true,
        success: true, ok: true, resumed: true, executed: true, pending: false,
        request_id: 'req_ui_1', tool: xssTool, period_id: 'run-p0002', journal_path: '/tmp/resume.jsonl',
        result: { ok: true, data: resultData, error: '', duration_ms: 7 },
      },
    });
    await evalJs(`(() => { const b = document.getElementById('approvalResumeBtn'); b.click(); b.click(); })()`);
    const inflight = await evalJs(`(() => { const b = document.getElementById('approvalResumeBtn'); return b ? { disabled: b.disabled, busy: b.getAttribute('aria-busy'), text: b.textContent } : null; })()`);
    assert(inflight && inflight.disabled === true && inflight.busy === 'true', '请求未返回前按钮必须禁用/aria-busy: ' + JSON.stringify(inflight));
    await new Promise((r) => setTimeout(r, 180));
    assert.strictEqual(stub.count('/v1/approvals/resume'), 1, '双击只能发一次 resume POST');
    assert.strictEqual(await evalJs(`document.getElementById('approvalResumeBtn')?.disabled`), true, 'in-flight 期间必须保持禁用');
    await waitFor(`!!document.querySelector('#approvalSlot [data-approval-result]') && !document.querySelector('#approvalSlot [data-approval-pending]')`, 'resume result card', 15000);
    const successDom = await evalJs(`(() => {
      const slot = document.getElementById('approvalSlot');
      return { text: slot.textContent, injected: slot.querySelectorAll('img,script,b,i,svg').length, xss: window.__xss, buttons: slot.querySelectorAll('button').length };
    })()`);
    assert(successDom.text.includes('只完成这一条待批工具调用，原周期仍为 ApprovalPending，原任务未自动完成'), '成功结果必须明确单条续接边界');
    assert(successDom.text.includes('HTTP 200'), '结果必须标明上游 HTTP 200');
    assert(successDom.text.includes('done <img src=x onerror='), '工具结果必须展示（作为文本；JSON 引号按 JSON 规则显示）');
    assert(successDom.text.includes('duration_ms'), '工具结果结构必须展示');
    assert.strictEqual(successDom.injected, 0, 'resume 字段同样必须转义');
    assert.strictEqual(successDom.xss, 0);
    assert.strictEqual(successDom.buttons, 0, '结果卡不渲染自动/普通重试按钮');
    assert.strictEqual(stub.count('/v1/approvals/resume'), 1);
    assert.strictEqual(stub.count('/v1/chat'), 1, 'resume 不得触发 chat');
    assert.strictEqual(stub.bodies('/v1/approvals/resume')[0], '{"request_id":"req_ui_1"}', 'resume body 只允许 request_id');
    await new Promise((r) => setTimeout(r, 350));
    assert.strictEqual(stub.count('/v1/approvals/resume'), 1, '成功后不得自动重试');

    // ---------- 3) 500 + executed=true journal 失败：醒目告警、无重试按钮、无自动重试 ----------
    const p2 = pendingJson('req_ui_2', { tool: 'shell.exec', critical_reason: 'critical_2 <b>r</b>', operator_hint: '/abs/op hint2 <img src=x onerror="window.__xss=44">' });
    stub.state.chat.push({ status: 428, body: p2 });
    await sendMessage('run critical 2');
    await waitFor(`document.querySelector('#approvalSlot [data-approval-pending]')?.textContent.includes('req_ui_2')`, 'pending 2');
    const journalError = 'journal write failed <img src=x onerror="window.__xss=90"> EACCES';
    stub.state.resume.push({
      status: 500,
      body: {
        runtime: 'foundation', status: 'approval_resume_journal_failed', done: true,
        success: false, ok: false, resumed: true, executed: true, pending: false,
        request_id: 'req_ui_2', tool: 'shell.exec', period_id: 'run-p0003', journal_path: '/tmp/resume2.jsonl',
        journal_error: journalError, error: 'approval_resume_journal_failed', detail: 'post-exec <b>detail</b>',
        result: { ok: true, data: 'already executed <i>result</i>', error: '', duration_ms: 8 },
      },
    });
    await clickResumeOnce();
    await waitFor(`!!document.querySelector('#approvalSlot [data-approval-result]') && !document.querySelector('#approvalSlot [data-approval-pending]')`, 'journal failure card');
    const journalDom = await evalJs(`(() => {
      const slot = document.getElementById('approvalSlot');
      const alert = slot.querySelector('.approvalAlert');
      return {
        alert: alert ? alert.textContent : '',
        text: slot.textContent,
        buttons: Array.from(slot.querySelectorAll('button')).map(b => b.textContent),
        retryButtonsAnywhere: Array.from(document.querySelectorAll('button')).filter(b => b.textContent.includes('重试')).map(b => b.id + ':' + b.textContent),
        injected: slot.querySelectorAll('img,script,b,i,svg').length,
        xss: window.__xss,
      };
    })()`);
    assert.strictEqual(journalDom.alert, '工具已执行，但本地记录落盘失败，请先核对结果，切勿盲目重试', '必须显示精确告警文案');
    assert.strictEqual(journalDom.buttons.length, 0, '500+executed=true 不得渲染普通“重试”按钮');
    assert.strictEqual(journalDom.retryButtonsAnywhere.length, 0, '500+executed=true 页面不得出现普通“重试”按钮');
    assert(journalDom.text.includes(journalError), 'journal_error 必须展示（文本）');
    assert(journalDom.text.includes('already executed <i>result</i>'), '已执行工具结果必须保留展示（文本）');
    assert(journalDom.text.includes('executed') && journalDom.text.includes('true'));
    assert.strictEqual(journalDom.injected, 0, 'journal 失败字段同样必须转义');
    assert.strictEqual(journalDom.xss, 0);
    assert.strictEqual(stub.count('/v1/approvals/resume'), 2);
    await new Promise((r) => setTimeout(r, 350));
    assert.strictEqual(stub.count('/v1/approvals/resume'), 2, '500 后不得自动重试');

    // ---------- 4) 403 denied：具名失败、不显示成功 ----------
    const p3 = pendingJson('req_ui_3', { critical_reason: 'critical_3' });
    stub.state.chat.push({ status: 428, body: p3 });
    await sendMessage('run critical 3');
    await waitFor(`document.querySelector('#approvalSlot [data-approval-pending]')?.textContent.includes('req_ui_3')`, 'pending 3');
    stub.state.resume.push({
      status: 403,
      body: {
        runtime: 'foundation', status: 'tentacle_approval_denied', done: true,
        success: false, ok: false, resumed: true, executed: false, pending: false,
        request_id: 'req_ui_3', tool: 'shell.exec',
        error: 'tentacle_approval_denied', detail: 'approval_denied_by_operator',
      },
    });
    await clickResumeOnce();
    await waitFor(`document.querySelector('#approvalSlot [data-approval-result]')?.textContent.includes('tentacle_approval_denied')`, 'denied card');
    const deniedDom = await evalJs(`(() => {
      const slot = document.getElementById('approvalSlot');
      return { text: slot.textContent, cls: slot.querySelector('[data-approval-result]').className, buttons: slot.querySelectorAll('button').length };
    })()`);
    assert(deniedDom.text.includes('续接未成功'), '拒绝必须显示未成功');
    assert(!deniedDom.text.includes('续接执行完成'), '拒绝不得显示成功文案');
    assert(deniedDom.cls.includes('fail'), '拒绝卡必须是失败样式');
    assert.strictEqual(deniedDom.buttons, 0);
    assert.strictEqual(stub.count('/v1/approvals/resume'), 3);

    // ---------- 5) resume 仍返回 428 pending：保留 pending 卡，不伪造成功 ----------
    const p4 = pendingJson('req_ui_4', { critical_reason: 'critical_4' });
    stub.state.chat.push({ status: 428, body: p4 });
    await sendMessage('run critical 4');
    await waitFor(`document.querySelector('#approvalSlot [data-approval-pending]')?.textContent.includes('req_ui_4')`, 'pending 4');
    stub.state.resume.push({ status: 428, body: p4 });
    await clickResumeOnce();
    await waitFor(`!!document.querySelector('#approvalSlot [data-approval-result]')`, 'still pending result');
    const stillDom = await evalJs(`(() => {
      const slot = document.getElementById('approvalSlot');
      const btn = document.getElementById('approvalResumeBtn');
      return { text: slot.textContent, hasPending: !!slot.querySelector('[data-approval-pending]'), disabled: btn ? btn.disabled : null };
    })()`);
    assert(stillDom.hasPending, '428 仍 pending 必须保留 pending 卡');
    assert(stillDom.text.includes('仍在待批') && stillDom.text.includes('HTTP 428'), '428 必须如实显示仍在待批');
    assert(!stillDom.text.includes('续接执行完成'), '428 不得显示成功');
    assert.strictEqual(stillDom.disabled, false, '428 后按钮恢复可用（仅在请求未返回前禁用）');
    assert.strictEqual(stub.count('/v1/approvals/resume'), 4);
    await new Promise((r) => setTimeout(r, 350));
    assert.strictEqual(stub.count('/v1/approvals/resume'), 4, '428 后不得自动续接/轮询');

    // ---------- 全局无自动请求 / 无 handle / 无 script 执行 ----------
    assert.strictEqual(stub.count('/v1/chat'), 4, '只有用户发送的 4 次 chat');
    assert.strictEqual(stub.count('/v1/approvals/resume'), 4, '只有用户点击的 4 次 resume');
    for (const r of stub.state.requests) {
      assert(!r.body.includes('apv_'), '请求 body 不得出现 apv_ handle');
      assert(!Object.keys(r.headers).includes('x-tentacle-approval-handle'), '请求不得携带 x-tentacle-approval-handle');
    }
    const finalXss = await evalJs(`window.__xss`);
    assert.strictEqual(finalXss, 0, '整页不得执行任何注入脚本/事件');
    const pageText = await evalJs(`document.body.textContent`);
    assert(!pageText.includes('apv_'), '页面文本不得泄漏 handle');
    console.log(JSON.stringify({
      ok: true,
      checks: [
        '428 pending card fields',
        'all pending/resume fields escaped (0 injected elements, __xss=0)',
        'copy only text, 0 HTTP',
        'resume button disabled/aria-busy while in-flight',
        'double click -> 1 POST, body only request_id',
        '200 tool_completed result + single-call scope note',
        '500 executed=true journal alert exact + 0 retry buttons + no auto retry',
        '403 denied not success',
        '428 resume keeps pending card',
        'no auto chat/resume; chat=4 resume=4; no apv_/handle header',
      ],
    }, null, 2));
    await cleanup();
  } catch (e) {
    console.error('PROBE FAILED:', e && e.stack ? e.stack : e);
    await cleanup();
    process.exit(1);
  }
}

main().then(() => process.exit(0)).catch((e) => { console.error(e); process.exit(1); });
