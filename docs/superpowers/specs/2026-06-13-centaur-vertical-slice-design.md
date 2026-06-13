# centaur — proof-of-shape vertical slice

**Status:** Design / approved. Ready for implementation plan.
**Date:** 2026-06-13.
**Audience:** centaur implementers.

---

## Context

centaur is "Layer B" from the tau framing decision
(`tau` repo: `docs/superpowers/specs/2026-06-13-dataflow-ir-scope-framing.md`,
merged via PR #334; Layer A tracker: tau-rs/tau#333). It is a **separate
project** that owns dataflow orchestration (read → fan out → route → write) and
delegates only the per-item LLM work to a tau-compiled agent.

Pattern: `Source → Map(LLM) → Branch → Sink`, where Source / Map / Branch / Sink
are **ordinary code in centaur**, and the LLM step is a portable,
capability-gated tau agent bundle invoked once per item.

### Hard constraints (from the framing decision)

- centaur is a separate project. It must **not** add nodes to or modify tau's IR
  (NG5: tau is not a general-purpose workflow engine).
- Orchestration (loop / routing / ordering) lives in centaur as plain code.
- The only tau touchpoint is invoking a compiled agent per item.

### How it talks to tau

**Subprocess (option 1):** shell out to `tau run --bundle <bundle>` per item.
Language-agnostic, process-isolated, simplest. This is where we start. The
in-process library path (option 2) is deferred until per-item spawn cost is shown
to hurt.

### Input-passing gap

`tau run` takes the prompt as a positional argument (or stdin); there is no
per-invocation structured `--input` flag. So we **template the item into the
agent's prompt at call time** (gap-fix #1, zero tau change). If that friction
proves real, the small tau-side fix is a `tau run --input <json>` seed — filed
against tau then, not speculatively.

### Correction to the original brief: determinism-B mechanism

The brief assumed an "LLM cassette" record/replay for reproducibility. **That
mechanism does not exist at tau's CLI level.** What exists:

- `echo-llm` — a mock LLM backend with deterministic canned responses
  (`llm_backend = "echo-llm"`). **This is the path to a bit-reproducible run.**
- MCP `cassette:` URLs — for MCP *tools*, not the LLM.
- `--record-protocol` — plugin-frame mirroring, debug only.

So determinism-B for this slice = run the classifier with the `echo-llm`
backend. Live Anthropic remains non-deterministic, as expected (NG1).

### Verified tau CLI facts (as of 2026-06-13)

- Bundles have extension `.tau` (not `.taub`).
- `tau build [project] -o <output> --agent <id>` produces the bundle.
- `tau run <agent_id> [prompt] --bundle <path> --json` emits a single JSON
  object: `{ outcome, final_message, total_turns, token_usage }`.
- `tau verify --bundle <path>` is a reproducibility check (rebuild + compare;
  exit 0 reproducible / 2 not / 3 missing).
- `tau run --bundle` verifies the cwd matches the bundle before running — see
  **Known integration risk**.

---

## Decisions (settled in brainstorm)

| Decision | Choice | Rationale |
|---|---|---|
| Host language | **Rust** | Matches engineering defaults; keeps the option-2 (in-process tau runtime) migration path open without a rewrite. |
| First pipeline | **Support-ticket triage** | The framing spec's canonical example; exercises every boundary with minimum moving parts. |
| Repo layout | **2-crate workspace** (`centaur-core` + `centaur`) | Cargo-enforced inward dependency (real hexagonal), without the ceremony of crate-per-layer. |
| Shape | **Headless engine** | No UI/TUI/web. CLI + files only. |
| Concurrency | **Sequential, single-threaded** | Simplest reproducible orchestration for the slice; concurrency deferred. |

---

## Architecture

2-crate Rust workspace, hexagonal. Dependency arrow enforced by Cargo:
`centaur-core` names no I/O dependency, so it cannot reach outward.

```
centaur/
├── Cargo.toml                 # [workspace]
├── justfile                   # build-bundle + test recipes
├── crates/
│   ├── centaur-core/          # the hexagon interior — domain + ports
│   │   ├── Cargo.toml         #   deps: serde, thiserror ONLY
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── model.rs       #   Row, Label, ClassifiedRow
│   │       ├── ports.rs       #   traits: RowSource, LlmRunner, RowSink
│   │       └── pipeline.rs    #   Pipeline::run — ordered Source→Map→Branch→Sink
│   └── centaur/               # the binary — adapters + composition root
│       ├── Cargo.toml         #   deps: centaur-core, csv, anyhow, serde_json
│       └── src/
│           ├── main.rs        #   CLI parse + wire adapters into the pipeline
│           └── adapters/
│               ├── mod.rs
│               ├── tau_cli.rs #   impl LlmRunner via `tau run --bundle --json`
│               └── csv_io.rs  #   impl RowSource / RowSink
├── tau-agent/                 # the tau leaf (a tiny tau project)
│   └── tau.toml               #   one agent `classifier`
└── testdata/
    └── tickets.csv            #   5-row test input (id,text)
```

---

## Domain model (`centaur-core`)

```rust
pub struct Row { pub id: String, pub text: String }

pub enum Label { Urgent, Normal }

pub struct ClassifiedRow { pub row: Row, pub label: Label }
```

`Label` is parsed from the agent's normalized text output (trim + lowercase;
exact match on `urgent` / `normal`; anything else is a `ParseError`).

---

## Ports (traits in `centaur-core`)

