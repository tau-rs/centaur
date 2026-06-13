# centaur — philosophy & the tau↔centaur UI bridge

**Status:** Positioning / vision. No implementation. Informs future repos & specs.
**Date:** 2026-06-13.
**Audience:** anyone deciding what centaur is, what the future studio is, and how
the two UIs relate. Companion to the vertical-slice design
(`2026-06-13-centaur-vertical-slice-design.md`).

> This doc captures product positioning settled in brainstorm. **None of it is in
> scope for the vertical slice.** The slice's only obligation toward this future
> is to keep its contract clean: `centaur-core` ports + the `centaur` CLI/JSON
> output. Everything here is downstream, in separate repos, built later.

---

## Philosophy

centaur is an **orchestrator-as-code**, not a product end-users click in.

1. **Orchestrator, not engine.** centaur owns the boring dataflow — read → fan
   out → route → write. tau owns *only* the per-item LLM work. One job each.
2. **Orchestration is plain code, not a portable artifact.** The pipeline is
   ordered Rust. The only portable, shippable artifact is the tau agent bundle.
3. **Compose beside, don't grow the core.** centaur extends tau without touching
   tau's IR (Helm-beside-Kubernetes). The same rule recurses: a UI extends
   centaur without bloating centaur.
4. **Determinism by isolation.** The LLM is the single source of entropy,
   quarantined at the leaf; everything around it is pure and reproducible.
5. **Earn complexity.** Start minimal; add a primitive only when a real consumer
   proves it is needed.

One line: **a developer's orchestration library/CLI that delegates LLM work to
tau — not a user-facing pipeline product.**

---

## The layering (three tiers)

```
STUDIO   (separate repo — visual authoring + run + inspect; the user-facing product)
   │   builds pipelines against centaur's contract; drives runs
   ▼
CENTAUR  (this repo — orchestration engine: library + CLI)
   │   invokes the leaf per item:  tau run <agent> --bundle x.tau --json "<templated prompt>"
   ▼                               ← returns { final_message, tokens, turns, outcome }
TAU      (LLM leaf — portable, capability-gated agent bundle, built via `tau build`)
```

**Decision: A now → studio later.** Build the centaur engine (Philosophy A)
first. The studio (Philosophy B — a dataflow authoring product) is a *separate
downstream repo* layered on top, designed in its own brainstorm once the engine
proves the shape. We explicitly are **not** building a LangGraph/n8n-style
topology-driven studio inside centaur.

### How tau elements appear in the studio

The studio renders the tau leaf as a node whose inspector is a **read-only window
into the bundle**. The boundary is visible in the UI:

| tau-owned (read-only in studio) | centaur-owned (editable in studio) |
|---|---|
| bundle (`.tau`) + sha + `tau verify` status | the pipeline graph (Source/Branch/Sink wiring) |
| agent id, model | per-row prompt **template** (gap-fix #1) |
| system prompt (baked in bundle) | output **mapping** (`final_message → Label`) |
| capabilities / sandbox tier (tau's gate) | routing rules |
| run backend (live anthropic / recorded echo-llm) | inputs & sinks |

**Decision: tau elements stay read-only.** Editing a bundle (system prompt,
model) means opening the tau project — same as editing a dependency. The studio
references tau; it does not reach into tau's layer.

---

## The bridge: tight UX, loose contract

The two UIs (centaur studio + tau inspector) must feel like one product while
shipping, deploying, and running independently.

- **Tight UX, loose code (the goal):** seamless navigation, one design language,
  zero dead-ends — bridge is a *contract*.
- **Tight coupling (the trap):** shared DB/state, one can't run without the
  other. Boundary erodes → monolith. Rejected.

### Shared vocabulary — the only nouns that cross

- centaur-ui owns: **Pipeline**, **Pipeline-Run**, **Row**
- tau-ui owns: **Agent**, **Turn**, **Tokens**
- **Bridge nouns = Bundle + Run.** Keep this set tiny.

### The crossing points (the only places a user moves between tools)

1. **Drill-in (centaur → tau):** a Row → its exact tau **Run**
   (*"why did row 3 get 'urgent'?"*) → tau-ui on that invocation.
2. **Promote (tau → centaur):** a tested **Bundle** → a Map node
   (*"now orchestrate this agent"*) → centaur-ui with the bundle ready to wire.
3. **Edit (optional, centaur → tau):** a leaf node → the bundle's tau project.

### The mechanism

- **Stable IDs:** `bundle_sha · agent_id · run_id`. A Row's LLM call =
  `(bundle_sha, agent_id, run_id)`.
- **Deep links:** `tau-ui://run/<id>`, `centaur-ui://pipeline/<id>/row/<n>`.
- **The Run record is the shared payload:** centaur persists each tau
  invocation's record (`--json` + trace); tau-ui reopens it by id.
  **Unification:** the artifact that gives determinism-B (the recorded run) is the
  same artifact the bridge ships.

### What is shared vs never shared

- **Share:** a thin **bridge-contract package** (nouns, IDs, deep-link scheme,
  Run-record schema) + a **design system**.
- **Never share:** databases, runtime state, deploy pipelines.
- **Litmus test:** *centaur-ui must open and work with tau-ui not running* (it
  just shows an outbound "open in tau" link). The moment that breaks, the bridge
  became coupling.

### DX law

**No dead-ends:** every tau element rendered in centaur is a live link into
tau-ui; every bundle in tau-ui has a "use in a pipeline."

### Embedding model

**Decision: two apps + deep links (option A).** Loosest coupling, independent
deploys. Build the design system + deep-link contract well enough that it *feels*
embedded. A specific drill-in can graduate to an inline embedded panel later
without re-architecting; a merged shell cannot be un-merged. (Rejected: B =
embed tau-ui as a panel → version coupling; C = one shell hosting both → tightest
UX but softest boundary, the trap.)

---

## What this means for the slice (the only actionable carryover)

Keep the contract clean so any future studio/bridge builds on it unchanged:

- `centaur-core` domain types (`Row`, `Label`, `ClassifiedRow`) + port traits
  (`RowSource`, `LlmRunner`, `RowSink`) + `Pipeline::run` — the **library
  contract**.
- the `centaur` CLI flags + output — the **binary contract** (add a `--json`
  run summary when a consumer needs it).
- Persisting a per-row **Run record** is the future seam for both determinism-B
  and the bridge — note it, don't build it in the slice.
- A progress/`Observer` event port is the future seam a UI needs — note it,
  don't build it in the slice.
