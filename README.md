# Parallel Thinking

[![CI](https://github.com/Kiborgik/parallel-thinking-mcp/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Kiborgik/parallel-thinking-mcp/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Kiborgik/parallel-thinking-mcp)](https://github.com/Kiborgik/parallel-thinking-mcp/releases/latest)
[![crates.io](https://img.shields.io/crates/v/parallel-thinking?color=blue)](https://crates.io/crates/parallel-thinking)
[![MCP Streamable HTTP](https://img.shields.io/badge/MCP-Streamable_HTTP-blue)](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/usage.md)
[![Rust 1.100+](https://img.shields.io/badge/Rust-1.100%2B-orange)](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/Cargo.toml)
[![MIT](https://img.shields.io/github/license/Kiborgik/parallel-thinking-mcp)](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/LICENSE)
[![DOI](https://zenodo.org/badge/github/1503921103.svg)](https://doi.org/10.5281/zenodo.25438063)

<sub>`mcp-name: io.github.Kiborgik/parallel-thinking`</sub>

**Parallel Thinking** is a local MCP server and CLI for Claude Code, Codex and other coding agents. It helps them compare options, test competing explanations and revisit decisions when evidence changes.

## Why use it?

Your agent blames the CPU for a slowdown. Then you discover its disk trace came from the wrong run. When the agent withdraws that trace, Parallel Thinking reopens the disk hypothesis and keeps the valid CPU check. [Try it](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/evidence.md).

## Features

- **Verify claims** by testing a competing prediction against an observation.
- **Compare up to four options** on shared criteria, with requirements every option must meet.
- **Debug competing causes** with a truth table. One check rules out every cause that predicted otherwise, and the reply names the next check to run.
- **Review changes** from several perspectives and cite the evidence for each finding.
- **Validate batches** with `preflight` before writing anything.
- **Guard conclusions** with `require_resolved` so missing evidence keeps the session open.
- **Keep seven days of local history** with automatic compression and searchable records.

Your agent runs the checks. The server tracks their dependencies. It makes no model calls, needs no API key and saves history only when you opt in.

## Start the server

Download a [Windows, Linux or Intel Mac binary](https://github.com/Kiborgik/parallel-thinking-mcp/releases/latest) and put it on your `PATH`, or install with Rust and Cargo. On Apple silicon, [build from source](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/usage.md#run-locally).

```sh
cargo install --locked parallel-thinking
```

Start the server and leave it running. [Build from source or verify a download](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/usage.md#run-locally).

```sh
parallel-thinking serve
```

## Connect your client

In another terminal, run the command for your client.

**Claude Code**

```sh
claude mcp add --transport http parallel-thinking http://127.0.0.1:9878/mcp
```

**Codex**

```sh
codex mcp add parallel-thinking --url http://127.0.0.1:9878/mcp
```

Try this prompt.

> Why does this test fail only in CI? Use Parallel Thinking to compare timing and shared state. Run a check that could rule out each cause and tell me what would change your answer.

Use `parallel-thinking stats` to check the connection. You and your agent verify the underlying evidence.

[Usage](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/usage.md) | [Agent skill](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/skills/parallel-thinking/SKILL.md) | [Examples](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/evidence.md) | [Contribute](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/.github/CONTRIBUTING.md)