```rust
pub trait RowSource {
    fn rows(&self) -> Result<Vec<Row>, PipelineError>;          // Source
}

pub trait LlmRunner {
    fn classify(&self, row: &Row) -> Result<Label, PipelineError>; // Map leaf — only tau touchpoint
}

pub trait RowSink {
    fn write(&self, label: Label, rows: &[ClassifiedRow])
        -> Result<(), PipelineError>;                           // Sink
}
```

`Pipeline::run(&source, &runner, &sink)` is the ordered orchestration and the
whole hexagon interior:

1. `source.rows()` → ordered `Vec<Row>` (**Source**).
2. For each row in order: `runner.classify(row)` (**Map**).
3. `match label` → partition into urgent / normal buckets (**Branch**), input
   order preserved within each bucket.
4. `sink.write(Urgent, …)` then `sink.write(Normal, …)` (**Sink**).

Testable end-to-end with in-memory fakes; no subprocess required.

---

## Adapters (`centaur` binary)

- **`CsvRowSource`** — reads `input.csv` with header `id,text` into an ordered
  `Vec<Row>`.
- **`TauCliRunner`** (impl `LlmRunner`) — the tau touchpoint:
  1. Render the row into the prompt (gap-fix #1):
     ```
     Classify this support ticket as exactly 'urgent' or 'normal'.
     Reply with only the label, nothing else.

     Ticket: {text}
     ```
  2. Spawn `tau run classifier --bundle <bundle> --json "<prompt>"`.
  3. Parse stdout JSON, read `final_message`, normalize → `Label`.
  4. Non-zero exit, unparseable JSON, or unrecognized label → `PipelineError`.
- **`CsvRowSink`** — writes `urgent.csv` and `normal.csv` (header `id,text`).

---

## The tau leaf

A tiny tau project `tau-agent/` with a `tau.toml` defining one agent
`classifier`. **Two backends select the same agent shape:**

- `llm_backend = "echo-llm"`, `model = "mock-1"` → deterministic canned label →
  **determinism-B / CI**.
- `llm_backend = "anthropic"`, `model = "claude-haiku-4-5"` → live demo
  (non-deterministic, expected).

Build: `tau build tau-agent/ -o classifier.tau`.

How the two backends coexist (pick during implementation, cheapest first):
either two agent stanzas in one `tau.toml` (e.g. `classifier` / `classifier-echo`)
built into two bundles, or one stanza with the backend swapped at build time. The
slice needs the echo bundle for CI; the live bundle is for the demo.

---

## Determinism

- **A (orchestration):** pure, ordered, sequential loop in `centaur-core` →
  reproducible. No clock, no RNG, no concurrency in the slice.
- **B (replay):** the `echo-llm` bundle yields a bit-reproducible end-to-end run.
  The `LlmRunner` port isolates the LLM as the single source of entropy at the
  leaf; everything around it is pure.
- **C (live LLM):** not achievable and not attempted (NG1 — inference is
  delegated; not bit-reproducible even at temperature 0).

---

## Error handling

- `centaur-core`: a `thiserror` enum at the port boundary:
  ```rust
  pub enum PipelineError {
      Source(String),
      Classify(String),
      Parse(String),
      Sink(String),
  }
  ```
- `centaur` adapters: `anyhow` internally, mapped to the typed `PipelineError`
  variants at the seam.
- **Per-row failure policy = fail-fast:** any row that cannot be classified or
  whose output cannot be parsed aborts the run with a clear error. Resilient
  per-item handling (collect failures, dead-letter, retries) is deliberately
  deferred — a real orchestration concern, but not what proves the boundary.

---

## Testing (TDD)

- **core unit** — `Pipeline::run` with an in-memory fake `LlmRunner`: assert
  correct routing and input-order preservation within each bucket. Pure, fast,
  no I/O.
- **adapter unit** — `csv_io` round-trip; `TauCliRunner` parse logic against a
  captured `tau run --json` sample payload (no live subprocess).
- **integration** — end-to-end over the 5-row CSV against the **echo-llm
  bundle**; assert `urgent.csv` / `normal.csv` are byte-exact. This *is*
  determinism-B and runs in CI. Requires the `tau` binary and a pre-built
  bundle; a `justfile` recipe builds the bundle, and the test is guarded
  (skipped with a clear message) when `tau` is absent.

---

## centaur CLI

```
centaur --input <csv> --bundle <classifier.tau> --out-dir <dir>
```

Writes `<out-dir>/urgent.csv` and `<out-dir>/normal.csv`. Minimal flags with
sensible defaults.

---

## Known integration risk (validate first)

`tau run --bundle` verifies the cwd matches the bundle before running. This may
constrain *where* centaur invokes tau (working directory vs bundle path). The
first implementation step validates the exact working invocation by hand
(`tau build` the echo bundle, then `tau run … --bundle … --json` from a candidate
cwd) before wiring `TauCliRunner` — cheap to check, avoids building the adapter on
a wrong assumption.

---

## Out of scope (this slice)

- Concurrency / batching / pooling of tau invocations.
- In-process tau runtime (option 2).
- Resilient per-item error handling (dead-letter, retries).
- Layer A (the authoring DSL).
- Any tau-side change (including the `tau run --input` seed).
- UI of any kind. The future studio + the tau↔centaur UI bridge are positioned
  in the companion vision doc
  (`2026-06-13-centaur-philosophy-and-ui-bridge.md`); the slice's only
  obligation toward them is to keep the `centaur-core` + CLI/JSON contract clean.
```
