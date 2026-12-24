# DB-agent handoff · Stage 2 visual port（2026-12-25）

> 交给人转给 DB-agent。**本轮目标是把 Cellrix WebUI 真正做成人类要的轻看稿效果，不是再补一次合同。**
> 请不要用“DSH/水之波光很有感觉”这种描述做验收；以具体样张、截图、可量测的差异为准。

## 一句话目标（建议版）

**以 `stage1-light-demo/water-gleam-demo.html`（v17，sha256 `f4652068…`）为视觉样张，把 Cellrix 的真实 `/` 页面主对话区域（topbar → 消息列 → 输入卡）做到尽量接近样张，同时保留 Cellrix 原有会话/发送等全部功能。**

不要改写成“通过 Stage 0 的 21/21”或“跑过旧版合同”。那已经做到了，**人类看过，认为与 v17 样张差距很大**。

## 先看：当前做到哪了（不要再犯的错）

- 当前 Cellrix：`81b21cc`（代码）+ `a304409`（review 引用更新），分支 `rs`。
- 已做（仅脚手架，不是视觉移植）：
  - 20 个 Stage 0 token 进入 `cli/src/serve.rs` 的 `:root`；可复用字段 alias 到现有 `--wb-*`。
  - `#composer` 是 focus owner、`#inp` 是 focus input；`#topbar` 是 `data-focus-clip`、`#transcript` 是 `data-focus-scroll`；替换了旧 double-outline。
  - `#turnOverview` 的 mark 已改为**由 `/api/state.messages` 的 driver 回合动态生成**（当前 9 个），点按滚动到对应消息。
  - `#chatView` 包住 `#messages.msg-ai`/`#live`；会话树 summary 加 `.turn-outline-row`。
  - 新增单测 `serve::projection_note_tests::stage2_stage0_consumption_baseline_is_wired`；保持全部旧测试过。
- **旧 DSH v13 contract verifier 打 live 从 12/21 → 21/21；这只证明变量/hook/几何关系在，不证明 v17 的观感、布局、排版、动效与交互。**
  - 21/21 后我仍然说“可以用上了”，人类认为“与我的 html 差距大、失望”；这是上一轮的失误。
  - **本次验收以 v17 的实际效果和截图为准，不以旧合同数字为准。**
- 已写入 `docs/reviews/stage2-stage0-consumption-2026-12-24.md`：完整 12→21 证据。
- 还未做：v17 的视觉/布局/字阶/间距/输入卡结构等全套迁移；C4 注入；真机键盘。见 `STAGE2-READING-2026-12-24.json` 的 gaps。
- 原 Stage 0 manifest（`42cae8…`）保留；人类“接受A”后另有 A1 manifest `9db0fbac…`：**主 WebUI 消费 `/api/state`，`/frame` 只留终端 TUI**。
  - `/frame` 不再是主 Web 的验收路径；别再按字面 `/frame` 改造主 Web。
  - 不要再开 `/frame` 的弯路：I.84 已把它降级，主 `/` 的现有测试还禁止主页嵌 `<iframe>`。

## 关键文件（只读来源；不要改它们的哈希）

工作根：`/Users/jason/Doubao/chats/2026-12-24/new-chat-6/`

- 视觉样张：`stage1-light-demo/water-gleam-demo.html` → **sha256 `f465206863b7e22df5009fca78828e85610a738881533c0a7c55db3c4e4115d6`，86322 bytes，v17**。
  - 旁边有 `build-light-demo.mjs`、`verify-light-demo.mjs`、`light-reading.json`、`merge-receipt.json`。
  - 视觉验收要读 `lead-review-v17-2026-12-24.md` 的 F-01/F-02/F-03（长 token 换行、换行折叠、`.prose` 长链接/表格）——这些都是真人指出的细节。
- 当前 Stage 2 读数：`STAGE2-READING-2026-12-24.json`（sha `ed9767ff…`）。
- 入口/授权记录：`STAGE2-ENTRY-CONFIRMATION-2026-12-24.json`；`STAGE2-A1-ACCEPTANCE-2026-12-24.json`；`DSH-STAGE-0-CONSUMPTION-CONTRACT-A1.json`（sha `9db0fbac…`）。
- 改了哪些代码：`/Users/jason/Developer/Jasonmilk/Cellrix/cli/src/serve.rs`（完整差异：`git show 81b21cc`）。
- 旧合同 verifier：`/Users/jason/Doubao/chats/2026-12-24/new-chat-6/dsh-v13-c7-handoff-159c774/dsh-v13/contract/verify.mjs`。**只当 sanity check，不是本次视觉验收。**

## 项目依赖 / 环境

