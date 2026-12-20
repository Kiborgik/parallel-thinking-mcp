# Parallel Thinking

[![CI](https://github.com/Kiborgik/parallel-thinking-mcp/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Kiborgik/parallel-thinking-mcp/actions/workflows/ci.yml)
[![MCP Streamable HTTP](https://img.shields.io/badge/MCP-Streamable_HTTP-blue)](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/usage.md)
[![Rust 1.100+](https://img.shields.io/badge/Rust-1.100%2B-orange)](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/Cargo.toml)
[![MIT](https://img.shields.io/github/license/Kiborgik/parallel-thinking-mcp)](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/LICENSE)

**What would make your coding agent change its mind?**

Parallel Thinking is a local Rust MCP server for Claude Code, Codex and other agents. It tracks competing explanations, the checks behind them and what still needs proof.

Suppose an agent rules out disk contention using a trace from the wrong run. When it withdraws that trace, Parallel Thinking reopens the disk hypothesis. A guarded conclusion keeps the investigation open until the agent repairs the gap. [Try the example](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/evidence.md).

## Start the server

Extract a [release](https://github.com/Kiborgik/parallel-thinking-mcp/releases) and put the executable on your `PATH`. To build from source, run `cargo install --locked --path .` in the repository root.

Start the server and leave it running.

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

Then ask your agent something like this.

> Why does this test fail only in CI? Use Parallel Thinking to compare timing and shared state. Run a check that could rule out each cause and tell me what would change your answer.

The server makes no model calls and needs no API key. History is off by default. You and your agent verify the underlying evidence.

[Usage](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/usage.md) · [Agent skill](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/skills/parallel-thinking/SKILL.md) · [Examples and evidence](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/evidence.md) · [Contributing](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/.github/CONTRIBUTING.md)

`mcp-name: io.github.kiborgik/parallel-thinking`
