# Tastemaker & Static Enforcement Asset Roadmap

This document specifies the deduplicated Tastemaker, Clippy, Dylint, and verification-harness asset updates planned across the repository. Every entry below is aligned to avoid duplicating rules that already exist in `idiomatic-rust@0.3.20`, `idiomatic-project@0.4.1`, `cargo-workspace@0.16.1`, and `tools/lints/`, while closing real gaps and protecting the canonical Ryo engine rewrite.

> **Prerequisite:** The updated `tm` release built on `ryo 0.3.0` is installed and pinned on `main`.

---

## Execution & Review Operating Model

- **Outer loop & harness (`Antigravity`):** owns wave sequencing, rule/spec contracts, isolated git worktree lifecycle, final verification gates, PR/CI management, and zero-escape-hatch discipline.
- **Implementer (`Codex`):** executes rule, spec, template, Dylint, and codebase-sweep work inside isolated `codex exec -s workspace-write -c 'approval_policy="never"'` worktrees with dedicated `CARGO_TARGET_DIR` directories and explicit contract + verification gates.
- **Three-way review on all work (`Claude` + `Codex` + `Antigravity`):** every PR receives read-only adversarial static review from both Claude (`claude -p --model opus --permission-mode plan`) and Codex (`codex exec -s read-only`), reconciled and verified by Antigravity before merge.
- **Repository skills (`.agents/skills/`):** every phase follows the repository skills — `architecture`, `enforce-with-tools`, `fix-at-source`, `interface-ownership`, `testing-contracts`, `asymptote`, `perf-iteration`, and `adversarial-review`.
- **Disk hygiene & continuous cleanup:** the outer loop monitors free disk space continuously and removes disposable/merged git worktrees (`git worktree remove` + `git worktree prune`), per-worker `CARGO_TARGET_DIR` build caches, and temporary scratch/profile artifacts immediately after each wave lands.

---

## Asset Update Articulation Format

Every Tastemaker, Clippy, Dylint, or harness asset change is articulated using these nine fields so ownership, scope, dependencies, and proof are unambiguous before implementation begins:

| Field | Allowed Values | Meaning |
|---|---|---|
| **ID** | `B-01` .. `B-99` | Neutral identifier (does not repeat `What`) |
| **Source** | `#1`..`#20` · `Killer-A` · `Killer-B` · `Arch` | Traceability back to the rule review inventory |
| **What** | `rule` · `spec` · `template` · `clippy` · `dylint` · `harness` (composites joined with `+`) | Asset kind (`template` denotes a scaffold) |
| **Action** | `new` · `extend` · `repair` · `config` | `new`: add asset; `extend`: widen or update an existing asset; `repair`: fix a broken check; `config`: policy or CI wiring |
| **Where** | `tm root` (`tastemaker/`) · `tm ryo workspace` (`projects/ryo/tastemaker/`) · `tm ryo kernel` (`projects/ryo/crates/kernel/tastemaker/`) · `tm ryo language` (`projects/ryo/crates/languages/interface/tastemaker/`) · `clippy.toml` · `tools/lints/` · `tools/perf/e2e-gate/` · `projects/ryo/` · `ci/` (composites allowed) | Owning package or root location (prefer `tm root` whenever generalizable) |
| **Target Asset** | Exact `<asset>@<current> -> <next>` (or `same bump as B-##`) and/or repo file path | Concrete version bump and file ownership |
| **Scope** | `universal` · `role-scoped (<role>)` · `ryo-only (<scope>)` | Which crates or module roles the check governs |
| **Pairs With** | `P0` · `P1` · `P2` · `P3` · `Post-P3` · `B-##` | Canonical-engine milestone or cross-asset dependency |
| **Invariant, Exclusions & Proof** | Concise specification + explicit legitimate exclusions + executable proof | What becomes unrepresentable, what stays valid (zero escape hatches), and the objective acceptance test (TM scenarios, Dylint/compiler UI fixtures, behavioral tests, DHAT/Callgrind ratchets, or E2E parity) |

---

## Disposition of Already-Enforced & Cut Proposals (Zero Duplication)

- **Keep existing enforcement (audit exclusions only):**
  - `#2` bare `bool`: already covered workspace-wide by `idiomatic-rust/no-bare-bool`.
  - `#3` single-enum wildcards: already denied by `clippy::wildcard_enum_match_arm = deny` plus `closed-vocabulary-mapping` (remaining tuple-wildcard gap closed in `B-05`).
  - `#5` `as` numeric casts: already denied by `clippy::as_conversions = deny` plus `no-pointer-identity`.
  - `#6` bare integers: already covered workspace-wide by `idiomatic-rust/no-bare-integers` and `no-bare-keys` (checked construction strengthened in `B-04` and `B-10`).
  - `#14` store RAII handles: `TableLease::drop`, `WorkerWriter::drop`, and `FillWriter::drop` already recycle storage on drop (strengthened with failure/recycling proofs in `B-13`).
