# Canonical Fallback-Free Ryo Engine Roadmap

This document scopes the full canonical Ryo engine redesign (`P0 -> P1 -> P2 -> P3`), grounded in quiet 1-worker `perf` profiles across five giant corpora (`vscode`, `django`, `polars`, `ruff`, `tastemaker-on-ryo`).

> **Core invariant:** **One canonical, mathematically sound execution path per layer — zero fallback layers, zero dual fast-path/slow-path splits.** Each phase replaces and deletes the legacy subsystem in the same atomic cutover so `main` never accumulates dual engines.

---

## Execution & Review Operating Model

- **Outer loop & harness (`Antigravity`):** owns phase sequencing (`P0 -> P1 -> P2 -> P3`), spec/contract definitions, isolated git worktree lifecycle, quiet benchmark verification gates, PR/CI management, and zero-dual-path discipline.
- **Implementer (`Codex`):** executes heavy engine, adapter, and verification implementation inside isolated `codex exec -s workspace-write -c 'approval_policy="never"'` worktrees with dedicated `CARGO_TARGET_DIR` directories and explicit contract + parity exit gates.
- **Three-way review on all work (`Claude` + `Codex` + `Antigravity`):** every PR receives read-only adversarial static review from both Claude (`claude -p --model opus --permission-mode plan`) and Codex (`codex exec -s read-only`), reconciled and verified by Antigravity before merge.
- **Repository skills (`.agents/skills/`):** every phase follows the repository skills — `architecture`, `perf-iteration`, `interface-ownership`, `fix-at-source`, `testing-contracts`, `enforce-with-tools`, `asymptote`, and `adversarial-review`.
- **Disk hygiene & continuous cleanup:** the outer loop monitors free disk space continuously and removes disposable/merged git worktrees (`git worktree remove` + `git worktree prune`), per-worker `CARGO_TARGET_DIR` build caches, and temporary benchmark/profile artifacts immediately after each phase lands.

---

## 1. Ground-Truth Baseline (Quiet `--full`, `jemalloc,off-only`)

| Corpus | Language / Rules | Files | Ryo `1w` | Ryo `10w` | Native Parser Floor (`1w`) | Native Linter Reference |
|---|---|---:|---:|---:|---:|---|
| `vscode` (`src/`) | TS / oxlint 96 | 12,661 | `85.00s` | `15.75s` | `0.76s` (`0.9%` — `oxc_parser` + `oxc_semantic`) | `oxlint`: `2.87s 1w` / `0.75s 10w` |
| `django` | Python / Ruff 418 | 2,873 | `14.04s` | `3.27s` | `0.18s` (`1.3%` — `ruff_python`) | `ruff`: `~0.90s 1w` / `0.18s 10w` |
| `polars` | Rust / Clippy 70 | 2,397 | `6.19s` | `1.15s` | `0.41s` (`6.7%` — `ra_ap_parser` + lexer) | Parse-floor ceiling `15.1x` |
| `ruff` | Rust / Clippy 70 | 2,055 | `6.31s` | `2.48s` | `0.37s` (`5.9%` — `ra_ap_parser` + lexer) | Parse-floor ceiling `17.1x` |
| `tastemaker-on-ryo` | 9-lang / 366 rules | 6,868 | `22.54s` | `7.72s` | `~0.35s` (`~1.5%`) | 44.8% productive + cross-file |

### Cross-Language CPU Breakdown (`perf record -e cpu-clock -F 997`, 0 Lost Samples)

