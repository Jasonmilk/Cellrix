# Lead review · db-agent conversation workbench tokens (2026-12-22)

## Verified

- `a15dd77 feat(tokens): add conversation workbench semantic role layer` is in Lumtract; repo clean.
- Commit touches only Lumtract: AGENTS/README, workbench semantics guide, token CSS/TS,
  `workbench-tokens.test.ts`, dag manifest. **No Cellrix changes.**
- Re-ran `workbench-tokens.test.ts`: 10/10 passed. Re-ran full `npm test`: 6 files, 73 passed.
- `npm run verify`: exit 0 but **208/209, 1 clay warning**. The warning is
  `lumtract@1.2.0+2026-12-20 输入哈希一致 6/8`.

## Correction to the delivery note

The 6/8 drift is **not pre-existing**: comparing snapshot `sources_sha256` with current files
shows only two DIFFs — `web-viewer/src/design/tokens.ts` and
`web-viewer/src/design/lumtact-tokens.css` — both changed by this very commit. Adding the
workbench layer invalidated the active snapshot's source-input hash. Do not call it “既有 clay
漂移 / 不阻断” without an explicit disposition. Before claiming a green Lumtract state,
db-agent/human should fork the snapshot per `AGENTS.md` (`derive:fork`) or record a human waiver.

## Lead recommendation on the three sign-offs

1. **Token values**: accept the `--wb-*` candidate role layer for Cellrix migration after a
   migration-sized validation; do not silently promote to `active` without human signature.
2. **D-003 / 0.5–1px**: keep unresolved. Use existing feature-local lines and color roles now;
   do not claim width compliance. Decide after real Retina/Pentile evidence or explicit exception.
3. **Accent-area %**: do not adopt a hard numeric gate from DSH observation; keep semantic rules
   (accent only for interaction/running; static tags neutral; hashtags neutral-deep).

## Next

If human confirms item 1, start implementation in the order P0 → P1 → P2 → P3 → P4 from
`docs/PLAN-conversation-ui-2026-12-22.md`.
