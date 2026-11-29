# ryo-fmx3.1.13.23.4.166.6: domain/ryoql

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: Reads RyoQL, the language rules are written in: turns query text into a checked program, or a refusal a person can read with its place in the text, running the front checks (syntax, names, links, declarations, parameter types) (summary.md).
INJECTED TODAY:
- `SyntaxService` takes operators' catalog: `pub fn ryo_ryoql::syntax::service::SyntaxService::new(E::Operators) -> Self where E: ryo_ryoql::syntax::service::SyntaxEnv` (api.txt:253; `SyntaxEnv::Operators: ryo_operators::OperatorCatalog + Send + Sync`, api.txt:262).
- `ParseService` takes the syntax: `pub fn ryo_ryoql::parse::service::ParseService::new(S) -> Self` (api.txt:256; `impl<S: ryo_ryoql::Syntax> ryo_ryoql::Parse for ParseService<S>`).
- `CheckService` takes the syntax and relations' catalog: `pub fn ryo_ryoql::check::service::CheckService::new(E::Syntax, E::Catalog) -> Self where E: ryo_ryoql::check::service::CheckEnv` (api.txt:259; `CheckEnv::Syntax: ryo_ryoql::Syntax`, `CheckEnv::Catalog: ryo_relations::Catalog + Send + Sync`, api.txt:264-265).
- No profiling collaborator. Build 139 has no ledger site in this crate's code: its parse ran in the executor (X/lower.rs:26), and the ledger never named it.

## Parts (one row each; every candidate considered, including the ones that stay private)
X = `crates/ryo/crates/executor/src`, Q = `crates/ryo/crates/query_language/src`.

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| The parser (the winnow adapter behind `Syntax`) | Q/outbound/syntax/adapters/winnow/adapter.rs:79; built per call by `winnow()` at X/lower.rs:27 and X/check_session/query.rs:87 | rule text, module text, query | inject (swappable): already injected (`ParseService::new(S)`, `CheckEnv::Syntax`); the change is only that nothing builds `winnow()` privately | `ryo_ryoql::syntax::interface::Syntax` (existing, api.txt:245) | - | L6 |
| `Parse::modules`: a module catalog's fragments | X/check_session/query.rs:83 (`parse_modules`), called once per catalog at X/check_session.rs:330 | module catalog per call | point | `ryoql.parse.modules` | in: module texts; out: fragments read | L6 |
| `Parse::rules`: a pack's rule texts, in order | X/lower.rs:26 (`parsed`) | pack per call | point | `ryoql.parse.rules` | in: rule texts; out: rule programs (parsed or unread) | L6, L3 |
| `Syntax::read`: one rule text | Q/outbound/syntax/adapters/winnow/adapter.rs:79 (called at X/lower.rs:45) | rule text | point (in `SyntaxService`) | `ryoql.syntax.read` | none (0, 0) | L6 |
| `Syntax::read_fragment`: one module text | Q/outbound/syntax/adapters/winnow/adapter.rs:99 (called at X/check_session/query.rs:91) | module text | point (in `SyntaxService`) | `ryoql.syntax.fragment` | none (0, 0) | L6 |
| `Syntax::read_bundle`: a query with its modules (validate, `query run`) | Q/outbound/syntax/adapters/winnow/adapter.rs:85 (called at Q/inbound/use_cases/typecheck/use_case.rs:69) | query | point (in `SyntaxService`) | `ryoql.syntax.bundle` | none (0, 0) | L6 |
| `Syntax::read_root`: a query's root only (`check_parsed`) | Q/outbound/syntax/adapters/winnow/adapter.rs:127 | query | point (in `SyntaxService`) | `ryoql.syntax.root` | none (0, 0) | L6 |
| Grammar productions (lines, steps, expressions) | Q/outbound/syntax/adapters/winnow/adapter.rs:451 (`line`), :597 (`expression`) | token | none: per-token | - | - | L6 |
| Operator word lookup while parsing (`OperatorCatalog::find`) | Q/domain/syntax/constants.rs:66 (`operator_named`) | token | none: per-token | - | - | L6 |
| `Check::check`: the front checks of one query | Q/inbound/use_cases/typecheck/use_case.rs:64 (`checked`), :176 (`check`) | query | point | `ryoql.check` | none (0, 0) | - |
| `Check::check_parsed`: the root checked against modules parsed once | Q/inbound/use_cases/typecheck/use_case.rs:64 (the same `checked`, which reads the bundle again at :69) | query | point | `ryoql.check.parsed` | none (0, 0) | - |
| Link (imports, fragments, observations) | Q/inbound/use_cases/typecheck/use_case.rs:84 (`link_with_observations`) | query | point (phase inside `check`) | `ryoql.check.link` | none (0, 0) | - |
| Declared inputs of observations | Q/inbound/use_cases/typecheck/use_case.rs:105 (`validate_inputs`) | query | point (phase inside `check`) | `ryoql.check.inputs` | none (0, 0) | - |
| Validation (names, relations, parameter types) | Q/inbound/use_cases/typecheck/use_case.rs:118 (`validate_with_observations`) | query | point (phase inside `check`) | `ryoql.check.validate` | none (0, 0) | - |
| `Check::locate`: a refused kind word's place | Q/domain/kind_check/location.rs:34 (`located`) | refusal | point | `ryoql.check.locate` | none (0, 0) | - |

