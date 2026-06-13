# Path to the built tau binary (override with `TAU_BIN=... just <recipe>`).
# Default points at the local origin/main build worktree used during development.
tau_bin := env_var_or_default("TAU_BIN", "/Users/titouanlebocq/code/tau-worktrees/centaur-build/target/release/tau")

# Build the deterministic echo bundle from tau-agent/.
# echo-llm needs the mock-sandbox escape hatch at build time.
build-bundle:
    cd tau-agent && TAU_TESTING_ALLOW_MOCK_SANDBOX=1 {{tau_bin}} build -o classifier.tau

# Run the full test suite (unit + integration). The integration test self-skips
# if TAU_BIN / the bundle are missing — run `just build-bundle` first for the
# determinism test to actually execute.
test:
    TAU_BIN={{tau_bin}} cargo test

# Run the slice over the sample CSV (requires a built bundle).
run:
    cargo run -p centaur -- \
        --input testdata/tickets.csv \
        --bundle tau-agent/classifier.tau \
        --project-dir tau-agent \
        --out-dir out \
        --tau-bin {{tau_bin}}
