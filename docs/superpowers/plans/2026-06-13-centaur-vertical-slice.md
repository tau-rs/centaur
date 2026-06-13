# centaur Vertical Slice Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a headless Rust orchestrator that reads a CSV of support tickets, classifies each row by shelling out to a tau-compiled agent, routes on the label, and writes `urgent.csv` / `normal.csv` — proving the centaur↔tau boundary once, end to end, reproducibly.

**Architecture:** A 2-crate hexagonal Cargo workspace. `centaur-core` is the pure interior (domain types + port traits + the ordered `Pipeline::run`; deps: `thiserror` only). `centaur` is the binary (CSV adapters, the tau-subprocess adapter, CLI wiring). The dependency arrow is Cargo-enforced: `centaur-core` names no I/O crate, so it cannot reach outward. The LLM is the single source of entropy, isolated at the `LlmRunner` leaf.

**Tech Stack:** Rust (edition 2021), `thiserror` (core errors), `anyhow` (binary errors), `csv` + `serde` (CSV I/O), `serde_json` (parse `tau run --json`), `clap` (CLI), `just` (build recipes). The tau leaf uses the `echo-llm` backend for deterministic CI and `anthropic` / `claude-haiku-4-5` for the live demo.

**Reference specs:**
- `docs/superpowers/specs/2026-06-13-centaur-vertical-slice-design.md` (the design)
- `docs/superpowers/specs/2026-06-13-centaur-philosophy-and-ui-bridge.md` (vision — out of scope here)

**Tau repo location (for Task 0):** `/Users/titouanlebocq/conductor/workspaces/tau/amsterdam`

---

## File Structure

| File | Responsibility |
|---|---|
| `Cargo.toml` | Workspace manifest (members + shared deps). |
| `rust-toolchain.toml` | Pin the toolchain (optional but recommended). |
| `crates/centaur-core/Cargo.toml` | Core deps: `thiserror` only. |
| `crates/centaur-core/src/lib.rs` | Re-exports the public core API. |
| `crates/centaur-core/src/model.rs` | `Row`, `Label`, `ClassifiedRow` + `Label` parsing. |
| `crates/centaur-core/src/error.rs` | `PipelineError` (thiserror) + `RunReport`. |
| `crates/centaur-core/src/ports.rs` | Traits `RowSource`, `LlmRunner`, `RowSink`. |
| `crates/centaur-core/src/pipeline.rs` | `Pipeline::run` — ordered Source→Map→Branch→Sink. |
| `crates/centaur/Cargo.toml` | Binary deps: `centaur-core`, `csv`, `serde`, `serde_json`, `anyhow`, `clap`. |
| `crates/centaur/src/main.rs` | CLI parse + composition root. |
| `crates/centaur/src/adapters/mod.rs` | Adapter module exports. |
| `crates/centaur/src/adapters/csv_io.rs` | `CsvRowSource`, `CsvRowSink`. |
| `crates/centaur/src/adapters/tau_cli.rs` | `TauCliRunner` (prompt template + subprocess + JSON parse). |
| `tau-agent/tau.toml` | The tau leaf: one `classifier` agent (echo + anthropic variants). |
| `testdata/tickets.csv` | 5-row test input (`id,text`). |
| `tests/integration.rs` (in `centaur` crate) | End-to-end determinism-B test against the echo bundle. |
| `justfile` | `build-bundle`, `test`, `run` recipes. |
| `docs/superpowers/plans/notes/tau-integration-findings.md` | Spike output (Task 0) — concrete commands + sample JSON, consumed by later tasks. |
| `README.md` | How to build, run live, and reproduce. |

---

## Task 0: Spike — pin the tau integration facts

**Why:** `echo-llm` bundle setup is fixture-grade (hand-crafted lockfile with absolute `binary_path`; conflicting schema-version reports v4 vs v6) and `tau run --bundle` enforces a byte-identical-`tau.toml` cwd check. We must empirically establish the *exact* working command sequence and capture a real `--json` payload before writing the adapter. **No production code in this task** — output is a recorded findings file that later tasks quote.