## Constructors after
```
pub struct ryo_ryoql::syntax::service::SyntaxService<E>  [unchanged line: the instruments are one more member of the environment]
pub fn ryo_ryoql::syntax::service::SyntaxService::new(E::Operators, E::Instruments) -> Self where E: ryo_ryoql::syntax::service::SyntaxEnv  [changed: PROFILING-DI 29 Nov: was `new(E::Operators)`; the parser enters `ryoql.syntax.read`, `.fragment`, `.bundle`, `.root`]
pub type ryo_ryoql::syntax::service::SyntaxEnv::Instruments: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov]
pub struct ryo_ryoql::parse::service::ParseService<S, I>  [changed: PROFILING-DI 29 Nov: was `ParseService<S>`; no bound on the struct (form A)]
pub fn ryo_ryoql::parse::service::ParseService::new(S, I) -> Self  [changed: PROFILING-DI 29 Nov: was `new(S)`; enters `ryoql.parse.modules`, `ryoql.parse.rules`]
impl<S: ryo_ryoql::Syntax, I: ryo_measure::Instruments> ryo_ryoql::Parse for ryo_ryoql::parse::service::ParseService<S, I>  [changed: PROFILING-DI 29 Nov: was `impl<S: Syntax> Parse for ParseService<S>`]
pub fn ryo_ryoql::check::service::CheckService::new(E::Syntax, E::Catalog, E::Instruments) -> Self where E: ryo_ryoql::check::service::CheckEnv  [changed: PROFILING-DI 29 Nov: was `new(E::Syntax, E::Catalog)`; enters `ryoql.check`, `.parsed`, `.link`, `.inputs`, `.validate`, `.locate`]
pub type ryo_ryoql::check::service::CheckEnv::Instruments: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov]
```

## Traits added
None. The one swappable part, `Syntax`, is already a trait (api.txt:245) and already injected.

## Composition (the edge)
```rust
// product and gate images (sdk, cli; validate's composition too): every slot Off
let tools = ryo_measure::Kit::all_off();                                   // ryo_measure::AllOff
struct SyntaxParts; impl ryo_ryoql::syntax::service::SyntaxEnv for SyntaxParts {
    type Operators = ryo_operators::OperatorCatalogService<ryo_measure::AllOff>; type Instruments = ryo_measure::AllOff; }
struct CheckParts; impl ryo_ryoql::check::service::CheckEnv for CheckParts {
    type Syntax = ryo_ryoql::SyntaxService<SyntaxParts>; type Catalog = ryo_relations::CatalogService<ryo_measure::AllOff>; type Instruments = ryo_measure::AllOff; }
let syntax = ryo_ryoql::SyntaxService::<SyntaxParts>::new(operator_catalog.clone(), tools.clone());
let parse = ryo_ryoql::ParseService::new(syntax.clone(), tools.clone());
let check = ryo_ryoql::CheckService::<CheckParts>::new(syntax, relation_catalog.clone(), tools.clone());

// *_metered images: the same lines, with the environments' `Instruments` the real kit's type and
let tools = ryo_measure::Kit::all_off()
    .with_clock(profile_tools::clock::ThreadClock::new())
    .with_allocations(profile_tools::allocations::CountedAllocations::new())
    .with_counts(profile_tools::counts::RowCounts::new());
```

