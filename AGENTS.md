# Kuulino

Read `README.md` for the crates and `docs/reprise.md` for goals and decisions.

## Build and check

`.agents/setup` precompiles exactly these commands, so in a fresh orb they rebuild only what changed:

```sh
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked
cd crates/kuulino-app && trunk build   # browser version, same cache as the `app` service
```

- Do not run `cargo clean`, change `CARGO_TARGET_DIR` or `RUSTFLAGS`, or add `--release` for a routine check: each one starts a cold build of several minutes.
- To look at the app in an orb, use the browser version (`amp orb services ensure`). `cargo run -p kuulino-app` compiles optimized native dependencies that setup does not cache.
- When you change these commands, change `.agents/setup` too.
