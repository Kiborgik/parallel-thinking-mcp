# Contributing

Use Rust 1.100 or newer with rustfmt, Clippy and a C compiler for bundled SQLite.
Build from the repository root with the committed lockfile.

```sh
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
cargo build --release --locked
```

For a bug, describe the expected behavior and include a minimal, sanitized example.
Add a focused regression in the existing suite. Check it with a command such as
`cargo test --release --locked --test engine`. Use temporary data for storage tests.
Keep handles, private source material and real history files out of issues and pull requests.

Keep changes focused. Explain public interface changes and update the usage guide and skill
when their examples are affected. The supported interfaces are the CLI and MCP protocol.
Rust modules are internal implementation details.

Use a [private report](SECURITY.md) for security issues. Contributions are accepted under
the project's [MIT license](../LICENSE).

## Releases

Check that the version in `Cargo.toml`, `Cargo.lock`, `CITATION.cff` and `server.json` agrees.
Wait for CI to pass on the exact commit pushed to `main`, then push the matching tag, for example
`v0.5.1`. The tag workflow verifies the CI result and builds the four distribution binaries.
It includes license notices and checksums, attests the archives and publishes the GitHub Release
automatically. Review the tag before pushing it. Only pushes to `main` save dependency caches.
After archival, add the version DOI to `CITATION.cff`. Remove the old DOI when preparing a new version.
The maintainer publishes the crate from a clean local checkout. Verify that the source, manifest,
lockfile, license and MCP descriptor match the release tag. Documentation can include the new
citation and download links. CI has no crates.io credentials.