| Architectural Wall | `vscode` (TS) | `django` (Py) | `polars` (Rs) | `ruff` (Rs) | `tm-9lang` |
|---|---:|---:|---:|---:|---:|
| **Native parser floor** | `0.9%` (`0.76s`) | `1.3%` (`0.18s`) | `6.7%` (`0.41s`) | `5.9%` (`0.37s`) | `~1.5%` (`0.35s`) |
| **Wall C — Fact projection** (adapter + `ryo_language` + `ryo_tree` + `ryo_symbols` + `from_utf8`) | `13.2%` (`11.2s`) | `9.1%` (`1.28s`) | `22.3%` (`1.38s`) | `20.8%` (`1.31s`) | `8.7%` (`1.96s`) |
| **Wall B — Screen & dispatch** (`ryo_engine::screen` + `scan`) | `6.5%` (`5.5s`) | `7.9%` (`1.11s`) | `8.0%` (`0.50s`) | `7.4%` (`0.47s`) | `9.2%` (`2.07s`) |
| **Wall A — Materializing relational engine** (`ryo_operators` + `ryo_store` + `ryo_table` + `memcpy`/alloc/sort/regex) | `~66%` (`~56s`) | `~67%` (`~9.4s`) | `~52%` (`~3.2s`) | `~54%` (`~3.4s`) | `~66%` (`~14.9s`) |
| *Inside Wall A: recursive `ScalarEvaluationService` fallback* | `0.2%` | `4.4%` | `1.5%` | `1.9%` | `6.2%` |

### Phase 0 Measured Findings (Hard Ground Truth)

- **Unsorted `1w == 10w` parity (`P0.1`):** All 5 corpora (`polars`, `ruff`, `django`, `vscode`, `tastemaker-on-ryo`) emit byte-identical raw unsorted `(rule, file, start, end)` streams at `1w` and `10w` (raw SDK answers differ only in the upper 32-bit file-ID bits of `NodeId`).
- **Residual attribution (`P0.5`):** `96.21%` (`11.06s` / `11.5s`) of `vscode`'s residual (`memcpy`, `jemalloc`, `sort`, `hash`, `core/alloc`) belongs to Walls A+B+C (`72.86%` Wall A alone — `selection_paths`, `native_keyed`, `distinct`), leaving only **`0.44s`** non-A/B/C fixed overhead (`0.29s` native Oxc + `0.11s` I/O/harness + `0.04s` setup).
- **Oxc semantic & suppression reality checks (`P0.2`):**
  - Presence-only admission achieves **0 misses across 17,015 findings**, admitting `1.5x–2.4x` more pairs than `witness_run` (confirming admission must cut over atomically with the P3 shared engine).
  - **`oxc_semantic` skip rate on `vscode` is `0 / 12,661` (`0%`)** (`eslint.no-global-assign` reads `binding-read` without a syntax atom; `flow` admits `88.98%`). `oxc_semantic` (~`0.60s`) must be budgeted honestly on `vscode`, not assumed away.
  - Suppression fragments (`eslint-directives` `3.06%`, `suppress-matches` `1.84%`, `lint-attributes` `5.68%`) are only `1.8%–5.7%` of executed steps — **`94%–98%` of Wall A is in the rule bodies themselves**, so Wall A pack-wide sharing targets common rule-body scans, hops, and predicate pipelines.