- **Cut as brittle syntax-only TM rules (enforced via compiler lints, Dylint, or executable performance gates instead):**
  - Blanket `#8` loop-allocation syntax ban -> replaced by DHAT/Callgrind warmed per-file allocation budgets (`B-19`).
  - Blanket `#9` derive-only `Clone` ban on named Ryo types (`Shape` wraps `Arc` and is intentionally `Clone`; `PreparedProgram` is already non-`Clone`) -> replaced by owning-buffer capability rule (`B-13`).
  - Blanket `#10` std hash ban -> replaced by `clippy::iter_over_hash_type = deny` plus canonical publication ordering (`B-01`).
  - Blanket `#11` nested `.contains()` syntax ban (small-schema `Vec::contains` can be faster than hashing) -> replaced by scaling tests (`B-19`).
  - Blanket `#20` mutex ban -> replaced by banning `.lock()` inside loop bodies (`B-07`) plus `10w` contention scaling gates (`B-19`).

---

## Wave 0 — Compiler Policy, Baseline Harness & Existing Rule Repairs

| ID | Source | What | Action | Where | Target Asset | Scope | Pairs With | Invariant, Exclusions & Proof |
|---|---|---|---|---|---|---|---|---|
| **B-01** | `#10` `#15` | `clippy` + `template` | `config` | `tm root` + `clippy.toml` | `tastemaker/templates/cargo-workspace/0.16.1/template.toml` -> `0.16.2`; `clippy.toml` | `universal` | `P0` | Raise `clippy::iter_over_hash_type` from `warn` to `deny` in Cargo `[lints]` via the `cargo-workspace` template; require canonical ordering at every serialization, digest, and publication boundary while preserving explicit collect-then-sort internal lookups. Proof: `cargo clippy --workspace --all-targets -- -D warnings` + `1w == 10w` determinism. |
| **B-02** | `#7` | `rule` | `repair` | `tm root` + `tm ryo workspace` | `tastemaker/rules/operator-meaning-once/0.2.0` -> `0.2.1`; `projects/ryo/tastemaker/specs/workspace/0.3.56` -> `0.3.57` | `ryo-only (operators)` | `P0`, `B-08` | Discover operator variants from canonical `operator_catalog/schema.rs` (fixes blind discovery through `collection!(call_types)` in `operator_catalog/types.rs:96`). Proof: negative TM scenario using the current macro catalog layout plus a newly added operator variant. |
| **B-03** | `Arch` | `dylint` | `config` | `ci/` + `projects/ryo/` | `ci/src/ci/core/changed_scope/domain/changes/service.py`; `projects/ryo/asymptote.toml` | `ryo-only (CI)` | `P0` | Enable `ryo` in PR `check-architecture` CI so zero-`dyn` and nominal boundary regressions fail on every PR during engine migration. Proof: `check-architecture (ryo)` green on PR CI. |
| **B-16** | `Arch` | `harness` | `extend` | `tools/perf/e2e-gate/` | `tools/perf/e2e-gate/runner/src/main.rs`, `tools/perf/e2e-gate/runner/src/gate.rs`, `tools/perf/e2e-gate/budgets.toml` | `ryo-only (E2E gate)` | `P0` | Capture and verify raw **unsorted** publication stream parity (`EveryRow`, `NodeOrigin::InCell`, `retain_candidates`) alongside existing 7-corpus sorted wall-time and RSS budgets, plus pre-P1 allocation/RSS baselines. Proof: unsorted `1w == 10w` parity across all 5 corpora before P1 starts. |

---

## Wave 1 — Rewrite-Protecting Rules (Before P1–P3 Cutovers)