- **Node**：v22.23.2；npm 10.9.8。`stage1-light-demo` 的 builder/verifier 只需要 Node 内置模块（除 v17 verifier 调 Chrome CDP）。
- **Chrome**：`/Applications/Google Chrome.app/Contents/MacOS/Google Chrome`。缺 Chrome 时 v17 / contract verifier 的 behavior checks 会 incomplete/fail；不要填假绿。
- **Rust**：Cellrix 是 Cargo workspace；构建 `cellrix-cli` 会改 `Cellrix/target/debug/cellrix-cli`（live 的 serve 子进程用它）。
- **Anaphase live**：`/Users/jason/Developer/Jasonmilk/anaphase-helix/target/debug/up`，配置 `ANAPHASE_CONFIG=/Users/jason/.helix/anaphase-live.toml`，cwd 必须是 `anaphase-helix`。
  - up 会起本机多服务，端口：**50050** Cellrix serve（WebUI）、**50051** Tentacle、**50052** Helix-Mind、**50061** Anaphase、**60052** Tuck、**60053** FlowModus。
  - Web 看 50050；`/api/state` 是当前事实；发送/恢复用 `POST /api/action`。
- **visual target 的其它依赖（v17 verifier 的绝对路径，仍在本机）**：`/Users/jason/Developer/Jasonmilk/lumtract-v14`、`/Users/jason/Doubao/chats/2026-12-23/dsh-v14-candidate`、`stage1-water-gleam-probe`（rev4），以及 `stage1-light-demo/merge-receipt.json` 等。它们都有 hash 检查，不能随意改。
- **A1 stage0 contract 的 --source**：`/tmp/lumtract-c7-7f3e4f2`（from lumtract commit `7f3e4f2`；若丢了可重建：`cd /Users/jason/Developer/Jasonmilk/lumtract && git archive 7f3e4f2 | tar -x -C /tmp/lumtract-c7-7f3e4f2`）。这是旧 21 项 verifier 的来源快照。

## 当前 live（交接时点）

- up19 pid **82604**，serve child 82636（以 `lsof -iTCP:50050 -sTCP:LISTEN` 为准）。
- 当前会话 root `run-99383f6a73ea4aa8-p006b296979000000`，anchor `run-fac7d98b26393a8b-p006b2a31e6000000`，**18 条消息**，status partner。
- 另有另一个 `./target/debug/up`（交接时 pid 83266，孩子 defunct、**不监听 50050**）——不要当成 live，也不要在未确认前杀掉。
- 旧 `/tmp/helix_l2_live_up*.pid` 文件很多是**过期**的；不要用 `cat` 的 PID 直接 kill。用端口归属和 `ps` 树确认。

### 重启 live 的安全步骤（改完 `serve.rs` 并 build 后）

1. 先保存当前 root + 最新 anchor：
   ```python
   st = json.load(urllib.request.urlopen('http://127.0.0.1:50050/api/state'))
   root = next(n['content'].get('conversation_root','') for n in st['nodes'] if n.get('id') == 'status')
   idx = json.load(urllib.request.urlopen('http://127.0.0.1:50050/api/session-index?limit=1000'))
   anchor = sorted([p for p in idx['periods'] if p.get('conversation_id') == root], key=lambda p:p.get('first_ts') or '')[-1]['period_id']
   ```
   交接时值是上面的 root/anchor/18 条。
2. `lsof -iTCP:50050 -sTCP:LISTEN` 找 serve 子进程 → 它的父进程才是当前 `up`（不是总是 pid 文件）。只杀这一棵 up 树。
3. 重新启动：
   ```bash
   cd /Users/jason/Developer/Jasonmilk/anaphase-helix
   nohup env ANAPHASE_CONFIG=/Users/jason/.helix/anaphase-live.toml ./target/debug/up \
     > /tmp/helix_l2_live_up20.log 2>&1 & echo $! > /tmp/helix_l2_live_up20.pid
   ```
   等六端口；`tail -5 /tmp/helix_l2_live_up20.log` 应看到 WebUI 就绪。
4. 等 50050 就绪后，用保存的 root/anchor POST `resume_session`：
   ```json
   {"action_id":"resume_session","parameters":{"conversation_id":"<root>","period_id":"<anchor>"}}
   ```
   轮询 `/api/state` 直到 `messages.items.length == 18`；别把 0 条当恢复成功。
5. `git status` 应干净后再交接。

## 怎么构建 / 测试 / 调试

### Cellrix

```bash
cd /Users/jason/Developer/Jasonmilk/Cellrix
cargo test -p cellrix-cli --bin cellrix-cli
cargo test -p cellrix-cli --test serve_is_loopback_read_only
cargo build -p cellrix-cli --bin cellrix-cli
```
- 交接时：bin **18 passed**，serve loopback **12 passed**，build exit 0。
- `cargo test -p cellrix-cli --no-fail-fast` 曾 **600s 超时 (exit 124)**；此前完成的 targets 都 pass，但**不能宣称整包全绿**。本次不要用“full suite green”作结论。
- 改了页面文案/属性后，旧测试里有些**精确字符串断言**会红（上一轮改动了 topbar、composer、messages 4 条）；应按原语义更新，不要为了过测删断言。
- JS 语法可抽 `page()` 里 `<script>` 到 `/tmp` 再 `node --check`；Chrome CDP 才是真实 DOM 验证。

