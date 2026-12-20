# Parallel Thinking

Read [the usage guide](docs/usage.md) for behavior and [the contributor guide](.github/CONTRIBUTING.md)
for build and release checks. The [client skill](skills/parallel-thinking/SKILL.md) describes using the tool.

- Keep MCP handling in `src/mcp.rs`, validation and evidence in `src/engine/`, and wording and policy in `src/rules.rs` and its submodules.
- Reuse the same validation for preflight and writes. A blocked guarded close leaves the session editable and earns no question credit.
- Preserve the separation between live handles and optional completed records. Use temporary directories and synthetic data for storage tests. Never inspect another user's live sessions or saved history.
- Test changes in the existing suites. Assert state, codes, IDs and counts. Keep display copy out of assertions. Verify both the CLI and the MCP schema for interface changes.
- Never publish a repository, version tag, crate or registry entry without explicit maintainer approval.
