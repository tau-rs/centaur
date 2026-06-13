# Tau integration findings (Task 0 SPIKE)

Empirically verified by running the prebuilt tau binaries against a hand-authored
`tau-agent/` echo project. All command output below is real, captured stdout/stderr.

tau source reference: `/Users/titouanlebocq/code/tau-worktrees/centaur-build`
(origin/main, commit 1805fde).

## 1. Binaries used (absolute paths)

- tau CLI:  `/Users/titouanlebocq/code/tau-worktrees/centaur-build/target/release/tau`
- echo-llm: `/Users/titouanlebocq/code/tau-worktrees/centaur-build/target/release/echo-llm`

## 2. Working file set for `tau-agent/`

Derived from the tau integration-test fixture helper
`crates/tau-cli/tests/common/mod.rs::setup_echo_project` (+
`tests/common/echo_plugins.rs::ensure_echo_plugins_built`), adapted to a single
agent named `classifier`.

### Schema versions (read from source, not guessed)

- `.tau/config.toml` -> `schema_version = 2` (helper writes 2; runtime accepts and
  auto-migrates older versions up to the current max).
- `tau-lock.toml` / `tau.lock` -> `schema_version = 4` (helper writes 4). The
  current parser's `MAX_SUPPORTED_LOCKFILE_SCHEMA_VERSION` is 7; a v4 lockfile is
  accepted and **auto-upgraded to v5 in memory at load time** (a WARN on stderr:
  `lockfile auto-upgraded from v4 to v5`). The on-disk file is NOT rewritten by
  `tau run`/`tau build`, so the committed file stays at v4. v4 is the correct
  value to author — it matches the test fixture and migrates forward cleanly.

### IMPORTANT: two lockfile filenames are required

There is a filename discrepancy between the two code paths:

- The **runtime** (`tau run`) reads `<project>/tau-lock.toml`
  (`crates/tau-pkg/src/scope.rs::lockfile_path` -> `path.join("tau-lock.toml")`).
- The **bundle builder** (`tau build`) reads `<project>/tau.lock`
  (`crates/tau-pkg/src/bundle/build.rs` -> `project_root.join("tau.lock")`, and
  `crates/tau-cli/src/cmd/build.rs` likewise).

So the project must contain BOTH `tau-lock.toml` (for `tau run`) and `tau.lock`
(for `tau build`), with identical content. Without `tau.lock`, `tau build` fails
with `error: missing lockfile; run \`tau install\` first` (exit 3). We did NOT
need to run `tau install` or `tau resolve` — authoring the files directly is
sufficient.

### `.tau/config.toml`

```toml
schema_version = 2
kind = "project"
created_at = "2026-05-01T00:00:00Z"
created_by_tau_version = "0.0.0"

[sandbox]
required_tier = "none"
```

### `.tau/packages/echo-llm/0.1.0/tau.toml` (per-package manifest)

```toml
name = "echo-llm"
version = "0.1.0"
description = "echo plugin fixture"
authors = ["tester <test@example.com>"]
source = "https://example.com/echo-llm.git"
kind = "llm-backend"
dependencies = []
capabilities = []
```

### `tau-lock.toml` (read by `tau run`) AND `tau.lock` (read by `tau build`) — identical content

`binary_path` is the ABSOLUTE path to the prebuilt echo-llm binary.

```toml
schema_version = 4
generated_by_tau_version = "0.0.0"
generated_at = "2026-04-28T00:00:00Z"

[[package]]
name = "echo-llm"
active_version = "0.1.0"
source = "https://example.com/echo-llm.git"

[[package.versions]]
version = "0.1.0"
resolved_commit = "0000000000000000000000000000000000000000"
sha256 = ""
installed_at = "2026-04-28T00:00:00Z"

[package.plugin]
binary_path = "/Users/titouanlebocq/code/tau-worktrees/centaur-build/target/release/echo-llm"
built_at = "2026-04-28T00:00:00Z"

[package.plugin.manifest]
provides = "llm_backend"
kind = "rust-cargo"
bin = "echo-llm"
```

### `tau.toml` (project config)

`package = "echo-llm@^0.1"` is required: `build_agent_definition` looks up the
agent's `package` field as its primary tau-pkg package. echo-llm doubles as the
backing package.

```toml
[project]
name = "demo"

[agents.classifier]
display_name = "Echo Agent"
package      = "echo-llm@^0.1"
llm_backend  = "echo-llm"

[agents.classifier.config]
canned_text = "urgent"
```

## 3. Required env var + working command sequence

### Required env var: `TAU_TESTING_ALLOW_MOCK_SANDBOX=1`

The fixture helper sets this so spawned plugins use the mock sandbox instead of
the adapter registry. The `.tau/config.toml` `[sandbox] required_tier = "none"`
alone is not relied upon by the fixture; the env var is the robust knob and was
set in every successful run below. (On a machine with no docker this may be
unnecessary, but set it to be safe — the orchestrator should export it.)