### 验证当前基线（只作 sanity，不作视觉验收）

```bash
cd /Users/jason/Doubao/chats/2026-12-24/new-chat-6/dsh-v13-c7-handoff-159c774/dsh-v13
node contract/verify.mjs --contract contract --target http://127.0.0.1:50050/ \
  --source /tmp/lumtract-c7-7f3e4f2 --report /tmp/stage2-contract-check.json
```
当前应 `exit 0 / verdict pass / 21/21`，报告 sha 曾 `e0efbc29…`。**但这不是 v17 视觉验收。**

### 视觉样张检查（理解目标）

```bash
cd /Users/jason/Doubao/chats/2026-12-24/new-chat-6/stage1-light-demo
# 先备份 light-reading.json 再跑；它会重写这个文件（generated_at/opacity 会变）
node verify-light-demo.mjs
```
交接时样张读数：顶层 10/10、screen-budget 92/92、water-gleam 47/47、runtime errors 0。
**这个命令测的是独立 `water-gleam-demo.html`，不是 Cellrix 真页面**；不要拿它的通过说 Cellrix 已达成 v17。

### 截屏

- 普通 `chrome --headless --screenshot` 在这个有 SSE/setInterval 的页面上会挂住（60s 还不退）。
- 用 CDP：`/tmp/cellrix-stage2-screenshot.mjs`（交接时存在；复制到别处/重写皆可）：等页面 ready + 有 messages + pill 不是“连接中…”后再 `Page.captureScreenshot`；1440×900、390×844（mobile true + touch）各一张。
- 不要以“旧合同 21/21”截图替代视觉对比；要真的把 `water-gleam-demo.html` 与 `/` 在同一视口/主题下并排看。
- 当前 live 主题是 `dark`（面板可能受用户主题影响）；v17 样张是 light。视觉对比先固定 `data-theme` / 截图条件，别拿暗色 live 和亮色样张凭感觉比。

## 交接给 DB-agent 的具体任务

1. 先写一份**真实的画面差距清单**（不是代码清单）：同一 1440×900/390×844、同一主题、同一消息状态下，比较 v17 样张和 Cellrix `/`：
   - 版心/栏宽、侧栏与 topbar、字号/行高/间距、颜色/表面/边界、消息气泡、输入卡/发送区、focus、动效、空态/长内容等；
   - 每项写 `样张值/当前值/差多少/是否在本次范围`。
2. 定一个**可判定的视觉验收口径**：保留哪些 Cellrix 功能；v17 是单列静态样张，Cellrix 有侧栏、详情抽屉、状态行等——请显式决定“哪些区保留/让位”，不要暗删功能也不要假装样张里有的都必须一模一样。
3. 再做代码；做完输出：改动文件、截图（1440/390，主要状态）、能复现的命令/读数、剩余差异。**不要只交 21/21**。
4. 守住红线：不加新端点、不存第二份偏好、不再手写独立 CSS 主题层（用现有 `--wb-*` 语义层）、不开 Gate C、不新增审计层、不改冻结 C7/Stage0 A1、不代签/不写品味通过。
5. 可逆：大改前留 commit；随时能回到 `81b21cc`/`a304409` 并恢复 live。不要动另一个不监听 50050 的 up。

## 选 98% DSH（v17 样张）还是豆包桌面端

- **建议选 1：以 v17 样张为准，做到主对话区的视觉接近。** 这是目前唯一有样张源码、固定 hash、已有逐项测量/修复记录和截图的目标，能具体比对、能停。把“DSH”明确指成 **`water-gleam-demo.html` v17**，不要只说“DSH 的效果”。
- 不要用无定义的“98%”作验收：**改为按 1440/390 截图 + 固定状态逐项验收**；百分比只当口头目标，不能当测量阈值。
- **不要选 2（豆包桌面端）作为这个任务目标**：它没有现成样张/代码/测量口径，是整产品级外观（多屏、原生控件、字体资产、动效、各状态），会变成无底洞，且会偏离人类先前选的“水之波光 + v14/v17”方向。
- 若以后真想做豆包，只挑**一张具体静态截图 + 一个具体场景**做单点临摹，先别当整站目标。
- “98% DSH”还有一个范围坑：v17 是单列轻看稿，**没有** Cellrix 的侧栏/详情/状态行。建议明确：**主对话区按 v17，侧栏等参考其 token/视觉语法但保留 Cellrix 功能；这些不属于 98% 范围。**

## 不应再做的

- 不要再把旧 C7 `21/21` 或旧“10 门通过”当成“v17 已接入”；
- 不要再以“合同没问题”带过人类目视差异；
- 不要回退 A1 去走 `/frame` 主线；
- 不要先把 `water-gleam-demo.html` 的静态假数据整块嵌进真实页面就算接上；
- 不要在未检查端口/进程树时按旧 PID 文件重启，不要把 `run-99383…` 的 18 条会话丢掉。