**Files:**
- Create: `docs/superpowers/plans/notes/tau-integration-findings.md`
- Create (scratch, throwaway): `tau-agent/` echo project files (will be finalized in Task 9's bundle task; here we just get them working)

- [ ] **Step 1: Build the tau CLI and echo-llm plugin**

Run (from the tau repo):
```bash
cd /Users/titouanlebocq/conductor/workspaces/tau/amsterdam
cargo build -p tau-cli --release
cargo build -p echo-llm --release
ls -l target/release/tau target/release/echo-llm
```
Expected: both binaries exist at `target/release/{tau,echo-llm}`. Record their absolute paths.

- [ ] **Step 2: Find the canonical echo-project setup helper**

Read `crates/tau-cli/tests/common/mod.rs` (function `setup_echo_project`) and any `echo_plugins::ensure_echo_plugins_built` helper in the tau repo. These show the *authoritative* file set (`tau.toml`, `tau-lock.toml`/`tau.lock`, `.tau/config.toml`, `.tau/packages/echo-llm/0.1.0/tau.toml`) and the **exact lockfile `schema_version` the current code accepts**. Note the real schema version — do not assume v4.

- [ ] **Step 3: Stand up a minimal echo classifier project**

In `tau-agent/`, create the file set discovered in Step 2, adapting it to a single agent named `classifier` with `llm_backend = "echo-llm"` and `[agents.classifier.config] canned_text = "urgent"`. Set the lockfile `binary_path` to the absolute path of the `echo-llm` binary from Step 1.

- [ ] **Step 4: Determine the working build → run sequence (record everything)**

From `tau-agent/`, try, in order, capturing exact stdout/stderr and exit codes:
```bash
TAU=/Users/titouanlebocq/conductor/workspaces/tau/amsterdam/target/release/tau
# (a) non-bundle run — does echo-llm work at all?
$TAU run classifier "Ticket: cannot log in" --json
# (b) build a bundle
$TAU build -o classifier.tau
# (c) bundle run from the project root
$TAU run classifier "Ticket: cannot log in" --bundle classifier.tau --json
# (d) bundle run from a DIFFERENT cwd (to observe the cwd check)
( cd /tmp && $TAU run classifier "x" --bundle /absolute/path/classifier.tau --json )
```
Record: which commands succeed, the exact `--json` object printed by the successful run (verbatim), and the failure mode of (d).

- [ ] **Step 5: Verify the cross-process counter behavior**

Run the successful single-row command (from Step 4) **twice in a row** and confirm both print the identical `final_message`. If you used `script = [...]` instead of `canned_text`, confirm whether the second *process* returns `script[0]` again (counter resets per process) — this is the behavior the integration test relies on. Record the conclusion.

- [ ] **Step 6: Write the findings file**

Create `docs/superpowers/plans/notes/tau-integration-findings.md` containing, concretely:
1. Absolute paths of `tau` and `echo-llm` binaries.
2. The exact, working file set for `tau-agent/` (full contents of every file, including the real lockfile schema version).
3. The exact working command sequence to build + run the bundle, and the **required cwd** for `tau run --bundle`.
4. A verbatim sample of the successful `tau run --json` stdout (this becomes the test fixture for Task 8's parser).
5. The decision: **does `--bundle` work from centaur's intended invocation?** If yes, the adapter uses `--bundle`. If the cwd/lockfile friction is severe, the fallback is non-bundle `tau run classifier <prompt> --json` (still deterministic via echo-llm) plus a separate `tau verify --bundle` reproducibility check — record which path we take.

- [ ] **Step 7: Commit**

```bash
cd /Users/titouanlebocq/conductor/workspaces/centaur/amarillo
git add docs/superpowers/plans/notes/tau-integration-findings.md
git commit -m "docs: record tau integration spike findings"
```

> **Downstream note:** Tasks 8 and 10 quote this findings file for the exact binary paths, command, cwd, and JSON sample. Do not hardcode guessed values — use what Step 6 recorded.

---

## Task 1: Workspace skeleton

**Files:**
- Create: `Cargo.toml`
- Create: `crates/centaur-core/Cargo.toml`
- Create: `crates/centaur-core/src/lib.rs`
- Create: `crates/centaur/Cargo.toml`
- Create: `crates/centaur/src/main.rs`

- [ ] **Step 1: Create the workspace manifest**

`Cargo.toml`:
```toml
[workspace]
resolver = "2"
members = ["crates/centaur-core", "crates/centaur"]

[workspace.package]
edition = "2021"
license = "MIT OR Apache-2.0"

[workspace.dependencies]
thiserror = "2"
anyhow = "1"
csv = "1"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
clap = { version = "4", features = ["derive"] }
```

- [ ] **Step 2: Create the core crate manifest**

`crates/centaur-core/Cargo.toml`:
```toml
[package]
name = "centaur-core"
version = "0.1.0"
edition.workspace = true
license.workspace = true

[lints.rust]
unsafe_code = "forbid"

[dependencies]
thiserror.workspace = true
```

- [ ] **Step 3: Create the core lib stub**

`crates/centaur-core/src/lib.rs`:
```rust
//! centaur-core — the pure hexagon interior: domain types, ports, pipeline.
```

- [ ] **Step 4: Create the binary crate manifest**

`crates/centaur/Cargo.toml`:
```toml
[package]
name = "centaur"
version = "0.1.0"
edition.workspace = true
license.workspace = true

[lints.rust]
unsafe_code = "forbid"

[dependencies]
centaur-core = { path = "../centaur-core" }
anyhow.workspace = true
csv.workspace = true
serde = { workspace = true }
serde_json.workspace = true
clap.workspace = true
```

- [ ] **Step 5: Create the binary stub**

`crates/centaur/src/main.rs`:
```rust
fn main() {
    println!("centaur");
}
```

- [ ] **Step 6: Verify it builds**

Run: `cargo build`
Expected: compiles cleanly, both crates built.

- [ ] **Step 7: Commit**

```bash
git add Cargo.toml crates/
git commit -m "chore: scaffold centaur workspace (centaur-core + centaur)"
```

---

## Task 2: Domain model (`Row`, `Label`, `ClassifiedRow`)

**Files:**
- Create: `crates/centaur-core/src/model.rs`
- Modify: `crates/centaur-core/src/lib.rs`

- [ ] **Step 1: Write the failing test**

Append to `crates/centaur-core/src/model.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_canonical_labels() {
        assert_eq!(Label::parse("urgent").unwrap(), Label::Urgent);
        assert_eq!(Label::parse("normal").unwrap(), Label::Normal);
    }

    #[test]
    fn parse_is_case_and_whitespace_insensitive() {
        assert_eq!(Label::parse("  URGENT\n").unwrap(), Label::Urgent);
        assert_eq!(Label::parse("Normal ").unwrap(), Label::Normal);
    }

    #[test]
    fn parse_rejects_unknown_label() {
        let err = Label::parse("maybe").unwrap_err();
        assert!(err.contains("maybe"), "error should echo the bad input: {err}");
    }

    #[test]
    fn label_as_str_roundtrips() {
        assert_eq!(Label::Urgent.as_str(), "urgent");
        assert_eq!(Label::Normal.as_str(), "normal");
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p centaur-core model`
Expected: FAIL — `Label` / `Row` / `ClassifiedRow` not defined.

- [ ] **Step 3: Write minimal implementation**

Prepend to `crates/centaur-core/src/model.rs` (above the test module):
```rust
//! Domain types for the triage pipeline.

/// One input row: a support ticket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub text: String,
}

/// The routing label produced by the LLM leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Label {
    Urgent,
    Normal,
}

impl Label {
    /// Parse a label from raw agent output. Trims, lowercases, exact-matches.
    /// Returns an error string (echoing the input) on anything unrecognized.
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "urgent" => Ok(Label::Urgent),
            "normal" => Ok(Label::Normal),
            _ => Err(format!("unrecognized label: {raw:?}")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Label::Urgent => "urgent",
            Label::Normal => "normal",
        }
    }
}

/// A row paired with its routing label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassifiedRow {
    pub row: Row,
    pub label: Label,
}
```

- [ ] **Step 4: Wire the module into lib.rs**

`crates/centaur-core/src/lib.rs`:
```rust
//! centaur-core — the pure hexagon interior: domain types, ports, pipeline.

pub mod model;

pub use model::{ClassifiedRow, Label, Row};
```

- [ ] **Step 5: Run test to verify it passes**

Run: `cargo test -p centaur-core model`
Expected: PASS (4 tests).

- [ ] **Step 6: Commit**

```bash
git add crates/centaur-core/src/model.rs crates/centaur-core/src/lib.rs
git commit -m "feat(core): add Row, Label, ClassifiedRow domain types"
```

---

## Task 3: Errors and run report

**Files:**
- Create: `crates/centaur-core/src/error.rs`
- Modify: `crates/centaur-core/src/lib.rs`

- [ ] **Step 1: Write the failing test**

Append to `crates/centaur-core/src/error.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_messages_are_descriptive() {
        let e = PipelineError::Classify("boom".into());
        assert!(e.to_string().contains("boom"));
        assert!(e.to_string().to_lowercase().contains("classif"));
    }

    #[test]
    fn run_report_counts() {
        let r = RunReport { urgent: 2, normal: 3 };
        assert_eq!(r.total(), 5);
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p centaur-core error`
Expected: FAIL — `PipelineError` / `RunReport` not defined.

- [ ] **Step 3: Write minimal implementation**

Prepend to `crates/centaur-core/src/error.rs`:
```rust
//! Typed errors at the port boundary, plus the run summary.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PipelineError {
    #[error("source error: {0}")]
    Source(String),
    #[error("classification error: {0}")]
    Classify(String),
    #[error("parse error: {0}")]
    Parse(String),
    #[error("sink error: {0}")]
    Sink(String),
}

/// Summary of a completed pipeline run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunReport {
    pub urgent: usize,
    pub normal: usize,
}

impl RunReport {
    pub fn total(&self) -> usize {
        self.urgent + self.normal
    }
}
```

- [ ] **Step 4: Wire the module into lib.rs**

Edit `crates/centaur-core/src/lib.rs` to add (after `pub mod model;`):
```rust
pub mod error;

pub use error::{PipelineError, RunReport};
```

- [ ] **Step 5: Run test to verify it passes**

Run: `cargo test -p centaur-core error`
Expected: PASS (2 tests).

- [ ] **Step 6: Commit**

```bash
git add crates/centaur-core/src/error.rs crates/centaur-core/src/lib.rs
git commit -m "feat(core): add PipelineError and RunReport"
```

---

## Task 4: Ports (trait definitions)

**Files:**
- Create: `crates/centaur-core/src/ports.rs`
- Modify: `crates/centaur-core/src/lib.rs`

- [ ] **Step 1: Write the implementation (traits — no behavior to unit-test yet)**

`crates/centaur-core/src/ports.rs`:
```rust
//! Ports: the seams the binary's adapters implement.

use crate::{ClassifiedRow, Label, PipelineError, Row};

/// Source: yields input rows in deterministic order.
pub trait RowSource {
    fn rows(&self) -> Result<Vec<Row>, PipelineError>;
}

/// Map leaf: the ONLY tau touchpoint. Classifies one row.
pub trait LlmRunner {
    fn classify(&self, row: &Row) -> Result<Label, PipelineError>;
}

/// Sink: writes the rows routed to a given label.
pub trait RowSink {
    fn write(&self, label: Label, rows: &[ClassifiedRow]) -> Result<(), PipelineError>;
}
```

- [ ] **Step 2: Wire the module into lib.rs**

Edit `crates/centaur-core/src/lib.rs` to add:
```rust
pub mod ports;

pub use ports::{LlmRunner, RowSink, RowSource};
```

- [ ] **Step 3: Verify it compiles**

Run: `cargo build -p centaur-core`
Expected: compiles cleanly.

- [ ] **Step 4: Commit**

```bash
git add crates/centaur-core/src/ports.rs crates/centaur-core/src/lib.rs
git commit -m "feat(core): define RowSource, LlmRunner, RowSink ports"
```

---

## Task 5: Pipeline orchestration (the hexagon interior)

This is where routing + ordering + both-branch correctness is proven, using in-memory fakes — fully deterministic, no tau.

**Files:**
- Create: `crates/centaur-core/src/pipeline.rs`
- Modify: `crates/centaur-core/src/lib.rs`

- [ ] **Step 1: Write the failing test**

Append to `crates/centaur-core/src/pipeline.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ClassifiedRow, Label, PipelineError, Row};
    use std::cell::RefCell;

    struct FakeSource(Vec<Row>);
    impl RowSource for FakeSource {
        fn rows(&self) -> Result<Vec<Row>, PipelineError> {
            Ok(self.0.clone())
        }
    }

    /// Classifies by a label lookup keyed on row id.
    struct FakeRunner(std::collections::HashMap<String, Label>);
    impl LlmRunner for FakeRunner {
        fn classify(&self, row: &Row) -> Result<Label, PipelineError> {
            self.0
                .get(&row.id)
                .copied()
                .ok_or_else(|| PipelineError::Classify(format!("no label for {}", row.id)))
        }
    }

    #[derive(Default)]
    struct RecordingSink {
        writes: RefCell<Vec<(Label, Vec<String>)>>, // (label, row ids in order)
    }
    impl RowSink for RecordingSink {
        fn write(&self, label: Label, rows: &[ClassifiedRow]) -> Result<(), PipelineError> {
            let ids = rows.iter().map(|c| c.row.id.clone()).collect();
            self.writes.borrow_mut().push((label, ids));
            Ok(())
        }
    }

    fn row(id: &str) -> Row {
        Row { id: id.into(), text: format!("text-{id}") }
    }

    #[test]
    fn routes_and_preserves_input_order_in_each_bucket() {
        let source = FakeSource(vec![row("1"), row("2"), row("3"), row("4")]);
        let runner = FakeRunner(
            [
                ("1".to_string(), Label::Urgent),
                ("2".to_string(), Label::Normal),
                ("3".to_string(), Label::Urgent),
                ("4".to_string(), Label::Normal),
            ]
            .into_iter()
            .collect(),
        );
        let sink = RecordingSink::default();

        let report = Pipeline::run(&source, &runner, &sink).unwrap();

        assert_eq!(report, RunReport { urgent: 2, normal: 2 });
        let writes = sink.writes.borrow();
        assert_eq!(writes[0], (Label::Urgent, vec!["1".to_string(), "3".to_string()]));
        assert_eq!(writes[1], (Label::Normal, vec!["2".to_string(), "4".to_string()]));
    }

    #[test]
    fn fails_fast_when_a_row_cannot_be_classified() {
        let source = FakeSource(vec![row("1"), row("missing")]);
        let runner = FakeRunner([("1".to_string(), Label::Urgent)].into_iter().collect());
        let sink = RecordingSink::default();

        let err = Pipeline::run(&source, &runner, &sink).unwrap_err();
        assert!(matches!(err, PipelineError::Classify(_)));
        // Sink must not have been written when classification fails partway.
        assert!(sink.writes.borrow().is_empty());
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p centaur-core pipeline`
Expected: FAIL — `Pipeline` not defined.

- [ ] **Step 3: Write minimal implementation**

Prepend to `crates/centaur-core/src/pipeline.rs`:
```rust
//! The ordered orchestration: Source → Map → Branch → Sink.

use crate::{ClassifiedRow, Label, LlmRunner, PipelineError, RowSink, RowSource, RunReport};

pub struct Pipeline;

impl Pipeline {
    /// Run the full pipeline deterministically. Fail-fast on the first row that
    /// cannot be classified — the sink is not touched until every row succeeds.
    pub fn run(
        source: &dyn RowSource,
        runner: &dyn LlmRunner,
        sink: &dyn RowSink,
    ) -> Result<RunReport, PipelineError> {
        // Source
        let rows = source.rows()?;

        // Map + Branch (partition, preserving input order within each bucket)
        let mut urgent: Vec<ClassifiedRow> = Vec::new();
        let mut normal: Vec<ClassifiedRow> = Vec::new();
        for row in rows {
            let label = runner.classify(&row)?;
            let classified = ClassifiedRow { row, label };
            match label {
                Label::Urgent => urgent.push(classified),
                Label::Normal => normal.push(classified),
            }
        }

        // Sink (only after all rows classified successfully)
        sink.write(Label::Urgent, &urgent)?;
        sink.write(Label::Normal, &normal)?;

        Ok(RunReport { urgent: urgent.len(), normal: normal.len() })
    }
}
```

- [ ] **Step 4: Wire the module into lib.rs**

Edit `crates/centaur-core/src/lib.rs` to add:
```rust
pub mod pipeline;

pub use pipeline::Pipeline;
```

- [ ] **Step 5: Run test to verify it passes**

Run: `cargo test -p centaur-core pipeline`
Expected: PASS (2 tests).

- [ ] **Step 6: Commit**

```bash
git add crates/centaur-core/src/pipeline.rs crates/centaur-core/src/lib.rs
git commit -m "feat(core): add Pipeline::run with fail-fast routing"
```

---

## Task 6: CSV source adapter

**Files:**
- Create: `crates/centaur/src/adapters/mod.rs`
- Create: `crates/centaur/src/adapters/csv_io.rs`

- [ ] **Step 1: Write the failing test**

Create `crates/centaur/src/adapters/csv_io.rs` with this test module at the bottom:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use centaur_core::RowSource;
    use std::io::Write;

    fn temp_csv(contents: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("centaur-csvtest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("in.csv");
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(contents.as_bytes()).unwrap();
        path
    }

    #[test]
    fn reads_rows_in_file_order() {
        let path = temp_csv("id,text\n1,hello\n2,world\n");
        let source = CsvRowSource::new(&path);
        let rows = source.rows().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "1");
        assert_eq!(rows[0].text, "hello");
        assert_eq!(rows[1].id, "2");
        assert_eq!(rows[1].text, "world");
    }

    #[test]
    fn missing_file_is_a_source_error() {
        let source = CsvRowSource::new("/no/such/file.csv");
        assert!(source.rows().is_err());
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

First create `crates/centaur/src/adapters/mod.rs`:
```rust
pub mod csv_io;
```
Then make `main.rs` aware of the module by adding `mod adapters;` at the top of `crates/centaur/src/main.rs` (above `fn main`).

Run: `cargo test -p centaur csv_io`
Expected: FAIL — `CsvRowSource` not defined.

- [ ] **Step 3: Write minimal implementation**

Prepend to `crates/centaur/src/adapters/csv_io.rs`:
```rust
//! CSV adapters implementing the RowSource / RowSink ports.

use centaur_core::{ClassifiedRow, Label, PipelineError, Row, RowSink, RowSource};
use std::path::{Path, PathBuf};

/// Reads rows from a CSV with header `id,text`.
pub struct CsvRowSource {
    path: PathBuf,
}

impl CsvRowSource {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self { path: path.as_ref().to_path_buf() }
    }
}

#[derive(serde::Deserialize)]
struct CsvRowRecord {
    id: String,
    text: String,
}

impl RowSource for CsvRowSource {
    fn rows(&self) -> Result<Vec<Row>, PipelineError> {
        let mut reader = csv::Reader::from_path(&self.path)
            .map_err(|e| PipelineError::Source(format!("open {}: {e}", self.path.display())))?;
        let mut out = Vec::new();
        for rec in reader.deserialize::<CsvRowRecord>() {
            let rec = rec.map_err(|e| PipelineError::Source(format!("parse row: {e}")))?;
            out.push(Row { id: rec.id, text: rec.text });
        }
        Ok(out)
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p centaur csv_io`
Expected: PASS (2 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/centaur/src/adapters/ crates/centaur/src/main.rs
git commit -m "feat(adapter): add CsvRowSource"
```

---

## Task 7: CSV sink adapter

**Files:**
- Modify: `crates/centaur/src/adapters/csv_io.rs`

- [ ] **Step 1: Write the failing test**

Add these tests inside the existing `mod tests` in `crates/centaur/src/adapters/csv_io.rs`:
```rust
    #[test]
    fn writes_labeled_rows_to_named_file() {
        let dir = std::env::temp_dir().join(format!("centaur-sinktest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sink = CsvRowSink::new(&dir);

        let rows = vec![
            ClassifiedRow { row: Row { id: "1".into(), text: "a".into() }, label: Label::Urgent },
            ClassifiedRow { row: Row { id: "3".into(), text: "c".into() }, label: Label::Urgent },
        ];
        sink.write(Label::Urgent, &rows).unwrap();

        let written = std::fs::read_to_string(dir.join("urgent.csv")).unwrap();
        assert_eq!(written, "id,text\n1,a\n3,c\n");
    }

    #[test]
    fn writes_normal_file_name() {
        let dir = std::env::temp_dir().join(format!("centaur-sinktest2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sink = CsvRowSink::new(&dir);
        sink.write(Label::Normal, &[]).unwrap();
        // empty bucket still writes a header-only file
        let written = std::fs::read_to_string(dir.join("normal.csv")).unwrap();
        assert_eq!(written, "id,text\n");
    }
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p centaur csv_io`
Expected: FAIL — `CsvRowSink` not defined.

- [ ] **Step 3: Write minimal implementation**

Append to `crates/centaur/src/adapters/csv_io.rs` (after `CsvRowSource`'s impl, before the test module):
```rust
/// Writes labeled rows to `<out_dir>/<label>.csv` with header `id,text`.
pub struct CsvRowSink {
    out_dir: PathBuf,
}

impl CsvRowSink {
    pub fn new(out_dir: impl AsRef<Path>) -> Self {
        Self { out_dir: out_dir.as_ref().to_path_buf() }
    }
}

impl RowSink for CsvRowSink {
    fn write(&self, label: Label, rows: &[ClassifiedRow]) -> Result<(), PipelineError> {
        std::fs::create_dir_all(&self.out_dir)
            .map_err(|e| PipelineError::Sink(format!("create {}: {e}", self.out_dir.display())))?;
        let path = self.out_dir.join(format!("{}.csv", label.as_str()));
        let mut writer = csv::Writer::from_path(&path)
            .map_err(|e| PipelineError::Sink(format!("open {}: {e}", path.display())))?;
        writer
            .write_record(["id", "text"])
            .map_err(|e| PipelineError::Sink(format!("header: {e}")))?;
        for c in rows {
            writer
                .write_record([&c.row.id, &c.row.text])
                .map_err(|e| PipelineError::Sink(format!("row {}: {e}", c.row.id)))?;
        }
        writer.flush().map_err(|e| PipelineError::Sink(format!("flush: {e}")))?;
        Ok(())
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p centaur csv_io`
Expected: PASS (4 tests total in the module).

- [ ] **Step 5: Commit**

```bash
git add crates/centaur/src/adapters/csv_io.rs
git commit -m "feat(adapter): add CsvRowSink"
```

---

## Task 8: Tau CLI runner adapter

The tau touchpoint: render prompt → spawn `tau run` → parse `--json` → `Label`. The pure parts (prompt template + JSON parsing) are unit-tested here; the live subprocess is covered by Task 10.

> **Consume Task 0 findings** (`docs/superpowers/plans/notes/tau-integration-findings.md`): use the recorded JSON sample verbatim in Step 1's parser test, and the recorded command shape (bundle vs non-bundle, required cwd) in Step 5's `classify` implementation.

**Files:**
- Create: `crates/centaur/src/adapters/tau_cli.rs`
- Modify: `crates/centaur/src/adapters/mod.rs`

- [ ] **Step 1: Write the failing test (template + parser, pure)**

Create `crates/centaur/src/adapters/tau_cli.rs` with this test module at the bottom. **Replace the `SAMPLE_JSON` body with the verbatim payload recorded in Task 0** (the structure below matches the tau `--json` schema; adjust field values to the recorded sample):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use centaur_core::{Label, Row};

    // From Task 0 findings: a real `tau run --json` success payload.
    const SAMPLE_JSON: &str = r#"{"outcome":"completed","final_message":"urgent","total_turns":1,"token_usage":{"input_tokens":12,"output_tokens":1}}"#;

    #[test]
    fn renders_row_into_prompt_template() {
        let row = Row { id: "7".into(), text: "Production is down".into() };
        let prompt = render_prompt(&row);
        assert!(prompt.contains("Production is down"));
        assert!(prompt.to_lowercase().contains("urgent"));
        assert!(prompt.to_lowercase().contains("normal"));
    }

    #[test]
    fn parses_label_from_completed_json() {
        let label = parse_label_from_json(SAMPLE_JSON).unwrap();
        assert_eq!(label, Label::Urgent);
    }

    #[test]
    fn failed_outcome_is_an_error() {
        let json = r#"{"outcome":"failed","status":"Failed","total_turns":1,"token_usage":{"input_tokens":1,"output_tokens":0}}"#;
        assert!(parse_label_from_json(json).is_err());
    }

    #[test]
    fn unparseable_stdout_is_an_error() {
        assert!(parse_label_from_json("not json").is_err());
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Add to `crates/centaur/src/adapters/mod.rs`:
```rust
pub mod tau_cli;
```
Run: `cargo test -p centaur tau_cli`
Expected: FAIL — `render_prompt` / `parse_label_from_json` not defined.

- [ ] **Step 3: Write minimal implementation (template + parser)**

Prepend to `crates/centaur/src/adapters/tau_cli.rs`:
```rust
//! The tau touchpoint: classify a row by shelling out to `tau run`.

use centaur_core::{Label, LlmRunner, PipelineError, Row};
use std::path::PathBuf;
use std::process::Command;

/// Render a row into the agent's per-invocation prompt (gap-fix #1: template
/// the item into the prompt; tau has no structured --input yet).
fn render_prompt(row: &Row) -> String {
    format!(
        "Classify this support ticket as exactly 'urgent' or 'normal'. \
         Reply with only the label, nothing else.\n\nTicket: {}",
        row.text
    )
}

#[derive(serde::Deserialize)]
struct RunOutcomeJson {
    outcome: String,
    #[serde(default)]
    final_message: Option<String>,
}

/// Parse the `tau run --json` stdout into a Label.
fn parse_label_from_json(stdout: &str) -> Result<Label, PipelineError> {
    let parsed: RunOutcomeJson = serde_json::from_str(stdout.trim())
        .map_err(|e| PipelineError::Parse(format!("tau json: {e}; stdout={stdout:?}")))?;
    if parsed.outcome != "completed" {
        return Err(PipelineError::Classify(format!(
            "tau run did not complete: outcome={}",
            parsed.outcome
        )));
    }
    let msg = parsed
        .final_message
        .ok_or_else(|| PipelineError::Parse("tau json missing final_message".into()))?;
    Label::parse(&msg).map_err(PipelineError::Parse)
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p centaur tau_cli`
Expected: PASS (4 tests).

- [ ] **Step 5: Add the runner struct and `LlmRunner` impl**

Append to `crates/centaur/src/adapters/tau_cli.rs` (after `parse_label_from_json`, before the test module). **If Task 0 determined the non-bundle path is used, drop the `--bundle` args and the `project_dir` cwd; otherwise keep as below.**
```rust
/// Classifies a row by invoking `tau run <agent> <prompt> --bundle <b> --json`.
/// `project_dir` is the tau project root: `tau run --bundle` requires the cwd's
/// `tau.toml` to be byte-identical to build time (see Task 0 findings).
pub struct TauCliRunner {
    pub tau_bin: PathBuf,
    pub agent_id: String,
    pub bundle: PathBuf,
    pub project_dir: PathBuf,
}

impl LlmRunner for TauCliRunner {
    fn classify(&self, row: &Row) -> Result<Label, PipelineError> {
        let prompt = render_prompt(row);
        let output = Command::new(&self.tau_bin)
            .current_dir(&self.project_dir)
            .arg("run")
            .arg(&self.agent_id)
            .arg(&prompt)
            .arg("--bundle")
            .arg(&self.bundle)
            .arg("--json")
            .output()
            .map_err(|e| PipelineError::Classify(format!("spawn tau: {e}")))?;
        if !output.status.success() {
            return Err(PipelineError::Classify(format!(
                "tau exited {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_label_from_json(&stdout)
    }
}
```

- [ ] **Step 6: Verify it compiles**

Run: `cargo build -p centaur`
Expected: compiles cleanly.

- [ ] **Step 7: Commit**

```bash
git add crates/centaur/src/adapters/tau_cli.rs crates/centaur/src/adapters/mod.rs
git commit -m "feat(adapter): add TauCliRunner (prompt template + tau run + json parse)"
```

---

## Task 9: CLI wiring (composition root)

**Files:**
- Modify: `crates/centaur/src/main.rs`

- [ ] **Step 1: Write the implementation**

Replace `crates/centaur/src/main.rs` entirely:
```rust
mod adapters;

use adapters::csv_io::{CsvRowSink, CsvRowSource};
use adapters::tau_cli::TauCliRunner;
use anyhow::Context;
use centaur_core::Pipeline;
use clap::Parser;
use std::path::PathBuf;

/// centaur — read tickets, classify each via a tau agent, route to CSVs.
#[derive(Parser)]
#[command(name = "centaur")]
struct Args {
    /// Input CSV (header: id,text)
    #[arg(long)]
    input: PathBuf,
    /// Path to the compiled tau bundle (classifier.tau)
    #[arg(long)]
    bundle: PathBuf,
    /// The tau project root (cwd for `tau run --bundle`)
    #[arg(long)]
    project_dir: PathBuf,
    /// Output directory for urgent.csv / normal.csv
    #[arg(long, default_value = "out")]
    out_dir: PathBuf,
    /// Path to the `tau` binary
    #[arg(long, default_value = "tau")]
    tau_bin: PathBuf,
    /// Agent id inside the bundle
    #[arg(long, default_value = "classifier")]
    agent: String,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();

    let source = CsvRowSource::new(&args.input);
    let runner = TauCliRunner {
        tau_bin: args.tau_bin,
        agent_id: args.agent,
        bundle: args.bundle,
        project_dir: args.project_dir,
    };
    let sink = CsvRowSink::new(&args.out_dir);

    let report = Pipeline::run(&source, &runner, &sink)
        .context("pipeline run failed")?;

    println!(
        "done: {} urgent, {} normal ({} total) -> {}",
        report.urgent,
        report.normal,
        report.total(),
        args.out_dir.display()
    );
    Ok(())
}
```

- [ ] **Step 2: Verify it builds**

Run: `cargo build`
Expected: the `centaur` binary compiles.

- [ ] **Step 3: Verify CLI help works**

Run: `cargo run -p centaur -- --help`
Expected: usage text listing `--input`, `--bundle`, `--project-dir`, `--out-dir`, `--tau-bin`, `--agent`.

- [ ] **Step 4: Commit**

```bash
git add crates/centaur/src/main.rs
git commit -m "feat(cli): wire adapters into the pipeline composition root"
```

---

## Task 10: Test data, bundle, end-to-end determinism-B test

**Files:**
- Create: `testdata/tickets.csv`
- Finalize: `tau-agent/` (the working echo project from Task 0)
- Create: `justfile`
- Create: `crates/centaur/tests/integration.rs`

- [ ] **Step 1: Create the 5-row test CSV**

`testdata/tickets.csv`:
```csv
id,text
1,Cannot log in and I have a demo in one hour
2,How do I change my profile avatar?
3,Production is down for all users right now
4,There is a typo on the pricing page
5,Feature request: please add a dark mode
```

- [ ] **Step 2: Add the justfile**

`justfile` (use the binary paths and command sequence recorded in Task 0):
```just
# Absolute path to the built tau binary (from Task 0 findings)
tau_bin := env_var_or_default("TAU_BIN", "/Users/titouanlebocq/conductor/workspaces/tau/amsterdam/target/release/tau")

# Build the deterministic echo bundle from tau-agent/
build-bundle:
    cd tau-agent && {{tau_bin}} build -o classifier.tau

# Run the full test suite (unit + integration)
test:
    cargo test

# Run the slice over the sample CSV (requires a built bundle)
run:
    cargo run -p centaur -- \
        --input testdata/tickets.csv \
        --bundle tau-agent/classifier.tau \
        --project-dir tau-agent \
        --out-dir out \
        --tau-bin {{tau_bin}}
```

- [ ] **Step 3: Write the failing integration test**

`crates/centaur/tests/integration.rs`. This drives the real `centaur` binary against the echo bundle and asserts determinism-B (two runs → byte-identical outputs). It self-skips with a clear message if prerequisites are missing.
```rust
//! End-to-end determinism-B test: centaur over the echo-llm bundle.
//! With echo-llm, every row gets the same canned label (the leaf ignores input
//! and the per-row turn counter resets each subprocess). This proves the
//! subprocess boundary + bit-reproducibility, not content classification —
//! routing correctness is proven in centaur-core's unit tests.

use std::path::{Path, PathBuf};
use std::process::Command;

fn tau_bin() -> Option<PathBuf> {
    let p = std::env::var("TAU_BIN").unwrap_or_else(|_| {
        "/Users/titouanlebocq/conductor/workspaces/tau/amsterdam/target/release/tau".into()
    });
    let p = PathBuf::from(p);
    p.exists().then_some(p)
}

fn workspace_root() -> PathBuf {
    // crates/centaur/tests/ -> repo root
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn run_centaur(out_dir: &Path, tau: &Path, root: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_centaur"))
        .current_dir(root)
        .arg("--input").arg("testdata/tickets.csv")
        .arg("--bundle").arg("tau-agent/classifier.tau")
        .arg("--project-dir").arg("tau-agent")
        .arg("--out-dir").arg(out_dir)
        .arg("--tau-bin").arg(tau)
        .output()
        .expect("spawn centaur")
}

#[test]
fn end_to_end_is_deterministic() {
    let Some(tau) = tau_bin() else {
        eprintln!("SKIP: tau binary not found (set TAU_BIN); see Task 0 findings");
        return;
    };
    let root = workspace_root();
    if !root.join("tau-agent/classifier.tau").exists() {
        eprintln!("SKIP: classifier.tau not built; run `just build-bundle` first");
        return;
    }

    let out_a = root.join("target/it-out-a");
    let out_b = root.join("target/it-out-b");
    let _ = std::fs::remove_dir_all(&out_a);
    let _ = std::fs::remove_dir_all(&out_b);

    let r1 = run_centaur(&out_a, &tau, &root);
    assert!(r1.status.success(), "run A failed: {}", String::from_utf8_lossy(&r1.stderr));
    let r2 = run_centaur(&out_b, &tau, &root);
    assert!(r2.status.success(), "run B failed: {}", String::from_utf8_lossy(&r2.stderr));

    // Determinism-B: both runs produce byte-identical output files.
    for name in ["urgent.csv", "normal.csv"] {
        let a = std::fs::read(out_a.join(name)).unwrap();
        let b = std::fs::read(out_b.join(name)).unwrap();
        assert_eq!(a, b, "{name} differs between runs — not reproducible");
    }

    // All 5 rows are accounted for across the two files (minus 2 headers).
    let urgent = std::fs::read_to_string(out_a.join("urgent.csv")).unwrap();
    let normal = std::fs::read_to_string(out_a.join("normal.csv")).unwrap();
    let data_lines = urgent.lines().count() + normal.lines().count() - 2;
    assert_eq!(data_lines, 5, "expected 5 classified rows total");
}
```

- [ ] **Step 4: Build the bundle, then run the test to verify it passes**

Run:
```bash
just build-bundle
just test
```
Expected: `cargo test` passes; the integration test runs (not skipped) and asserts byte-identical outputs. If it prints `SKIP:`, fix the prerequisite (build tau / build bundle) — a skipped determinism test is not a passing one.

- [ ] **Step 5: Commit**

```bash
git add testdata/ tau-agent/ justfile crates/centaur/tests/integration.rs
git commit -m "test: end-to-end determinism-B over the echo bundle"
```

---

## Task 11: Live demo bundle + README

**Files:**
- Modify: `tau-agent/tau.toml` (add the anthropic variant agent)
- Modify: `README.md`

- [ ] **Step 1: Add a live (anthropic) agent variant**

In `tau-agent/tau.toml`, add a second agent stanza alongside `classifier` (echo), named `classifier-live`, using the anthropic backend. Use the field shape confirmed in Task 0 for the echo agent; for the live one:
```toml
[agents.classifier-live]
display_name  = "Ticket Classifier (live)"
package       = "anthropic@^0.1"
llm_backend   = "anthropic"
model         = "claude-haiku-4-5"
prompt.system = "You classify support tickets. Reply with exactly one word: 'urgent' or 'normal'."
```
> Note: the live agent needs the `anthropic` plugin installed/locked and `ANTHROPIC_API_KEY` set; it is **not** run in CI and not part of the determinism test. If Task 0 showed the anthropic plugin isn't readily installable here, document the live path as "requires `tau install` of the anthropic backend" rather than wiring it.

- [ ] **Step 2: Write the README**

`README.md`:
```markdown
# centaur

A headless dataflow orchestrator ("Layer B" beside tau). Reads a CSV of support
tickets, classifies each row by invoking a tau-compiled agent, routes on the
label, and writes `urgent.csv` / `normal.csv`. Orchestration is plain ordered
Rust; the only tau touchpoint is one `tau run` per row.

See `docs/superpowers/specs/2026-06-13-centaur-vertical-slice-design.md`.

## Build

    cargo build

## Test (deterministic, uses the echo-llm bundle)

    just build-bundle    # builds tau-agent/classifier.tau (echo backend)
    just test            # unit + end-to-end determinism-B tests

## Run (deterministic echo bundle)

    just run             # writes out/urgent.csv, out/normal.csv

## Run live (real LLM, non-deterministic)

Requires the `anthropic` tau backend installed and `ANTHROPIC_API_KEY` set, then
build a bundle for the `classifier-live` agent and point `--agent` / `--bundle`
at it. Live output is not bit-reproducible (expected — inference is delegated).

## Determinism

- **Orchestration (A):** the pipeline is pure, ordered, sequential — reproducible.
- **Replay (B):** the echo-llm bundle yields byte-identical runs; the LLM is the
  single source of entropy, isolated at the leaf.
- **Live LLM (C):** not bit-reproducible, and not attempted.
```

- [ ] **Step 3: Verify the README commands match reality**

Run: `just build-bundle && just test`
Expected: PASS (same as Task 10 Step 4).

- [ ] **Step 4: Commit**

```bash
git add tau-agent/tau.toml README.md
git commit -m "docs: add live demo agent and README"
```

---

## Task 12: Final verification

- [ ] **Step 1: Full clean build + test**

Run:
```bash
cargo build
just build-bundle
just test
```
Expected: workspace builds; all unit tests pass; the integration determinism test runs (not skipped) and passes.

- [ ] **Step 2: Confirm hexagonal boundary holds**

Run: `cargo tree -p centaur-core`
Expected: `centaur-core` depends only on `thiserror` — no `csv`, `tokio`, `serde_json`, or `clap`. If any I/O crate appears, the boundary leaked; fix before claiming done.

- [ ] **Step 3: Run the slice end to end and eyeball output**

Run: `just run && head -100 out/urgent.csv out/normal.csv`
Expected: the two CSVs exist with header `id,text` and the 5 rows partitioned between them.

---

## Self-Review (completed by plan author)

**Spec coverage:**
- Source/Map/Branch/Sink → Tasks 5–9. ✓
- 2-crate hexagonal layout → Tasks 1–9; boundary asserted in Task 12 Step 2. ✓
- Subprocess + prompt-templating (gap-fix #1) → Task 8. ✓
- Determinism A → Task 5 (pure ordered pipeline). Determinism B → Task 10 (echo bundle, byte-identical reruns). C not attempted → README. ✓
- thiserror in core / anyhow in binary → Tasks 3 & 9. ✓
- Testing pyramid (core unit / adapter unit / integration) → Tasks 5, 6–8, 10. ✓
- Known integration risk (cwd check, echo setup) → Task 0 spike + Task 8 cwd handling. ✓
- CLI surface → Task 9. ✓
- forbid(unsafe_code) → Tasks 1 (both manifests). ✓

**Placeholder scan:** No TODO/TBD. The two intentional consume-from-Task-0 points (JSON sample in Task 8 Step 1; binary paths/command in Task 0 & justfile) are explicit, justified by genuine empirical uncertainty, and bounded.

**Type consistency:** `Row{id,text}`, `Label{Urgent,Normal}` + `parse`/`as_str`, `ClassifiedRow{row,label}`, `PipelineError{Source,Classify,Parse,Sink}`, `RunReport{urgent,normal}`+`total`, ports `RowSource::rows`/`LlmRunner::classify`/`RowSink::write`, `Pipeline::run` — names match across Tasks 2–10. ✓
```
