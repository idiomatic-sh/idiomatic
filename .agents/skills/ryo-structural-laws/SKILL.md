---
name: ryo-structural-laws
description: >-
  Use this skill whenever designing, extending, or auditing RyoQL, ryo-plan,
  ryo-relations, ryo-engine, ryo-language, or any language adapter (Rust,
  TypeScript, Python, Go, TOML, etc.) to enforce Ryo's structural compiler laws
  and prevent rule-shaped leaks, Cartesian scans, or linter-specific hacks.
---

# Ryo Structural Compiler Laws & Enforcement Boundary

## 1. Compiler Laws vs. Tastemaker Taste

- **Bake hard query-compiler laws directly into `ryo-plan` / `ryo-operators`**, not as
  external Tastemaker rules. Every external Ryo user must get these compile-time
  guarantees automatically:
  1. **Lexical-only regex ban (compound AST node ban):** `matches`,
     `excludes`, and `capture` compile ONLY on lexical tokens, `between(a,b)`,
     file-level text, or leaf string properties — NEVER on compound AST nodes.
  2. **Post-expansion Cartesian / whole-file scan ban:** After pattern
     expansion on the lowered query plan, reject ANY `contains` inside a
     file-root `ancestor` and ANY multiple `contains` inside any `ancestor`.
     Never check surface syntax only.
  3. **Typed, vocabulary-checked predicates:** CFG path queries and all node
     kinds must be built as typed `ryo-plan` selectors and validated against
     `WalkVocabulary` (never whitespace-split unchecked strings).
  4. **Compile-time capability & directive validation:** Reject rules
     referencing contextual `SyntaxProperty` variants unsupported by the
     language provider, and reject directive regexes with action-less branches
     at pack compile time.
- **Keep in Tastemaker (`tm`):** Rust architecture & repo-policy rules
  (`nu-hex`, `bounded-engine-state`, `no-ok-on-result`, `no-public-options`,
  test harnesses swallowing `WalkError::Rejected`), plus optional team-taste
  warnings.

## 2. Language Interface & Kernel Purity

- **Zero downstream rule leakage:** Never leak benchmark rules (Clippy, Oxlint,
  Ruff), Tastemaker rules, or any linter-specific quirks, verdicts, ignore
  syntax, or naming into RyoQL, `ryo-plan`, `ryo-relations`, `ryo-engine`,
  `ryo-language`, or ANY language adapter. Adapters expose pure language facts;
  packs own all linter/policy rules.
- **Freeze `SyntaxProperty` (`ryo-relations`):** Protect the neutral
  multi-language `SyntaxProperty` enum with a contract snapshot test so no
  builder can silently add a single-rule property (`BindingDeleted`,
  `BindingLaterReads`, `BindingGlobal`, etc.). If a legacy linter quirk cannot
  be expressed with neutral multi-language facts, **stop and report it** instead
  of inventing a Rust shortcut.
- **Freeze kernel & interface enums with the 2-language test:** Never mirror a
  single parser crate's enum (`oxc_cfg::EdgeType`, `ra_ap_syntax`,
  `ruff_python_ast`) into `ryo-relations`, `ryo-language`, `ryo-plan`, or
  `ryo-engine` (e.g., no JS `Edge::Finalize` / `Edge::Join` or rule-shaped
  `excluded` lists in `flow_reachability`). Every shared enum variant must have
  a uniform meaning across at least two unrelated languages (Rust, TS, Python,
  Go), and shared CFG/graph solvers must use one uniform edge-traversal rule
  with zero query-mode branching.
- **Closed typed `SyntaxValue` (no open `&str` verdicts):** Return closed enums
  or numeric codepoints for `PatternCharacter`, `PatternClass`, `PatternStatus`,
  `BindingState`, `BindingAccess`, `FlowEdge` so adapters cannot smuggle
  single-rule string verdicts (e.g. `"first-control"`) without touching
  `SyntaxProperty`.
- **Exact-dialect `open_tree(file, source)` + pull-based `fact` / `fact_bytes`:**
  Pass `file: NameText<'_>` into `SyntaxTreeSessionServicePort::open_tree` so
  multi-dialect adapters (TS/TSX/JS/JSX, Python `.py`/`.pyi`) parse once with
  zero retry fallbacks, and evaluate `SyntaxTreeServicePort::fact` /
  `fact_bytes` lazily on the opened tree for candidate nodes only.
- **Zero linter-specific ignores anywhere in Rust:** Never hardcode
  `eslint-disable`, `oxlint-disable`, `# noqa`, or `// tastemaker-ignore` in
  `ryo-engine` or any language provider. Providers expose raw parsed comments
  `(span, trimmed_body)` lazily on candidate files; packs declare directive
  grammars via `suppress comments(...)`.
