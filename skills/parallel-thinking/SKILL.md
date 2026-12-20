---
name: parallel-thinking
description: Use the Parallel Thinking MCP server to compare live alternatives, debug competing causes, check evidence and review proposed changes.
---

# Parallel Thinking

Use the connected `parallel-thinking` server. Read this skill before first use and after compaction. Follow your host's rules for scope, timing and authority.

**Name the strongest rival first.** Include keeping current behavior. Test what would change your mind. Weigh cost and preference.

## Calls

1. `start` with `problem`, `kind` and optional `project`, `milestone`. Tag your lane. Reuse the exact `session`.
2. `add` flat `items` atomically. Fix refusals and resend. Use a unique word `key` for retries, IDs or exact names for targets. Parallelize independent branches by ID. On complex batches `preflight:true` only validates. It earns no credit. Resend without it to write.
3. `compare` shows scores, ties, links and checks and may ask a question. `show` brief, full or branch by ID. Give blind reviewers evidence before the leader.
4. Always `conclude` with `summary`. Read outcome and gaps before acting. Ready means structural only. `require_resolved:true` keeps gaps editable. Repair and retry or omit it for an honest uncertain close.

## Choose the kind

`add` takes `{"session":"<handle>","items":[...]}`. Use your evidence.

**verify** excludes a rival by a checked fact. Only rivals take `claim_type`. Facts allow `read`, behavior needs `ran`.
```json
{"op":"node","kind":"rival","text":"cache disabled","claim_type":"fact","prediction":"enabled=false","observation":"enabled=true","refs":["config:12"],"basis":"read"}
```
If it survives, promote to decision or debug with branches in one batch. Link via `from`.
```json
[{"op":"promote","target_kind":"decision"},{"op":"branch","label":"keep","hypothesis":"cheaper"},{"op":"branch","label":"change","hypothesis":"faster","from":"n1"}]
```

**decision** takes 2-4 `alternatives` (label, hypothesis). Two at verify start select decision. Set `criteria` first, including one a rival could win. Ground and score each branch per criterion with rating strong, mixed or weak and a reason. Note narrow margins. Break current top ties pairwise. Recheck after rescoring.
```json
{"op":"versus","criterion":"c1","branch":"A","over":"B","reason":"2 ms vs 3 ms"}
```
Use `even:true` for draws. Challenge the pick against all tied runners-up. If B wins nothing, give a grounded note on A with `"over":"B"`. Give `verdict` pick + chosen, merge + parts or reframe + framing. Send `"reasons":[{"criterion":"c1","reason":"cost"}]` for each criterion, `"traps":[{"branch":"B","trap":"cost"}]` for each rejection and a reversal `flip`.

**debug** seeds A1, B1 from alternatives. Link and test each cause.
```json
[{"op":"node","kind":"assumption","key":"solo","text":"passes alone","check":"run serially","supports":["A1"]},{"op":"check","node":"solo","result":"verified","ref":"test","basis":"ran"}]
```
Give standing IDs in `causes`. Plans prove nothing. If all fail, name what remains unknown.

**findings** needs one grounded row per issue in the batch.
```json
{"op":"node","kind":"row","text":"duplicate","basis":"read","refs":["a:2"],"row":{"cause":"copy","red":"test both","measures":"parity","interfaces":"render","lane":"ui","order":"first"}}
```
Put `agent_change:true` and a keep, change or revert `ruling` inside `row` for reported changes. Keep and reject need causes. Reject disproved claims. Fully address partial truths.

**review** walks every lens, per branch in decisions. Scope negative results. Ground any findings as complete rows.
```json
{"op":"walk","lens":"l1","note":"checked expiry","refs":["store.rs:77"]}
```

## Evidence and closure

- Record terse facts, never private reasoning. Cite actual reads or runs. Give nodes and revisions `refs` and `basis` read, ran or derived. Ground deductions via `depends_on`. Walks need refs alone. Measure decisive numbers or mark assumptions. Check impact before editing.
- Mark key assumptions `critical`. Link `supports` or grounded `contradicts`. Use only `check` for assumption proof. Results verified, falsified or inconclusive replace prior results. Failed premises reopen claims. Renew proof after `revise`, which resets assumptions.
- Match `answer_to` to the open question and subject. A run on B cannot settle A. A flip is hypothetical.
- Verify **resolved** support. Name **provisional** gaps. For no answer send `inconclusive:true` with `check_items` or `owner_questions`, no winner. Keep open checks at the cap.
- Recover handles from handoff. If lost, ask the owner or start fresh. Default expiry is 30 minutes. Never search other sessions or owner history via CLI, HTTP or database. Recheck owner exports. Use `drop` only for immediate removal including any seven-day copy.
