# What happens when the evidence changes?

An API is slow. A CPU trace shows a busy core. A disk trace shows an empty queue.
Your agent picks CPU saturation. Then you notice the disk trace came from a different run.
The CPU reading is still useful. Disk contention is back on the table.

## Try it with your agent

After [connecting the server](../README.md#connect-your-client), give your agent this exercise.

> Use Parallel Thinking in debug mode. Compare a busy CPU with a busy disk. Treat these as
> sample observations. The CPU was busy and the disk queue was empty. Make the check that
> rules out a busy disk depend on the queue reading. Before closing, withdraw that reading.
> Try to conclude with `require_resolved` enabled. Tell me what is missing, then restore
> the queue reading with a fresh reference and try again.

The [regression test](../tests/engine/outcomes.rs#L73) uses synthetic measurements. It tries
the intermediate conclusions on copies so the original investigation stays open.

| Stage | What the agent can conclude |
| --- | --- |
| Both readings are available | The recorded checks support CPU saturation and rule out a busy disk. |
| The agent withdraws the disk reading | The disk explanation reopens. A guarded close names the missing alternative and leaves the session editable. An ordinary close is provisional. |
| The agent supplies a new disk reading | The original deduction has support again. The agent can finish without repeating the CPU check. |

Run the example from a source checkout.

```sh
cargo test --release --locked --test engine outcomes::a_derived_falsification_needs_current_premises -- --exact
```

The agent must link the observations and report the revision. The server follows those links.
It cannot tell which machine produced a trace or whether an agent actually ran a command.

## Two more ways to use it

**Pick a design.** Compare three options on quality, reliability and speed. When two runners-up
tie, the order in which the agent listed them should never decide which one gets challenged.
The [comparison test](../tests/engine/outcomes.rs#L19) switches their order and checks that the
decision stays open until the same missing justification is added.

**Check a long batch.** Ask the agent to send `add` with `preflight: true` before committing a
large set of linked observations. A [successful preflight](../tests/http.rs#L319) leaves the
session unchanged. A [guarded close](../tests/http.rs#L361) lets the agent supply missing
evidence and finish the same session with one saved record when history is enabled.

## What we measured

The maintainer reports that using Parallel Thinking improved how agents approached real work.
That observation motivated a closer look at how the tool is used and where it gets in the way.

<details>
<summary>How 23,465 tool calls informed the design of batch preflight</summary>

A single invalid reference deep in a batch can block every observation in it. Preflight lets
the agent check the batch before writing. The same validation rules apply to the final write.

A 30-day review of one maintainer's Claude Code operational logs, across versions preceding
0.5.0, found 23,465 completed tool calls. A terminal success or failure counted once.
Repeated error log lines were excluded. One call announcement lacked a terminal result.

| Tool | Completed calls | Failed calls |
| --- | ---: | ---: |
| start | 6,542 | 8 |
| add | 9,378 | 709 |
| compare | 107 | 0 |
| show | 384 | 18 |
| conclude | 7,015 | 536 |
| drop | 39 | 0 |
| **Total** | **23,465** | **1,271** |

In the week after 0.4.0, 279 of 1,434 adds were rejected. Of 256 item-specific errors,
144 occurred after the first item and 49 at item ten or beyond. These counts motivated
batch preflight and more specific repair hints. A refusal can also be the right outcome,
for example when a comparison would give a point to a branch outside a tie.

The sample spans different tasks and client versions. Logs did not provide comparable
Codex call counts, independently scored answers or an untreated group. A session may
contain many calls. These data cannot establish a change in task accuracy.

</details>

<details>
<summary>How much shorter a findings reply became</summary>

In a local 24-row findings example, removing duplicated row text reduced the reply from
4,115 to 2,488 UTF-8 bytes. Each cause and reference remained present. This measures that
fixture's output size. It says nothing about total model tokens or task success.

</details>

<details>
<summary>How to test whether agents make better decisions</summary>

Test whether the tool helps agents find a correct answer with evidence they can verify.
Compare native reasoning, a short counterexample prompt, Sequential Thinking and Parallel
Thinking. Run each condition on the same tasks in independent contexts with identical tools,
model version, evidence, time and token budgets. Balance option order and randomize condition order.

Before running, publish the task selection rules, budget, repetition count and scoring rubric.
Include known-cause bugs, simple factual controls and decisions with falsifiable tradeoffs.
Use held-out tasks and score answers blind to condition. For coding tasks, verify the resulting
behavior. Count unsupported confident answers as a separate failure category.

Report paired task success, missed alternatives, false exclusions, inconclusive answers, repair
turns, elapsed time and token cost. Report uncertainty by task and model. Include unsuccessful
runs in the denominator. Share only consented, anonymized aggregates and reproducible public tasks.

[Failing to Falsify](https://arxiv.org/abs/2604.02485) motivates the prompt-only control.
[FalsifyBench](https://arxiv.org/abs/2606.04751) tests semantic rule discovery and needs a
consistent oracle across conditions. [MCP-Atlas](https://arxiv.org/abs/2602.00933) motivates
separate scoring of tool use and final answers. None of these papers evaluated this server.

</details>
