# Prior art: is the drafted Ryo architecture what Ruff, rust-analyzer and Oxc do?

Bead ryo-fmx3.1.13.23.4.103. Read 28 Nov 2026 from the current source: Ruff `3b60cb5f7c63` (28 Nov), rust-analyzer
`efc6ca74690b` (27 Nov), Oxc `bac203189f79` (28 Nov). Links pin those revisions. Counts come from shell greps over
`crates/`; a "pub fn ... Option<" count covers single-line signatures only.

## The plain answer

1. The parts that make Ryo fast are tried and true. All three use many crates, reuse memory per worker or per file (Oxc's `AllocatorPool` is our store pool), dispatch statically on hot paths and run files in parallel with rayon. Ruff keeps a cache between runs exactly as we draft it.
2. The parts that make Ryo modular are ours. None of the three has named layer folders, hex folders inside crates, a `UseCase` trait per crate, generics over a swappable store, an API listing per crate, or a ban on `Option`.
3. rust-analyzer's style guide argues against two of these: generic code across crate boundaries (it costs build time) and objects made only to run one action. Its layered crates with a few named "API boundaries", with direction left to Cargo, are the closest match to our tree.
4. RyoQL, rules as a query language over relations, is the most novel part. None of the three has one. The Rust prior art sits elsewhere: datafrog (used by Polonius, the Rust borrow checker), ascent, crepe, and GritQL in Biome.
5. My recommendation is to keep the design, with four small changes: mark which crates are API boundaries, add cold build time to the gate, gate `project`'s peak memory, and price the dictionary layers when tables cross workers (all listed below).

## Element by element

R = Ruff, RA = rust-analyzer, O = Oxc. Verdicts: TRIED means two or more do it, PARTLY means one does it or all do part of it, OURS means none do.

| # | Element | Ruff | rust-analyzer | Oxc | Verdict |
|---|---|---|---|---|---|
| 1 | Many small crates, one concept each (ours: 29 crates = 7 domain + 3 application + 5 outbound + 9 languages + 3 inbound + 2 edges) | 55 packages, all flat under `crates/`, grouped by name prefix (`ruff_*`, `ruff_python_*`, `ty_*`) ([CONTRIBUTING.md:146](https://github.com/astral-sh/ruff/blob/3b60cb5f7c63/CONTRIBUTING.md#L146)). Some are tiny (`ruff_index` is 566 lines), but all the rules sit in one crate (`ruff_linter`, 202,877 lines) | 49 packages: 38 flat under `crates/`, 9 published libraries under `lib/` (`la-arena`, `text-size`, `smol_str`, ...). Also a catch-all `stdx` | 71 packages: 46 flat under `crates/`, plus `apps/`, `napi/` and `tasks/`. `oxc_str` is 4,095 lines; `oxc_linter` is 481,799 lines with every rule | TRIED for many crates. All three split by boundary and build time, not one concept each, and keep the rules in one big crate |
| 2 | Layer folders with one-way imports, enforced by Cargo | None. Flat folders, no stated layers | The crates are layered `parser`/`syntax` → `base-db` → `hir-*` → `hir` → `ide-*` → `ide` → `rust-analyzer`, documented as "Architecture Invariants" and "API Boundary" ([architecture.md:123](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/docs/book/src/contributing/architecture.md#L123), [:171](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/docs/book/src/contributing/architecture.md#L171), [:182](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/docs/book/src/contributing/architecture.md#L182), [:205](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/docs/book/src/contributing/architecture.md#L205)). Only Cargo enforces direction; `xtask/src/tidy.rs` has no dependency check. The folders stay flat | None. Flat folders | PARTLY. Layered crates and Cargo as the enforcer are TRIED (RA). Named layer folders and a second checker (Tastemaker) are OURS |
| 3 | nu-hex folders `src/{domain,application,outbound,inbound}` in every crate | None. Modules follow features and mechanisms (`checkers/`, `rules/`, `fix/`) | None. `crates/` holds no `domain`, `application`, `outbound`, `inbound`, `ports` or `adapters` folder | None (same search) | OURS |
| 4 | A trait per use case (`ScanUseCase`) and per dependency (`...Port`), single implementation included | No trait in all of `crates/` is named `*UseCase` or `*Port`. Traits for dependencies do exist: in ty, each crate states what it needs as a salsa `Db` trait ([ruff_db/src/lib.rs:77](https://github.com/astral-sh/ruff/blob/3b60cb5f7c63/crates/ruff_db/src/lib.rs#L77), [ty_python_semantic/src/db.rs:10](https://github.com/astral-sh/ruff/blob/3b60cb5f7c63/crates/ty_python_semantic/src/db.rs#L10)), and one top-level db implements them all | The same pattern through salsa database traits: `HirDatabase: SourceDatabase` ([hir-ty/src/db.rs:45](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/crates/hir-ty/src/db.rs#L45)). The style guide says "Avoid creating 'doer' objects ... `ThingDoer::new(arg1, arg2).do()`" ([style.md:350](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/docs/book/src/contributing/style.md#L350)) | No such traits. `Rule` is one trait over all rules, dispatched through an enum; the formatter has `FormatContext`/`Format` traits | PARTLY. A trait in the consuming crate for a dependency is TRIED (R/ty, RA, as db traits). A trait per use case is OURS |
| 5 | Generics over a store type (`S: Tables`, was `TablePort`) on hot paths, not `dyn` | ty passes `db: &dyn Db` (3,365 places in `ty_python_semantic`); the linter uses concrete types | Passes `&dyn HirDatabase` (73 places in `hir-ty`). The style guide says "Avoid making a lot of code type parametric, *especially* on the boundaries between crates" because of build time ([style.md:591](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/docs/book/src/contributing/style.md#L591)) | Static dispatch through concrete types: one `Allocator` type, and rules as `enum RuleEnum` ([rules_enum.rs:909](https://github.com/oxc-project/oxc/blob/bac203189f79/crates/oxc_linter/src/generated/rules_enum.rs#L909)), never a backend type parameter | OURS. Static dispatch on hot paths is TRIED; reaching it through a store type parameter is ours, and RA advises against it |
| 6 | Memory pool per worker or per file | Per-file `typed_arena::Arena` ([checkers/ast/mod.rs:3572](https://github.com/astral-sh/ruff/blob/3b60cb5f7c63/crates/ruff_linter/src/checkers/ast/mod.rs#L3572)). Bindings and scopes live in an `IndexVec` arena ([binding.rs:465](https://github.com/astral-sh/ruff/blob/3b60cb5f7c63/crates/ruff_python_semantic/src/binding.rs#L465)) | `la-arena` `Arena<T>` with `Idx<T>` ([lib.rs:253](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/lib/la-arena/src/lib.rs#L253)) holds a body's expressions ([expr_store.rs:115](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/crates/hir-def/src/expr_store.rs#L115)) | A bump `Allocator` per file, from an `AllocatorPool` sized by thread count and reset when given back ([pool/mod.rs:19](https://github.com/oxc-project/oxc/blob/bac203189f79/crates/oxc_allocator/src/pool/mod.rs#L19), [runtime.rs:386](https://github.com/oxc-project/oxc/blob/bac203189f79/crates/oxc_linter/src/service/runtime.rs#L386)) | TRIED. Oxc's pool is the closest to ours; the per-worker fair share is our addition |
| 7 | A run-wide text dictionary, frozen and shared across workers, plus a layer per worker | No interner. `Name` is a small inline string, reference-counted when long ([name.rs:27](https://github.com/astral-sh/ruff/blob/3b60cb5f7c63/crates/ruff_python_ast/src/name.rs#L27)). ty interns through salsa | `Symbol`: one global `DashMap` interner ([intern/src/symbol.rs:133](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/crates/intern/src/symbol.rs#L133)), pre-filled with fixed symbols ([symbols.rs:91](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/crates/intern/src/symbol/symbols.rs#L91)). The map locks; there are no layers | No interner (the old `Atom` is gone). `Ident` is an arena string with its hash precomputed ([oxc_str/src/ident.rs:130](https://github.com/oxc-project/oxc/blob/bac203189f79/crates/oxc_str/src/ident.rs#L130)) | PARTLY. Global interning is TRIED in RA. Frozen plus per-worker layers is ours |
| 8 | A separate cross-file phase after the per-file work | The linter works per file only ([commands/check.rs:82](https://github.com/astral-sh/ruff/blob/3b60cb5f7c63/crates/ruff/src/commands/check.rs#L82)). ty computes on demand through a salsa db, with no phase | salsa computes on demand and incrementally ([architecture.md:138](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/docs/book/src/contributing/architecture.md#L138)), with no phase | Each file yields a `ModuleRecord` into a module graph. Linting runs per group once that group's dependencies are done, overlapping with parsing to bound memory ([runtime.rs:557](https://github.com/oxc-project/oxc/blob/bac203189f79/crates/oxc_linter/src/service/runtime.rs#L557)) | PARTLY. Per-file summaries that cross files are TRIED in Oxc; a strict phase after all files is ours |
| 9 | A cache kept between runs | `ruff/src/cache.rs`: opened once per package at the start ([:138](https://github.com/astral-sh/ruff/blob/3b60cb5f7c63/crates/ruff/src/cache.rs#L138)) and persisted at the end ([:201](https://github.com/astral-sh/ruff/blob/3b60cb5f7c63/crates/ruff/src/cache.rs#L201)). The key is mtime plus permissions plus settings, under a version folder. Hashing lives in the `ruff_cache` crate | No cache on disk; salsa state lives in memory only | None in oxlint | PARTLY. Ruff only, and it has the same shape as ours |
| 10 | The language behind a contract, so nine languages plug in | Python only. The `ruff_formatter` IR is "language agnostic" ([CONTRIBUTING.md:155](https://github.com/astral-sh/ruff/blob/3b60cb5f7c63/CONTRIBUTING.md#L155)) | Rust only | The linter covers JS/TS; Vue, Svelte and Astro are handled by pulling out their `<script>` parts ([partial_loader/mod.rs:20](https://github.com/oxc-project/oxc/blob/bac203189f79/crates/oxc_linter/src/loader/partial_loader/mod.rs#L20)). The formatter is a "language-agnostic" core ([oxc_formatter_core/src/lib.rs:6](https://github.com/oxc-project/oxc/blob/bac203189f79/crates/oxc_formatter_core/src/lib.rs#L6)) with one crate per language (css, json, markdown, toml, yaml, graphql, htmlish) | PARTLY. A core plus one crate per language is TRIED for formatters (O, R). Biome, outside the three, does it for a linter: `biome_analyze` plus 8 `*_analyze` crates over a `Language` trait in `biome_rowan` |
| 11 | A checked-in public API listing per crate (`api.txt`), gated against the build | The config surface `ruff.schema.json` is gated by a test ([generate_json_schema.rs:62](https://github.com/astral-sh/ruff/blob/3b60cb5f7c63/crates/ruff_dev/src/generate_json_schema.rs#L62)) | Only the stable LSP surface is gated, by a hash in `lsp-extensions.md` ([tidy.rs:23](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/xtask/src/tidy.rs#L23)). The `ide` API is "explicitly unstable" | The generated napi `index.d.ts` is checked in and CI fails on `git diff --exit-code` ([ci.yml:304](https://github.com/oxc-project/oxc/blob/bac203189f79/.github/workflows/ci.yml#L304)) | PARTLY. Gating one checked-in generated surface is TRIED (all three). A Rust API listing per crate is OURS, though it is built with the standard `cargo public-api` |
| 12 | No `Option` in public signatures | No ban. 564 of 2,870 single-line `pub fn` mention `Option<` | No ban. 1,267 of 5,304. The style guide does say to put preconditions in types, not `Option` parameters ([style.md:179](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/docs/book/src/contributing/style.md#L179)), and to split a function whose `Option` argument is always a literal `Some`/`None` ([:466](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/docs/book/src/contributing/style.md#L466)) | No ban. 1,373 of 12,291; `clippy::option_if_let_else` is allowed (`Cargo.toml:99`) | PARTLY. RA's reasoning about parameters matches the owner's; none ban `Option` in returns |
| 13 | A query language over relations (Datalog-like) as the rule language | Rules are Rust functions registered in `codes.rs` | Rust code. `ide-ssr` is a structural search-and-replace pattern language, not relational | Rust rules plus ESLint-style JS plugins (`apps/oxlint/src/js_plugins`) | OURS. Outside the three: datafrog (Datalog in Rust; Polonius's `datafrog_opt.rs` uses it), ascent, crepe; GritQL (Rust, pattern-based) for Biome plugins |

## Recommendations for each PARTLY or OURS element

**2. Layer folders. Keep, and adopt RA's boundary marking.** The folders cost nothing at run time and serve the
owner's aim of a repo whose moving parts can be scanned. RA draws only four API boundaries (`syntax`, `hir`, `ide`,
the binary) and lets internal crates change freely ([architecture.md:171](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b/docs/book/src/contributing/architecture.md#L171)).
The change to the sheets: add one line `Boundary: yes|no` under each `summary.md` title. Yes: `table`, `language`,
`lint`, `sdk`, `cache`, `store`; no: the rest. Builders then know which `api.txt` changes need the owner and which
can land with the crate.

**3. nu-hex in every crate. Keep, but leave out every layer a crate lacks.** No prior art does this; it is a bet on
the owner's "modularity is for fast rewrites" and costs navigation, not speed. Appendix A already says "a layer a
crate does not need is left out". The change to the sheets: each crate's `nu-hex-<name>` entry lists only the layers
it has (`table`: `domain` only), so no hollow folders get made.

**4. A trait per use case. Keep.** It is the owner's agreed rule ("ONE thing behind ONE contract"). With static
dispatch it costs no time per call, and the dependency side (`...Port` in the consuming crate) is TRIED as salsa db
traits. RA's real objection is to objects made just to run one action. No sheet change: each `*UseCaseImpl` already
holds only the parts handed in at the edge.

**5. Generics over the store. Keep, and price build time.** The speed is measured: variant C was 0.07% (fastapi) and
0.29% (dagster) faster than today (`domain/table/summary.md`). Only one store exists, so each generic is compiled
once, and RA's worry (build time multiplied per instantiation per crate) is small, but it is unmeasured. The change:
add "cold release build time of `crates/ryo`, no more than 10% above build 139" to the gate in PLAN §7 Verification.

**7. Frozen dictionary plus worker layers. Keep, and price the crossing.** The frozen part is RA's pre-filled fixed
symbols. The worker layer skips the lock RA's `DashMap` takes on every intern. The cost RA never pays is translating
a layer's numbers when a table crosses workers. The change: make `domain/table` decision 4 ("price `lend` before the
build") include the cost of translating dictionary numbers on `pack`/`lend`.

**8. A separate cross-file phase. Keep.** salsa answers the IDE's question, re-checking after each keystroke, which a
batch linter does not ask. Oxc shows that per-file summaries joined afterwards work at speed. Its one lesson is
memory: it overlaps groups so the files resident at once stay bounded. The change: the `application/project` gate
row adds peak memory on dagster and Django, held to build 139's figures.

**9. Kept cache. Keep; Ruff is the template.** Same shape: read once per package at the start, written once at the
end, a version folder so another build reads empty. No sheet change. At the build, compare our key fields with
Ruff's `FileCacheKey` (mtime, permissions, settings hash).

**10. The language behind a contract. Keep.** Nine languages are the product's reason to exist. Oxc's formatter core
and Biome's linter show that the tried split is a core plus one crate per language, depending only on the contract.
That is ours already (`languages` import only `outbound/language`). No sheet change.

**11. `api.txt` per crate. Keep.** It is built with `cargo public-api`, the standard tool already gating the SDK
(`crates/ryo/tastemaker.toml:95` on the perf tip). During the rip-and-replace it lets a machine check that a builder
matched the sheet. RA's lesson ("when designing API which could become a stability boundary, don't wait for the
first users until you stabilize it", architecture.md:346) argues for gating early. No change beyond the boundary line in 2.

**12. No `Option`. Keep.** It goes further than any of the three, but RA's style guide argues it for the same reason
the owner gave: the caller's two cases become two functions, or a type stating the precondition. Named enums such as
`TextLookup::{Found, Missing}` cost nothing at run time. The drafted listings have no `Option<` left on a public
line. One caller is still to update: `programs`' `reads`/`input` take `Option<LanguageNumber>`.

**13. RyoQL. Keep; this is the design's own risk.** It is the product's difference, and none of the three can vouch
for it. Datalog over code facts is proven outside Rust (CodeQL; Soufflé-based analyses), and in Rust only at
library scale (datafrog in Polonius, ascent, crepe). Every speed guarantee here rests on our own planner and
operators. The benchmarks against Ruff, Oxlint and Clippy are the evidence that matters. No sheet change.

Not checked: Biome beyond its crate list and the `Language` trait's line; whether any of the three gates a per-crate
Rust API in a private CI; datafrog, ascent, crepe and GritQL beyond their repository descriptions and Polonius's
import line.
