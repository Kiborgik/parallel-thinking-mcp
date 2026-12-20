# Parallel Thinking

[![CI](https://github.com/Kiborgik/parallel-thinking-mcp/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Kiborgik/parallel-thinking-mcp/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Kiborgik/parallel-thinking-mcp)](https://github.com/Kiborgik/parallel-thinking-mcp/releases/latest)
[![crates.io](https://img.shields.io/crates/v/parallel-thinking)](https://crates.io/crates/parallel-thinking)
[![MCP Streamable HTTP](https://img.shields.io/badge/MCP-Streamable_HTTP-blue)](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/usage.md)
[![Rust 1.100+](https://img.shields.io/badge/Rust-1.100%2B-orange)](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/Cargo.toml)
[![MIT](https://img.shields.io/github/license/Kiborgik/parallel-thinking-mcp)](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/LICENSE)
[![DOI](https://zenodo.org/badge/DOI/10.5281/zenodo.25438063.svg)](https://doi.org/10.5281/zenodo.25438063)

**Parallel Thinking is a local MCP server and CLI that helps coding agents test competing explanations before they commit to a fix.** It works with Claude Code, Codex and other MCP clients.

## Why use it?

Your agent rules out disk contention using a trace from the wrong run. When it withdraws that trace, Parallel Thinking reopens the disk hypothesis and keeps the valid CPU check. [Try the example](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/evidence.md).

## Features

- **Verify a claim** against a rival prediction and an observation that contradicts it.
- **Compare up to four options** on shared criteria, break ties and state what would change the recommendation.
- **Debug competing causes** by linking each hypothesis to checks that can rule it out.
- **Review changes** from several perspectives and record the evidence behind each finding.
- **Check a batch before writing** with `preflight`. Invalid batches leave the session unchanged.
- **Keep a decision open** with `require_resolved` until the agent addresses missing support.

The agent runs the checks. The server tracks the links between claims, evidence and conclusions. It makes no model calls and needs no API key. History is off by default, with an optional seven-day local archive.

## Start the server

Download a [Windows, Linux or macOS binary](https://github.com/Kiborgik/parallel-thinking-mcp/releases/latest) and put it on your `PATH`, or install with Rust and Cargo.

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

[Usage](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/usage.md) · [Agent skill](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/skills/parallel-thinking/SKILL.md) · [Examples and evidence](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/docs/evidence.md) · [Contributing](https://github.com/Kiborgik/parallel-thinking-mcp/blob/main/.github/CONTRIBUTING.md)

`mcp-name: io.github.kiborgik/parallel-thinking`