| ID | Source | What | Action | Where | Target Asset | Scope | Pairs With | Invariant, Exclusions & Proof |
|---|---|---|---|---|---|---|---|---|
| **B-04** | `#1` `#6` `Killer-A` | `rule` | `extend` | `tm root` | `tastemaker/specs/idiomatic-rust/0.3.20` -> `0.3.21` (`no-public-options@0.3.0` -> `0.4.0`, `no-sentinel-values`) | `universal` | `P1`, `B-10` | Ban `Option<T>` in struct fields, enum variant payloads, and non-trait fn parameters across all crates (forcing explicit state enums); update `no-sentinel-values` to mandate domain enums (not `Option`) AND ban syntactic sentinel construction via `::from(MAX)` or `try_from(...).unwrap_or(MAX)` into semantic identifiers (`PlanNodeId`, `RowIndex`, `ColumnNumber`, `Position`). Preserve std trait impls (`Iterator::next`), `serde` boundary DTOs, sparse storage, tests, and explicit telemetry saturation. Proof: TM positive/negative scenarios + 0 findings after sweep. |
| **B-05** | `#3` `#4` | `rule` | `extend` | `tm root` | `tastemaker/specs/idiomatic-rust/0.3.21` (same bump as `B-04`: `no-ok-on-result` + tuple wildcard gap) | `universal` | `P1` | Close the two syntactic gaps left by existing Clippy/TM rules: ban `let Ok(..) else { continue }` silent error skips and tuple-match wildcard `_ =>` arms over project-owned enums (preserve primitive, string, and external `#[non_exhaustive]` matches). Proof: TM positive/negative scenarios. |
| **B-06** | `#17` | `rule` | `extend` | `tm root` | `tastemaker/specs/domain/0.4.24` -> `0.4.25` | `role-scoped (domain & kernel)` | `P1` | Complete pure-kernel host-effect boundary by banning ambient `std::time` inside `domain/` and `crates/kernel/` (preserving storage adapter thread-ID ownership and legitimate raw-byte query semantics; single-point UTF-8 decoding is enforced at provider ingestion in `B-11`). Proof: TM scenarios + 0 findings. |
| **B-07** | `#20` | `rule` | `new` | `tm root` | `tastemaker/specs/idiomatic-rust/0.3.21` (same bump as `B-04`) | `universal` | `P1`, `B-19` | Ban `.lock()` calls inside `for`/`while`/`loop` bodies across all crates; require loops to operate on thread-local state and immutable shared inputs while moving synchronization to explicit setup and coordination boundaries. Proof: TM scenarios + `10w` scaling checks (`B-19`). |
| **B-08** | `#7` | `rule` + `spec` | `extend` | `tm root` + `tm ryo kernel` | `tastemaker/specs/concept/0.3.19` -> `0.3.20`; `projects/ryo/crates/kernel/tastemaker/specs/kernel/0.1.42` -> `0.1.43` | `role-scoped (all concepts)` | `P1`–`P3`, `B-02` | Enforce single semantic owner and single canonical execution contract per concept/operator: ban runtime retry/fallback delegation across independent evaluators (planning selects physical strategy once; no silent runtime fallback), and require differential plus hot-operator replay proofs for every physical operator variant. Proof: TM scenarios + differential replay suite. |
| **B-09** | `#18` `Killer-B` | `spec` + `template` | `new` | `tm root` | `tastemaker/specs/pipeline/0.1.0` -> `0.2.0`; `concept/0.3.20` (same bump as `B-08`) | `role-scoped (lifecycle & publication owners)` | `P1`–`P3` | Typestate phase separation (`Unbound -> Bound -> Prepared -> Running` with consuming transitions and private constructors) plus validated publication gate: persistence and cache writers accept only a validated `PublishableResult` token constructed exclusively by the completion owner (`Killer-B`). Proof: compile-fail UI tests + failure-injection retry parity tests. |
| **B-10** | `#4` `Killer-A` | `dylint` | `new` | `tools/lints/` | `tools/lints/src/` | `universal` | `P1`, `B-04` | Type-resolved Dylint check rejecting defaulted narrowing (`Result::unwrap_or(MAX)` / `unwrap_or_default()`) into semantic identifier types and resolved `Result` swallows where syntax cannot distinguish `Option` from `Result` (preserving explicit telemetry saturation). Proof: `tools/lints` compile-fail UI fixtures. |

---

## Wave 2 — Fact-Store & Lifecycle Contracts (Paired With P2)

| ID | Source | What | Action | Where | Target Asset | Scope | Pairs With | Invariant, Exclusions & Proof |
|---|---|---|---|---|---|---|---|---|
| **B-11** | `Arch` | `spec` + `template` + `rule` | `extend` | `tm ryo language` | `projects/ryo/crates/languages/interface/tastemaker/specs/{language@0.5.76->0.5.77, language-crate@0.4.86->0.4.87, provider-adapter@0.1.6->0.1.7, linked-providers@0.1.0->0.1.1}` | `ryo-only (9 language adapters)` | `P2` | Update provider specs and scaffold templates **before** migrating adapters: mandate live-visit `[nodes \| tokens]` projection (removing `Elements`/`filler_writer` requirements), single-point UTF-8 validation at source ingestion, lazy `InvalidSpan` bits, and zero eager `Dictionary::intern`/`find_slot` calls inside syntax `passes/`. Proof: fresh scaffold check + all 9 provider contract suites. |
| **B-12** | `#13` | `rule` + `template` | `new` | `tm root` | `tastemaker/specs/idiomatic-rust/0.3.21` (same bump as `B-04`); `concept-roles/0.1.9` -> `0.1.10` | `universal` | `P2` | Require every `reset()`/`clear()` implementation on structs across all crates to exhaustively destructure `let Self { ... } = self;` with no `..` (preventing both missed fields and accidental reset of immutable config or instruments), paired with lifetime-split worker state in `concept-roles`. Proof: TM scenarios + successive-file failure and epoch-rollover isolation tests. |
| **B-13** | `#9` `#14` `#19` | `rule` + `spec` | `new` | `tm root` | `tastemaker/specs/concept-roles/0.1.10` (same bump as `B-12`) | `role-scoped (writers & stores)` | `P2`–`P3` | Materialization writer authority & owning-buffer non-`Clone`: only designated `Writer`/`Sink` capability ports may allocate materialized tables; owning execution graphs and mutable column buffers must not implement `Clone` (immutable `Arc` handles like `Shape` remain `Clone` with zero-copy proof); require RAII guard ownership transfer and failure, unfinished-write, and final-owner recycling proofs (`#14`). Proof: TM scenarios + DHAT zero-copy handle + failure-recycling tests. |