## Points (the crate's point type, api.txt form)
```
pub enum ryo_ryoql::parse::types::RyoqlPoint  [new: PROFILING-DI 29 Nov: every point this crate's services enter; `Copy`]
pub enum ryo_ryoql::parse::types::RyoqlPoint::ParseModules  [new: "ryoql.parse.modules"]
pub enum ryo_ryoql::parse::types::RyoqlPoint::ParseRules  [new: "ryoql.parse.rules"]
pub enum ryo_ryoql::parse::types::RyoqlPoint::SyntaxRead  [new: "ryoql.syntax.read"]
pub enum ryo_ryoql::parse::types::RyoqlPoint::SyntaxFragment  [new: "ryoql.syntax.fragment"]
pub enum ryo_ryoql::parse::types::RyoqlPoint::SyntaxBundle  [new: "ryoql.syntax.bundle"]
pub enum ryo_ryoql::parse::types::RyoqlPoint::SyntaxRoot  [new: "ryoql.syntax.root"]
pub enum ryo_ryoql::parse::types::RyoqlPoint::Check  [new: "ryoql.check"]
pub enum ryo_ryoql::parse::types::RyoqlPoint::CheckParsed  [new: "ryoql.check.parsed"]
pub enum ryo_ryoql::parse::types::RyoqlPoint::CheckLink  [new: "ryoql.check.link"]
pub enum ryo_ryoql::parse::types::RyoqlPoint::CheckInputs  [new: "ryoql.check.inputs"]
pub enum ryo_ryoql::parse::types::RyoqlPoint::CheckValidate  [new: "ryoql.check.validate"]
pub enum ryo_ryoql::parse::types::RyoqlPoint::Locate  [new: "ryoql.check.locate"]
impl ryo_measure::Point for ryo_ryoql::parse::types::RyoqlPoint  [new: the stable names above]
```

## Landing-gate lines
None: no new seam or point is crossed per step. Every ryoql point is crossed per call, per pack, per rule text, per module text or per query. Start-up is guarded instead: the zero-file start-up cells (`startup_wall`, `startup_cpu`) hold at build 139 or better beyond the noise floor, with AllOff.

## Removed profiling code
None in this crate's pages: summary.md, sheet.md, api.txt, brief.md, moves.tsv and tests.tsv name no `Profile`, ledger, metered attribute, `Timed` wrapper or Env profile slot. `edges/measure/api.txt` (design A) lists `impl Parse for Timed<Inner>` and `impl Syntax for Timed<Inner>`. They go with that listing; this crate gains nothing in their place but the `I` above.

## Done when
- api.txt carries every line under "Constructors after" and "Points", tagged `[changed|new: PROFILING-DI 29 Nov ..]`, and the listing check passes.
- No `winnow()` factory call outside the edges' composition: `rg -n 'winnow\(\)' crates/ryo/crates/domain` finds nothing (the parser is injected, never built inside a service).
- Tastemaker holds this crate with: `service-takes-instruments` (SyntaxService, ParseService and CheckService each take an `ryo_measure::Instruments` value in `new`), `instruments-composed-at-edge` (no real tool type and no `profile_tools` dependency in this crate), and `no-local-timing` (no clock, allocator counter, span or profiler call in this crate). Gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and release `ryo`.
- Contract tests (tests.tsv rows): with ryo_measure's recording fixture, `Parse::rules` over three rule texts enters `ryoql.parse.rules` once with rows in 3 and out 3, and `ryoql.syntax.read` three times. `Check::check` enters `ryoql.check`, `.link`, `.inputs` and `.validate` in that order, and every enter is left, including on a refusal.
- On a `vec_metered` start-up run (zero files), METER lines name `ryoql.parse.rules` and `ryoql.syntax.read` with calls equal to the pack's rule count, so L6 (faster parse at start-up) has a baseline.
- `ryo_ryoql` instructions within +0.2% of build 139's mapped functions on fastapi and dagster (`price-root-split.py`, `PRICE_BY_CRATE=1`, AllOff images).

## Not checked
- `Instruments`, `Point`, `Kit`, `AllOff`, the rows arguments and the profile_tools adapter names are assumed from BRIEF.md's AMENDMENT. Their exact paths belong to the measure bead. `CatalogService<AllOff>` assumes the relations bead gives relations' catalog service an `I` too.
- `RyoqlPoint` sits in `parse/types.rs`. The crate has no root `types.rs`, and the parse concept is the one all three services meet in.
- The older lowering that `check` runs today (Q/inbound/use_cases/typecheck/use_case.rs:120) is deleted in this landing (design-ryoql-lowering.md). Its time moves to plan's typing (`plan.typing`, bead .7), not to a ryoql point.
- Whether `SyntaxService` should be the only parser seam, or whether a per-module cache (the one-catalog-per-round read, X/check_session.rs:330) needs its own swappable part, is not decided. Today it is the caller's (programs, lint) concern.
