# Lead final review · R1–R4（2026-12-22 第二轮）

**Verdict: accept R1–R4 and integrate live as up16.**
Baseline `7a4c4b4`; reviewed `b29a730` (R1), `885f385` (R2), Lumtract `c84d2c7` (R3),
`dcba733` (R4), report `b934cf6`. No README/AGENTS restoration was undone; no live touched by db-agent.

## Independently verified

- `cargo test -p cellrix-cli --bin cellrix-cli`: **17 passed / 0 failed**.
- R4 targeted tests (the three formerly-red test binaries): **4 + 3 + 12 passed / 0 failed**.
- Extracted page script `node --check`: PASS; repo clean before my review edits.
- Lumtract: `derive:check` PASS, `npm run verify` **220/220**, `npm test` **73/73**,
  `npm run build` PASS. New snapshot `lumtract@1.3.0+2026-12-22` is active; 1.2.0 is superseded;
  `--wb-*` is in `candidate_inputs`, no human-signed fields filled. I did not re-run `dag-generator`
  this round; db-agent reported it exit 0 with no manifest diff.
- **Live integration**: built current Cellrix; stopped only up15 tree; up16 is healthy
  (50050/50051/50052/50061/60052/60053). The user’s then-current conversation
  `run-99383f6a73ea4aa8-p006b296979000000` (anchor `run-535…c21000007`) was restored: 16 messages.
- Live 1680: sidebar x=0/w=280; `#messages` has 16 messages; final message is helix;
  `[data-retry-last]` visible/not disabled/height 44px with title
  `重试上一条：把上一条提问作为新一轮重新发送，旧回答保留`; no role=alert; role=log.
  Screenshot: `assets/db-agent-ui-2026-12-22/lead2-live-1680.png`.
- R1 screenshots from db-agent show the retry button after the last answer, busy disabled, and
  after a retry both old and new answers are present.
- R3 snapshot: `candidate_inputs` records the `--wb-*` layer as candidate; `inputs.sources_sha256`
  now matches current docs/tokens; 1.2.0 superseded; `derive:check` reports 1.3.0 consistent.
- R4: only `cli/tests/*` changed; reasons are consistent with the actual baseline: app read count
  from a 2026-12-19 update path, JS spread syntax mistaken for Rust slicing, stale page copy and
  stale `/api/action` response-shape assertion. No product behaviour changed.
- Added one small lead test hardening: after R4 replaced the old “半成品” copy assertion, it no
  longer asserted any self-description. I added `只读观察 + 动作桥` (present in the current footer)
  back to `serve_is_loopback_read_only.rs`; the 12-test target still passes. Commit is this file’s
  commit.

## Not verified / residual (do not overclaim)

1. `cargo test --all-features --no-fail-fast` was **not** rerun to completion by lead; earlier it
   timed out after 20 min. R4 fixed the four observed baseline failures and targeted tests pass,
   but there is **no all-features green claim**.
2. I did not rerun the R2 browser harness; I reviewed its committed raw logs and results
   (timeout ≈20082ms, three error codes, 20-queue cap, order, a11y mutation observations).
   Its evidence is isolated fixture, not a live send.
3. Live send / `重试上一条` click was not exercised against the real user conversation (to avoid
   adding a turn). R1 click path is proven by the db-agent browser harness, and live shows the
   button + correct guard semantics. Live send smoke remains a human/lead follow-up.
4. True stop/cancel and true fork/rewind regenerate still do not exist; R1 is explicitly a
   **new turn with old answer kept**, not replacement. 20s timeout is browser-side abort: if the
   server accepted the action and later completes, a user retry can create two turns. This is a
   known consequence, not solved by the UI.
5. a11y: DOM/AX/mutation evidence shows the whole `#messages` and `#live` innerHTML are rewritten;
   actual screen-reader replay is **unverified**. Append-only/independent live node is the
   recommended follow-up.
6. `--wb-*` remains candidate only: it is recorded in `candidate_inputs`, not promoted to active
   DTCG `tokens` or human-signed. D-003 0.5/1px line width still unresolved. `README.zh-CN.md`
   restored at `8416860`; `AGENTS.md` intentionally removed, not restored.