---

## Wave 3 — Engine Cutover, Admission & Deletion Gates (Paired With P1–P3)

| ID | Source | What | Action | Where | Target Asset | Scope | Pairs With | Invariant, Exclusions & Proof |
|---|---|---|---|---|---|---|---|---|
| **B-14** | `Arch` | `spec` + `rule` | `extend` | `tm ryo kernel` + `tm ryo workspace` | `projects/ryo/crates/kernel/tastemaker/specs/kernel/0.1.43` (same bump as `B-08`); `projects/ryo/tastemaker/specs/workspace/0.3.57` (same bump as `B-02`, covering `crates/engine/`) | `ryo-only (kernel & engine)` | `P3` | Enforce Wall B anti-creep (ban `SpanSet`/`NodeSet`/join/traversal imports inside admission modules across `engine` and `kernel`) and require explicit `NativeExtent` and `NullKeyPolicy` parameters on every canonical `Bind`/probe port. Proof: TM scenarios + compile-time exhaustiveness. |
| **B-15** | `Arch` | `rule` | `new` | `tm ryo workspace` | `projects/ryo/tastemaker/specs/workspace/0.3.57` (same bump as `B-02`) | `ryo-only (workspace)` | `P1`, `P2`, `P3` | Post-cutover deletion gate preventing resurrected legacy layers after each phase lands: P1 bans `ScalarEvaluationService` and `FlatProjection::Fallback`; P2 bans `FlatArena`, `hydrate_segment`, and `filler_writer`; P3 bans `witness_run`, `BandAttempt`, `PrefixResolution::Fallback`, and legacy per-rule fallback evaluators. Proof: TM negative scenarios + 0 occurrences post-cutover. |

---

## Wave 4 — Bounded I/O & Post-P3 Executable Performance Hardening

| ID | Source | What | Action | Where | Target Asset | Scope | Pairs With | Invariant, Exclusions & Proof |
|---|---|---|---|---|---|---|---|---|
| **B-17** | `#12` | `rule` + `template` | `new` | `tm root` | `tastemaker/specs/idiomatic-rust/0.3.21` (same bump as `B-04`); `adapter/0.5.14` -> `0.5.15` | `universal` | `Post-P3` | Ban unbounded `std::fs::read` / `read_to_string` across all production `src/` and provide a byte-limited reader capability in `adapter` rejecting oversize inputs during reading (closing unbounded reads in cache and file adapters). Proof: TM scenarios + oversize-input refusal behavioral tests. |
| **B-18** | `#16` | `rule` | `extend` | `tm root` | `tastemaker/specs/domain-structure/0.1.14` -> `0.1.15` | `role-scoped (hot kernel)` | `Post-P3` | Cold-path diagnostic isolation: ban diagnostic `Display`/rendering helpers inside hot execution kernels without duplicating `no-string-literals`; exempt cold diagnostic renderers and query-required numeric-to-text conversions. Proof: TM scenarios + Callgrind hot-operator replays. |
| **B-19** | `#8` `#11` `#20` | `harness` | `extend` | `projects/ryo/` + `tools/perf/e2e-gate/` | `projects/ryo/crates/engine/tests/suites/allocations.rs`; DHAT/Callgrind suites; `tools/perf/e2e-gate/` | `ryo-only (perf CI)` | `P0` (baseline) -> `Post-P3` (ratchet) | Record pre-P1 baselines and ratchet post-P3 warmed per-file allocation, nested-scan scaling, and `10w` parallel contention budgets with hard executable evidence instead of brittle syntax heuristics. Proof: DHAT + Callgrind BMF + `10w` scaling gates. |