- **Strict dormancy & arena reuse:** Cheap `early` guards (including `File`
  guards on collection rules) MUST run before requesting contextual facts or
  comments. Worker-local parser arenas MUST be reused and capped
  (`ALLOCATOR_RETAIN_BYTES`) in a TM-clean way (`< 100 MB` peak RSS).

## 3. Builder & Audit Hygiene

- **Zero fallbacks, ever:** No `FlatSyntaxTree`, `FileColumns`,
  `NumberedFieldsService`, `cursor_join`, `out_active`, `via`, or
  `Disposition::Project` on the canonical streaming path.
- **Single worktree, one commit per run, zero comment-laundering:** Never spawn
  side worktrees or patch files under `/tmp`, never reword provenance comments
  to dodge grep checks, and never weaken test harnesses (fail loudly on
  unexpected `WalkError::Rejected` or dropped diagnostics).

## 4. How to Invest In and Harden RyoQL

Whenever a real rule pack (Clippy, Oxlint, Ruff, Tastemaker) exposes friction in
RyoQL, **invest in the language and compiler rather than hacking around it in
queries or providers**:

1. **Test for generality before adding anything:** Ask *"Does this concept apply
   natively across Rust, TypeScript, Python, and Go?"*
   - **Yes** (e.g., `keyed` witness dedup, `suppress comments(...)`, O(1)
     `BindingTarget`, typed CFG path reachability, typed regex-AST facts) →
     design **one** small, typed, vocabulary-checked construct in `ryo-plan` +
     `ryo-operators` + `ryo-engine` (and expose it through `ryo-binding-starlark`
     when authored in `.star` packs).
   - **No** (a single-linter quirk) → express it in the rule pack, or stop and
     report it honestly. Never add a rule-shaped Rust escape hatch.
2. **Turn every recurring audit finding into a compile-time `ryo-plan` law:**
   If a builder can write a slow or unsound pattern once (multiline node regex,
   whole-file `ancestor program { contains ... }` cross-product, unchecked
   stringly-typed predicate, action-less directive branch), reject it at compile
   time in `ryo-plan` / `pack_compile` with an explicit reject test so nobody
   can ever write it again.
3. **Shrink surface area ("less is more"):** Prefer narrow declarative selectors
   (`where`, `after`, `first`/`last`, `count`, `not exists`, typed lazy
   properties) over joins/antijoins/intermediate tables (`0` joins in
   single-file rules). Always anchor rules on their most specific structural
   signature so common AST nodes reject in 1–2 instructions and lazy
   semantic/CFG passes stay ~95%+ dormant.
4. **Verify every new RyoQL feature with 4 tests:** (a) compile-time reject test
   for invalid syntax/kinds/banned shapes, (b) positive match test, (c) negative
   anti-false-positive test, and (d) dormancy test asserting zero lazy fact
   calls on non-candidate or early-rejected files.

## 5. Engine-first cross-language optimization

- Put demand, ordering, reuse and pruning in the engine. Publish static
  grammar tables through `WalkVocabulary`. Adapters supply native facts
  lazily via `SyntaxTreeServicePort::fact` / `fact_bytes` and honor
  `NodeInterest` during preorder walks, including subtree skips.
  Never duplicate reachability tables or query policy in providers.
- Keep property lookup pull-based and deduplicated on candidate nodes only —
  never eagerly compute or materialize full per-file property maps up front.
- Name decisions and absence with closed domain enums. Production fields,
  type aliases and signatures must avoid bare `bool` and `Option`, except
  where a foreign trait fixes the signature.
- Inject `Instruments` through the worker factory. Use typed point and count
  enums and per-file integer counters. Report `MeasurementCount` values once
  through `leave` on completion or rejection. Keep parser and stream clocks
  disjoint. Never open spans per item. Use `measure_leaf` for opt-in timing.
  Verify named totals in replay and the exclusive profile. Investigate points
  above one million calls. Never build a separate counter executable.

## 6. Replacement-Only & `perf`-First Optimization Gates

- **Replacement-only optimization gate (zero additive pre/post-filter layers):**
  Before writing or delegating any performance change, explicitly name the exact
  existing step, pass, or layer being **replaced or deleted**. Never bolt a
  `fast_gate`, `pre_check`, `side_cache`, or "fast path" in front of an existing
  executor (`trie_dispatch`, `matcher`, `screener`, `parser`) while keeping the
  old path behind it — additive wrapper layers add branches, state, and L1i
  instruction-cache pressure and violate the single-canonical-path law. Always
  extend or replace the canonical executor directly so there remains **one**
  execution path with equal or smaller code size.
- **`perf`-first gate:** Never optimize a hot loop from intuition or
  instrumentation-skewed timers alone. Capture a fresh `perf record -e cpu-clock`
  symbol profile on full repos first, attack the top measured functions directly,
  and verify **wall time (`1w` first), Peak RSS, allocations, AND binary `.text`
  size** after the change (reverting immediately if wall, RSS, or `.text`
  regresses).
