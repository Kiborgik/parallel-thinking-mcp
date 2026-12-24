---
name: parallel-thinking
description: Use the Parallel Thinking MCP server to compare live alternatives, debug competing causes, check evidence and review proposed changes.
---

# Parallel Thinking

Use the connected `parallel-thinking` server. Read this skill before the first use and after compaction. Your host's rules decide scope, timing and permission.

**Name the strongest rival first.** Keeping things as they are counts as one. Look for what would change your mind. Weigh cost and preference.

## Calls

1. `start` takes `problem`, `kind` and optional `project` and `milestone`. Agents working in parallel tag their lane. Keep the exact `session` handle from the reply. A `run-…` label is only a name.
2. `add` takes `{"session":"<handle>","items":[...]}`. Either all items apply or none. After a refusal, fix the item as its example shows and resend. Give each item a word `key` before the first send. If a reply is lost, resend the same batch with the same keys. Refer to items by ID, key or exact name. `preflight:true` checks a large batch without saving it.
3. `compare` shows the whole picture and may ask a question. A **required** question blocks a guarded close. Answer an **optional** one with a run, or leave it open. `show` gives brief, full or one branch. Show blind reviewers the evidence before the leader.
4. `conclude` takes a `summary`. Always close, then read the outcome and gaps before you act. With `require_resolved:true` a session with gaps stays open so you can fix them. Always set it when you send `add` and `conclude` in one script. Leave it out for an honest uncertain close. "Ready" only means the form is complete.

## Choose the kind

**verify** rules out one rival with a checked fact. For `claim_type` `fact`, reading is enough. `behavior` needs a run.
```json
{"op":"node","kind":"rival","text":"cache disabled","claim_type":"fact","prediction":"enabled=false","observation":"enabled=true","refs":["config:12"],"basis":"read"}
```
If the rival survives, promote to decision or debug and name both branches in one batch.
```json
[{"op":"promote","target_kind":"decision"},{"op":"branch","label":"keep","hypothesis":"cheaper"},{"op":"branch","label":"change","hypothesis":"faster","from":"n1"}]
```

**decision** compares two to four `alternatives`. Set `criteria` first, with one the rival could win. `requirements` are what every option must do.
```json
{"problem":"pick an editor cache","kind":"decision","criteria":["cost"],"requirements":["reuse previews"],"alternatives":[{"label":"cache","hypothesis":"keeps frames"},{"label":"replay","hypothesis":"recomputes"}]}
```
Give each branch evidence. Assess it on every requirement: met, failed or unknown. A failed one excludes it. Score it on every criterion: strong, mixed or weak. A run on a branch names its `subject`: `original` for the current program, `proposal` for that branch's change.
```json
[{"op":"node","key":"cache-design","branch":"A","kind":"evidence","text":"keeps rendered frames","refs":["design.md:20"],"basis":"read"},{"op":"node","key":"replay-run","branch":"B","kind":"evidence","text":"recomputes 2,501 ticks per preview","refs":["bench:9"],"basis":"ran","subject":"original"},{"op":"assess","key":"cache-reuse","requirement":"r1","branch":"A","fit":"met","reason":"frames reused","refs":["design.md:20"],"basis":"read"},{"op":"assess","key":"replay-reuse","requirement":"r1","branch":"B","fit":"failed","reason":"starts from tick 0","refs":["bench:9"],"basis":"ran","subject":"original"},{"op":"score","key":"cache-cost","criterion":"c1","branch":"A","rating":"weak","reason":"frame memory"},{"op":"score","key":"replay-cost","criterion":"c1","branch":"B","rating":"strong","reason":"no state"}]
```
If a requirement arrives late, add it with op `requirement` and assess every branch on it. If two branches tie at the top of a criterion, compare them. A branch that failed a requirement never ties. `even:true` records a draw. Check ties again after a new score.
```json
{"op":"versus","criterion":"c1","branch":"A","over":"B","reason":"2 ms vs 3 ms"}
```
Challenge the pick against every tied runner-up and note narrow margins. If the runner-up wins no criterion, say why in a grounded note on your pick. `conclude` refuses the pick without it.
```json
{"op":"node","kind":"note","branch":"A","over":"B","text":"B is slower and costs the same","refs":["bench:9"],"basis":"read"}
```
Close with a reason per criterion, a trap per rejected branch and a `flip`: what would make a rejected branch win.
```json
{"summary":"cache meets the requirement","verdict":"pick","chosen":"A","reasons":[{"criterion":"c1","reason":"memory accepted to meet r1"}],"traps":[{"branch":"B","trap":"cheaper but fails r1"}],"flip":"B wins if previews stop repeating","require_resolved":true}
```
The other verdicts are `merge` with `parts` and `reframe` with `framing`.

**debug** finds causes. Alternatives become A1 and B1. Keep one session per bug, because a new one forgets what is ruled out.
1. Write a statement that is true or false. Before you run it or open its log, link it: `supports` to the causes that predict it, `contradicts` to those that predict the opposite. A good check flips one condition of the failing case and runs it again.
2. Do the check the reply names. Send its result in a call of its own: `verified` or `falsified` only if it ran and reached the code, otherwise `inconclusive`.
3. Every cause that predicted otherwise is out, on its own. If all are out, add a missing cause, or two together as one, with a new check.
4. After a code change write a new statement. For a flaky failure state how often it happens over many runs.
```json
[{"op":"node","kind":"assumption","key":"solo","text":"passes alone","check":"run serially","supports":["A1"],"contradicts":["B1"]}]
```
```json
[{"op":"check","node":"solo","result":"verified","ref":"test","basis":"ran"}]
```
Only a run can support a cause: yours, or a recorded one opened after the cause and its link were written. Code, docs and known facts can only rule out. Close with a summary and the supported IDs in `causes`, without reasons or traps. If no cause is left, name what is unknown.

**findings** takes one complete row per issue.
```json
{"op":"node","kind":"row","text":"duplicate","basis":"read","refs":["a:2"],"row":{"cause":"copy","red":"test both","measures":"parity","interfaces":"render","lane":"ui","order":"first"}}
```
For a change an agent reported, add `agent_change:true` and a `ruling` to `row`: keep, change or revert. Keep and reject need a cause. Reject claims you disproved. Fix the true part of a half-true one in full.

**review** walks every lens and cites what it looked at. A decision walks each lens on every branch. Say how far a clean result reaches. Record findings as complete rows.
```json
{"op":"walk","lens":"l1","note":"checked expiry","refs":["store.rs:77"]}
```

## Evidence and closure

- **Facts only.** Never record private reasoning. `refs` name what you read or ran. `basis` is `ran`, `read` or `derived`, which names its nodes in `depends_on`. A walk needs only `refs`. Measure the numbers that decide, or mark them as assumptions. Check impact before editing.
- **Assumptions** are proven only through `check`, and the last result counts. Mark one `critical` if the close must wait for it. A false one reopens what rests on it: leave it false, then correct or reject what used it. A `revise` that changes the text removes the old proof.
- **Questions.** `answer_to` names the question, and the evidence must be about the same branch. A flip is a what-if, not evidence.
- **Outcomes.** Rely on **resolved**. Name the gaps of **provisional**. With no answer send `inconclusive:true` with `check_items` or `owner_questions` and no winner. At the node limit, close and keep the open checks.
- **Handles** travel only in your handoff. If one is lost, ask the owner or start again. A session expires after 30 minutes without use. Never search other sessions or the owner's history by any route. Check exported facts again before relying on them. `drop` deletes at once, including the saved copy.