### Build + run (cwd = tau-agent project root)

```bash
export TAU=/Users/titouanlebocq/code/tau-worktrees/centaur-build/target/release/tau
export TAU_TESTING_ALLOW_MOCK_SANDBOX=1
cd /Users/titouanlebocq/conductor/workspaces/centaur/amarillo/tau-agent

# (1) non-bundle run  -> exit 0
$TAU run classifier "Ticket: cannot log in" --json

# (2) build bundle    -> exit 0, writes classifier.tau
$TAU build -o classifier.tau

# (3) bundle run      -> exit 0  (MUST run from project root)
$TAU run classifier "Ticket: cannot log in" --bundle classifier.tau --json
```

### REQUIRED cwd for `tau run --bundle`

The cwd MUST be the tau-agent project root (the directory containing `tau.toml`).
The `--bundle` run re-verifies that the cwd's `tau.toml` is byte-identical to
build time. Running from `/tmp` fails:

```
$ ( cd /tmp && $TAU run classifier "x" --bundle <abs>/classifier.tau --json )
✗ bundle verification failed
  project tau.toml missing or unreadable at "/private/tmp/tau.toml": No such file or directory (os error 2)
# exit 2
```

So an external orchestrator using `--bundle` MUST set the child process's
`current_dir` to the tau-agent project root.

## 4. Verbatim successful `tau run --json` stdout

With `--json`, stdout contains TWO JSON lines. The first is a `resolve_start`
progress event; the **last** line is the run result. A parser MUST take the last
line (or the line containing `"final_message"`). Tracing/INFO logs go to stderr.

```
{"event":"resolve_start","installed":0,"required":0,"to_fetch":0}
{"final_message":"urgent","outcome":"completed","token_usage":{"input_tokens":0,"output_tokens":0},"total_turns":1}
```

Result-line schema (the parser fixture):

```json
{"final_message":"urgent","outcome":"completed","token_usage":{"input_tokens":0,"output_tokens":0},"total_turns":1}
```

Fields: `final_message` (String), `outcome` (String, "completed"),
`token_usage.input_tokens` (Int), `token_usage.output_tokens` (Int),
`total_turns` (Int). Note: object keys are emitted alphabetically, not in the
order documented in the task brief.

## 5. Cross-process counter conclusion

echo-llm's turn index is an in-process `AtomicUsize` initialized to 0 in
`from_config` (`crates/tau-plugins/echo-llm/src/main.rs`). It only matters for
`script = [...]`; with `canned_text` every `llm.complete` returns the same string.

Verified by running the bundle command twice as two separate processes — both
printed identical `"final_message":"urgent"`. Because the orchestrator spawns one
`tau run` process per CSV row, and we use `canned_text`, **every row gets the same
deterministic label ("urgent")**. If a `script` were used instead, each new
process would restart at `script[0]` (counter resets per process), so row N would
NOT advance the script — every row would still get `script[0]`.

## 6. DECISION: bundle vs non-bundle for the centaur adapter

**Use `--bundle`.** Both paths work; `--bundle` adds build-time reproducibility
(the bundle pins the tau.toml hash and re-verifies it at run time).

Exact adapter invocation:

- Program: `/Users/titouanlebocq/code/tau-worktrees/centaur-build/target/release/tau`
  (make this configurable).
- Args: `run classifier "<prompt>" --bundle classifier.tau --json`
- **cwd: the tau-agent project root** (the dir with `tau.toml`, `tau-lock.toml`,
  `tau.lock`, `.tau/`, and the built `classifier.tau`). Mandatory — the cwd
  `tau.toml` drift check fails otherwise.
- Env: export `TAU_TESTING_ALLOW_MOCK_SANDBOX=1` in the child environment.
- Parse: read child stdout, take the LAST line (or the line containing
  `"final_message"`), JSON-parse it, read `final_message`. exit code 0 = success.

One-time setup per repo (or in CI before the run): `tau build -o classifier.tau`
from the project root. The `.tau` bundle is a build artifact and is gitignored;
the adapter (or a build step) regenerates it.

Fallback (recorded but not chosen): non-bundle `tau run classifier "<prompt>"
--json` from the same cwd also works and needs no `tau build`. If bundle drift
ever becomes a maintenance burden, switch to non-bundle for the run and keep
`tau build` + `tau verify --bundle` as a separate reproducibility check.
```

## Note on the v4->v5 auto-upgrade WARN

Every `tau run`/`tau build` emits on stderr:
`lockfile auto-upgraded from v4 to v5; ... re-run \`tau install <skill>\``.
This is harmless (no skill packages present; the file is not rewritten on disk).
The orchestrator should ignore stderr for parsing purposes.
