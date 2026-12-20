# Using Parallel Thinking

Run one local process and connect one or more MCP clients over Streamable HTTP.
The service organizes evidence supplied by the client. Your agent chooses what to investigate,
runs the checks and decides whether the references justify its conclusion.

## Run locally

**From a release.** Download the [archive for your platform](https://github.com/Kiborgik/parallel-thinking-mcp/releases).
Choose `aarch64-apple-darwin` for Apple silicon or `x86_64-apple-darwin` for Intel Macs.
The Windows ZIP and Linux tarball target x86-64. With the GitHub CLI you can verify the
download before extracting it. Replace `ARCHIVE` with the file you downloaded.

```sh
gh attestation verify ARCHIVE --repo Kiborgik/parallel-thinking-mcp
```

Extract the archive. Run `./parallel-thinking serve` from that folder on Linux or macOS,
or `.\parallel-thinking.exe serve` in PowerShell. Add the directory to `PATH` to use the
shorter commands below from anywhere.

**From source.**
From a source checkout, use Rust 1.100 or newer and a native C toolchain for bundled SQLite.
On Windows use the MSVC C++ build tools, on macOS the Xcode command line tools, and on Linux
a C compiler and linker. A release binary needs no Rust installation.

```sh
cargo install --locked --path .
parallel-thinking serve
```

Leave the process running. The [README](../README.md) has connection commands.
For other clients, select Streamable HTTP and enter `http://127.0.0.1:9878/mcp`.
The server does not speak stdio. Choose a different free port with
`parallel-thinking serve --addr 127.0.0.1:9879` and update the client URL to match.

In a second terminal, `parallel-thinking stats` checks connectivity. Use `--addr` on
live CLI commands if you changed the port. `GET /healthz` returns the health status.
Stop the foreground service with Ctrl+C. Restarting ends live sessions.

## Give an agent a task

The [optional skill](../skills/parallel-thinking/SKILL.md) works without a global rules file.
Copy its containing `parallel-thinking` folder to `~/.agents/skills/` for Codex or
`~/.claude/skills/` for Claude Code. Reload the client if its tool list is stale.
Try asking the agent to compare two real explanations and run the test that distinguishes them.
The [disk and CPU example](evidence.md#try-it-with-your-agent) shows how to reopen a diagnosis.

| Kind | Use it for | Evidence to supply |
| --- | --- | --- |
| `verify` | One observation can settle the issue | A rival, its prediction and a conflicting observation |
| `decision` | Several answers remain plausible | Criteria, evidence and scores per branch, reasons and a reversal condition |
| `debug` | The cause is unknown | Linked predictions and observed checks for the competing hypotheses |
| `findings` | Several issues need rulings | A grounded row per issue, including its cause and disposition |
| `review` | A scope needs multiple perspectives | A cited walk per lens and complete, grounded rows for any findings |

## A three-call example

Suppose you read a configuration with caching enabled. Use real observations in place of the
example values. Each block shows the arguments for the named MCP tool.

**1. Start** with `start`. Keep the returned handle in the current conversation.

```json
{"kind":"verify","problem":"Is the cache enabled in this configuration?"}
```

**2. Add** the observation with `add`. Replace `<handle>` with the exact handle.

```json
{
  "session": "<handle>",
  "items": [{
    "op": "node",
    "kind": "rival",
    "key": "cache-disabled",
    "text": "Caching is disabled",
    "claim_type": "fact",
    "prediction": "enabled=false",
    "observation": "enabled=true",
    "refs": ["config.toml:12"],
    "basis": "read"
  }]
}
```

**3. Conclude** with `conclude`. The guard leaves the session open when evidence is missing.

```json
{"session":"<handle>","summary":"The configuration enables caching.","require_resolved":true}
```

This establishes a fact about the file. To claim the cache works at runtime, run a
behavioral check and record its result with `claim_type: "behavior"` and `basis: "ran"`
on the rival. If several alternatives survive, promote the session to a decision or diagnosis.

## Correcting a request

- `add` applies the whole list in order or rejects it. For a large batch, put
  `"preflight": true` beside `items`. Validation reserves nothing. Submit the full list again
  without the flag. Another write can change the result in between.
- Retry an unchanged item with the same word key. Use a new key for a new item.
  Link a result to a node such as `A1`. Its branch is `A`.
- Use `compare` for ratings, ties and checks. It can issue a tracked question.
  Only pairs tied for the highest rating on a criterion can use `versus`.
- Use `show` with `view` set to `brief`, `full` or `branch`. Supply `branch` for a branch view.
  A question ID belongs to a specific subject. Omit `answer_to` for unrelated observations.
- A normal conclusion can be **resolved**, **provisional** or **inconclusive**.
  These describe the submitted support. Verify the underlying evidence yourself.
  To finish without a recommendation, omit the guard and send `inconclusive: true` plus
  `check_items` or `owner_questions` and no winner. A closed session cannot be edited.

## Privacy and history

Use a trusted local machine. Processes that can reach the service can read the local
management endpoints. Do not forward its port, share live handles or include secrets in notes.
See the [security policy](../.github/SECURITY.md).

Open sessions expire after 30 minutes idle. Concluded records remain live for 30 minutes.
The server keeps no new records on disk unless started with `--history-days 7`.
An existing archive keeps its original expiry when saving is disabled.

| Platform | History database |
| --- | --- |
| Windows | `%LOCALAPPDATA%\parallel-thinking\history.sqlite` |
| Linux | `$XDG_STATE_HOME/parallel-thinking/history.sqlite`, defaulting to `~/.local/state/parallel-thinking/history.sqlite` |
| macOS | `~/Library/Application Support/parallel-thinking/history.sqlite` |

The owner can use `ls --open-only` to recover a live handle and `history list`,
`history show`, `history export`, `history stats` or `history delete` for saved work.
Archive IDs cannot resume live sessions. The `drop` tool removes a live record and its saved
copy immediately. A saved export is context only. Recheck its sources before relying on it.

### Storage and search

Starting with 0.5.2, new records use compression when the compressed data and summary together
take less space. Existing records stay readable and expire on their original schedule. Use
0.5.2 or newer to open compressed records. The server never rewrites old records on startup.

Run `parallel-thinking history stats` to see the number of compressed records, original and
stored bytes, and percentage saved. The figures cover matching, unexpired snapshots, including
their summaries. SQLite indexes, free pages and other database overhead are excluded.

Listing records and counting outcomes use a short preview and counters. A literal search
checks the first 100 characters of the problem first. If they do not match, it checks the
complete session, including evidence and revisions.

In a Windows comparison with 1,254 synthetic completions, the same records used 3,934,597
bytes as JSON and 2,283,203 bytes with compression and summaries, a 42% reduction. The SQLite
file fell from 5,058,560 to 2,879,488 bytes. Median CLI time to count matches for a phrase
in every preview fell from 26 to 21 ms. A phrase present only beyond the preview took 44 ms
instead of 29 ms. Each timing used 12 alternating measurements after warmup with distribution
builds of 0.5.1 and 0.5.2. Actual savings depend on record structure and search terms.
