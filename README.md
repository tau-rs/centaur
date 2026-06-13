# centaur

A headless dataflow orchestrator ("Layer B" beside [tau](https://github.com/tau-rs/tau)).
It reads a CSV of support tickets, classifies each row by invoking a tau-compiled
agent, routes on the label, and writes `urgent.csv` / `normal.csv`.

Orchestration (read → fan out → route → write) is plain ordered Rust; the **only**
tau touchpoint is one `tau run` per row. centaur does not modify or extend tau's IR.

```
Source (CSV)  →  Map (tau agent, per row)  →  Branch (label)  →  Sink (CSV ×2)
   ^ centaur          ^ the tau leaf              ^ centaur          ^ centaur
```

See the design and positioning docs:
- `docs/superpowers/specs/2026-06-13-centaur-vertical-slice-design.md`
- `docs/superpowers/specs/2026-06-13-centaur-philosophy-and-ui-bridge.md`
- tau integration facts: `docs/superpowers/plans/notes/tau-integration-findings.md`

## Architecture

A 2-crate hexagonal workspace:

- **`centaur-core`** — the pure interior: domain types (`Row`, `Label`,
  `ClassifiedRow`), port traits (`RowSource`, `LlmRunner`, `RowSink`), and
  `Pipeline::run`. Depends only on `thiserror`; it names no I/O crate, so the
  inward dependency arrow is compiler-enforced.
- **`centaur`** — the binary: CSV adapters, the tau-subprocess adapter
  (`TauCliRunner`), and the CLI composition root.

## Prerequisites

A built `tau` binary. Point `TAU_BIN` at it (the `justfile` defaults to a local
dev build path):

```sh
export TAU_BIN=/path/to/tau
```

## Build

```sh
cargo build
```

## Test (deterministic — uses the echo-llm bundle)

```sh
just build-bundle    # builds tau-agent/classifier.tau (echo-llm backend)
just test            # unit tests + the end-to-end determinism-B test
```

The integration test self-skips with a message if `TAU_BIN` or the bundle are
missing — build the bundle first for it to actually run.

## Run (deterministic echo bundle)

```sh
just run             # writes out/urgent.csv, out/normal.csv
```

The bundled `tau-agent` uses the `echo-llm` backend with a fixed `canned_text`,
so every row is labeled identically and runs are bit-reproducible. This proves
the orchestration boundary, not content classification — real classification is
the live path below.

## Run live (real LLM — non-deterministic)

The shipped `tau-agent` is echo-only (no API key, fully reproducible). For a real
classification run you supply your own tau agent backed by a live model:

1. In a tau project, define a `classifier` agent with
   `llm_backend = "anthropic"`, `model = "claude-haiku-4-5"`, and a system prompt
   like *"Reply with exactly one word: 'urgent' or 'normal'."*
2. Install the backend and resolve the lockfile (`tau install` / `tau resolve`),
   set `ANTHROPIC_API_KEY`, and `tau build -o classifier.tau`.
3. Point centaur at it:
   ```sh
   centaur --input testdata/tickets.csv \
           --bundle /path/to/classifier.tau \
           --project-dir /path/to/tau-project \
           --out-dir out --tau-bin "$TAU_BIN"
   ```

Live output is **not** bit-reproducible — inference is delegated to the model and
is not deterministic even at temperature 0. That is expected and by design: the
LLM is the single source of entropy, isolated at the leaf.

## Determinism

- **Orchestration (A):** the pipeline is pure, ordered, sequential — reproducible.
- **Replay (B):** the echo-llm bundle yields byte-identical runs.
- **Live LLM (C):** not bit-reproducible, and not attempted.

## CLI

```
centaur --input <csv> --bundle <classifier.tau> --project-dir <tau-project> \
        [--out-dir out] [--tau-bin tau] [--agent classifier]
```