- **Direct-Oxc Wall C feasibility (`P0.3`):** Projecting all `26.87M` AST nodes **and** all `47.98M` tokens (`64%` of all elements!) with `LTO=off` measured **`+0.990s` median** (`11.3x` faster than today's `11.2s`). Keeping tokens **lazy / on-demand from the live parse** (projecting AST nodes up front and materializing tokens only when a token-reading rule has a candidate or needs a raw-byte whitespace scan) is the mandatory unlock to bring Wall C to **`<=0.40s`** and beat `oxlint`'s `2.87s 1w`.

---

## 2. Unified Canonical Architecture (One Path Per Layer)

> **One pack-compiled, ordered relational dataflow over demand-driven canonical indexed facts — with exact monotone presence admission gating expensive fills and compiled ordered multiway indexed binding over 1,024-lane register batches executing every file-local and cross-file rule.**

### Wall C — Single Canonical Indexed Fact Store (All 9 Languages)

1. **Live parser-visit single-pass projection (AST nodes eager, tokens lazy on demand):** Keep `Oxc`, `Ruff`, and `ra_ap_syntax` trees alive for the scoped file visit. Project the `26.87M` AST nodes directly into canonical columnar segments (`[nodes | tokens]` slabs), and materialize the `47.98M` tokens **lazily on demand from the live parse** only when a token-reading rule actually produces candidates (or handle `eslint.no-irregular-whitespace` via direct raw-byte scan).
2. **Preserve exact identity & token invariants:** Because segments number all nodes before tokens (`kernel/tree/src/numbering/service.rs:211-285`), deferring or eliding token columns never shifts a single node ID, while preserving embedded-segment host attachment and exact token identity whenever tokens are demanded.
3. **Single-point UTF-8 validation & lazy interning:** Validate raw source once at ingestion (`TokenText::{AsWritten, Decoded}`, preserving Python byte-preserving recovery, TS invalid suffix handling, and Rust BOM). Match pack constant literals directly by bytes/perfect hash (`VocabId`). Assign file-local `WordId`s lazily only for columns used as join, group, or crossing keys, and global IDs only for cross-file crossings in canonical file order (`1w == 10w` deterministic by construction).
4. **Lazy span validation:** Compute the four validity bits (`{text, places} x {Own, Whole}`) during construction at one check per element, raising `InvalidSpan` lazily only when an operator reads coordinates (keeping fault semantics byte-identical while deleting per-extent rescan caches).
5. **Worker-owned arena reuse:** Reuse column capacities across files with zero per-file reallocations.
6. **Deleted legacy paths:** TS `FlatArena` replay and `collect_flow` re-parse; Rust `ensure_elements` / `hydrate_segment` second tree; double string interning (`Symbols -> text_of -> Dictionary::find_slot` + per-file dictionary clear); `filler_writer` row-to-column re-encoding; unconditional eager `ElementSets` and unused `by_field` postings.

### Wall B — Exact Monotone Presence Admission (`<1%` CPU)

1. **Boundary of responsibility:** Wall B decides **which expensive fills and semantic passes to compute** (`oxc_semantic`, Python model, decoded literals) and keeps observable obligations sound. Structural matching beyond a single edge belongs strictly in Wall A's shared dataflow.
2. **Closed presence-atom whitelist (O(1) at construction, monotone, existential, join-free):**
   - `kind(K)` and `field(F)` present,
   - direct `edge(K_parent, field, K_child)` (parent is already on the construction stack),
   - exact pack `vocab(V)` spelling on demanded token kinds,
   - proven necessary `factor(L)` regex literal over the correct spelling domain,
   - cheap provider fact-class counter before expensive fill,
   - explicit **obligation atoms**: `incomplete(R)`, `invalid_span{text,places}x{own,whole}`, `may_fault(node)`, and observation-producing roots (`noqa_matches`, etc.).
3. **Compilation:** Bounded monotone Boolean circuit (AND for joins, OR for unions, left-only for antijoin; no exponential CNF blowup) with inverted feature-to-bitset subscriptions.
4. **Deleted legacy paths (~24k–28k LOC):** `engine/src/screen/concepts/{witness_run, exact, fact_words}`, `screening_pass`, `stops/`, and the `certified` split-ordering shortcut.

### Wall A — Whole-Pack Compiled Ordered Indexed Dataflow (1,024-Lane Register Batches)

1. **Pack-wide physical sharing from day one:** Lower all rules in a pack into one shared physical graph targeting the `94%–98%` of work inside common rule-body scans, parent/child/field hops, and predicate pipelines (as well as shared fragments).
2. **One canonical binding primitive (`Bind` / `Extend`):**
   - Executes over bounded **1,024-lane columnar register batches** with a selection vector (sparse results run immediately without waiting for a full batch).
   - Uniform sorted-position index abstraction: `KindPostings`, `parent`, `ChildRange`, segment bounds, span-key postings, and typed sorted composite key runs built once at barriers.
   - Intersects multiple constraints before expanding combinations, pushes predicates to the earliest semantically legal bind step, and short-circuits existential probes (`Exists` / `NotExists`) on first match.
   - Enforces `NativeExtent::{Own, Whole, Filled}` at **every hop** and encodes `NullKeyPolicy::{SkipNull, KeepNull}` explicitly (`Select` equality skips nulls; `Antijoin` keeps nulls to exclude matching null left rows).
3. **One complete typed Scalar Bytecode VM:** Compiles 100% of `Scalar` expressions across every operator (`Select`, `Project`, `Extend`, `Having`, `GroupBy`, `Distinct`, `Call`, `Test`, `Member`, dynamic regex/glob, short-circuit `MayFault` faults). Deletes `ScalarEvaluationService` completely.
4. **Explicit semantic barriers (one implementation each):** `Distinct`, `Antijoin`/`Difference` over sealed exclusion domains, `GroupBy`/Aggregate, `Order`/`Rank`/`AsOf`, `Closure`/`Cycles`/`Worklist` fixpoints, `Render`/`Capture`, completeness/withholding boundaries, and **cross-file Tastemaker exchange** running over the exact same engine.
5. **Preserved semantic & Hexagonal DI contracts:**
   - Separate `rows` and `obligations` edges per logical `PlanNodeId` so `WithholdInput` suppresses file-local execution while cross-file scoped filtering still propagates faults.
   - CSE key includes `(fault_scope, completeness_scope, MayFault_order_class)` so shared nodes never leak partial evidence or alter fault order.
   - Explicit canonical `OrderSpec` for `EveryRow` (covering join occurrence order, union branch order, `NodeOrigin::InCell` sorting, and `answers::retain_candidates`), restored before any order-sensitive consumer.
   - Zero `dyn`, zero `unsafe`, zero `#[allow]`/`#[expect]`, nominal ports passing `release-dylint` and `tm check`.
6. **Deleted legacy paths (~22k–45k LOC):** `prefix*`, `band*`, `selection_paths*`, `keyed`, `native_keyed`, `restricted`, `kernel_execution/{dispatch,probe,descent}`, `flat_eval`/`flat_rows` fallbacks, runtime dense/sparse lookup heuristics, the 5 antijoin strategies, and legacy carry/framing execution.

---

## 3. Phased Cutover Sequence (Zero Dual-Path Accumulation)

Every production phase is built in an isolated worktree and merged atomically with deletion of every subsystem it replaces in the same PR.

| Phase | Deliverables | Deleted in Same Cutover | Exit Gate |
|---|---|---|---|
| **Pre-P1 — Retire Ryo CLI** *(right after `ryo 0.3.0` + fast `tm` ship)* | Convert `projects/ryo` into an SDK-only library workspace (`idiomatic-sh-ryo-sdk` is the sole edge); keep all shared CLI/distribution specs in `tm root` intact for `asymptote` and `tm`; re-target Ryo-specific checks (such as `provider-registration`) onto `crates/edges/sdk`; remove `idiomatic-sh-ryo` CLI pin from `tools/install.py`. | `projects/ryo/crates/edges/cli/`, `projects/ryo/distribution/`, 8-target Ryo CLI binary release builds | 100% green CI across `ryo`, `tastemaker`, and `asymptote`; zero lost `tm root` CLI rules. |
| **P0 — Feasibility & Specs** | Capture raw **unsorted** publication oracles across all 5 corpora (fixing the sorted-only blind spot in `e2e-shootout`); lock canonical specs (`OrderSpec`, lazy `InvalidSpan`, CSE fault/completeness key, presence-atom whitelist); measure presence-admission shared work and `oxc_semantic` demand; run disposable TS direct-Oxc Wall C benchmark; capture residual callgraph attribution and pre-P1 DHAT/RSS baselines. | Disconnected `bulk_screen_files` counter | TS Wall C `<=0.60s` target (`<=0.80s` go/no-go); credible measured path to `A <= 1.0s` (`vscode`) / `<=0.4s` (`django`). |
| **P1 — Complete Scalar Bytecode VM** | Compile 100% of `Scalar` expressions across all operators into one typed register bytecode VM. | `ScalarEvaluationService`, `FlatProjection::Fallback`, scalar callback hooks | 100% unsorted + sorted parity across all 5 corpora; `1w == 10w`; P1 deletion gate active. |
| **P2 — Canonical Indexed Fact Store (All 9 Languages)** | Update Ryo provider specs and scaffold templates first (`B-11`); migrate all 9 adapters onto live-visit `[nodes \| tokens]` columns, lazy text/interning, lazy `InvalidSpan` bits, and worker arena reuse. | TS `FlatArena` + `collect_flow` re-parse; Rust `ensure_elements`/`hydrate_segment`; double interning; `filler_writer` row encoding; eager `ElementSets`/postings. | All 9 provider suites green; exact parity; `vscode` Wall C `<=0.60s`; P2 deletion gate active. |
| **P3 — Atomic Whole-Pack Engine + Admission + Project Exchange** | Developed off `main` in milestones `P3a` (admission + shared graph) -> `P3b` (1,024-lane `Bind` + barriers + `OrderSpec` + `rows`/`obligations`) -> `P3c` (project exchange), then merged atomically. | All ~45k–65k LOC of `witness_run`, `exact`, `fact_words`, `screening_pass`, `stops/`, `certified`, `prefix*`, `band*`, `selection_paths*`, `keyed`, `native_keyed`, `restricted`, `kernel_execution/{dispatch,probe,descent}`, dense/sparse heuristics, 5 antijoin paths, legacy carry/framing executor. | Quiet fat-LTO `e2e-shootout gate --full` across all 7 giant corpora (`1w` + `10w`, unsorted + sorted parity, Peak RSS & allocation ratchets); P3 deletion gate active. |

---

## 4. Honest Performance Budgets (`1w` Gold-Standard Primary Target, Quiet Fat-LTO `--full`)

**Single-threaded (`1w`) wall time is the primary gold-standard metric** because hardware core counts vary across machines and `1w` measures pure algorithmic efficiency without hiding overhead behind parallel workers (`10w` verifies lock-free scaling).

| Corpus | Current `1w` / `10w` | Primary `1w` Target | Secondary `10w` Target | Native Reference (`1w` / `10w`) |
|---|---|---|---|---|
| `vscode` (TS 96) | `85.00s` / `15.75s` | **`<2.87s` (`~2.55–2.80s`)** | `<=0.60s` | `oxlint`: `2.87s` / `0.75s` |
| `django` (Py 418) | `14.04s` / `3.27s` | **`<0.90s` (`~0.80–0.90s`)** | `<=0.18s` | `ruff`: `~0.90s` / `0.18s` |
| `polars` (Rs 70) | `6.19s` / `1.15s` | **`0.70–0.90s`** | `<=0.18s` | `ra_ap_parser` floor `0.41s` (max `15.1x`; no Rust parser rewrite in scope) |
| `tastemaker-on-ryo` (9-lang 366) | `22.54s` / `7.72s` | **`2.0–3.5s`** | `<=0.90s` | 44.8% productive + cross-file |

**Measured-Grounded `1w` Wall Budget (Fat-LTO):**
- `vscode` (`~2.65s 1w`, beating `oxlint` `2.87s 1w`): `~0.76s` OXC parse + `~0.55s` `oxc_semantic` + `<=0.35s` Wall C (nodes-only + lazy tokens from live parse) + `<=0.02s` Wall B + `<=0.77s` Wall A (1,024-lane `Bind`) + `~0.20s` fixed I/O/setup/pub.
- `django` (`~0.85s 1w`, beating `ruff` `~0.90s 1w`): `0.18s` Ruff parse + `<=0.14s` Wall C + `<=0.01s` Wall B + `<=0.40s` Wall A + `~0.12s` fixed I/O/setup/pub.
