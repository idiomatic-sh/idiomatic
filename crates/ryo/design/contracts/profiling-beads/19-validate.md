# ryo-fmx3.1.13.23.4.166.19: inbound/validate

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]

OWNS: the verdict on one RyoQL query: it takes one query and says whether it is valid against ryo's relations, the host's relations and the linked languages' kinds, and when it is, what the query uses (relations, operators, plan steps).
INJECTED TODAY (inbound/validate/api.txt as of 29 Nov 04:07):
- `ValidateUseCaseImpl::new(ValidatePorts) -> Self` (api.txt:59). `ValidatePorts` (api.txt:62) holds `{ check: Arc<dyn ryo_validate::CheckPort>, judge: Arc<dyn ryo_validate::JudgePort>, language: Arc<dyn ryo_language::LanguagePort> }`.
- Adapter factories: `outbound::check::factory::ryoql<C: ryo_ryoql::Check>(C) -> impl CheckPort` (api.txt:63) and `outbound::judge::factory::plan<L: ryo_plan::Lower>(L) -> impl JudgePort` (api.txt:64).
- The use case struct is not generic today (api.txt:58).

## Parts (one row each; every candidate considered, including the ones that stay private)
| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| the `validate` call | crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:41 | query | point | `validate.validate` (`ValidatePoint::Validate`) | - | - |
| ask the linked languages' kinds (`LanguagePort::kind_vocabularies`) | crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51 | query | point | `validate.validate.kinds` (`ValidatePoint::Kinds`) | - | - |
| check the text (`CheckPort::check`, ryoql's parse and check) | crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:50 (`typecheck_kinds`, split into check and judge) | query | point | `validate.validate.check` (`ValidatePoint::Check`) | - | L6 |
| judge the plan (`JudgePort::judge`, plan's typed checks and steps) | crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:50 | query | point | `validate.validate.judge` (`ValidatePoint::Judge`) | out: steps (`StepCount` as `RowsOut`) | L5 |
| locate an unknown kind (`CheckPort::locate`) | crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:53 (the `UnknownKind` origin) | refused query | point | `validate.validate.locate` (`ValidatePoint::Locate`) | - | - |
| the check adapter over ryoql | crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:20 (the `typecheck` field) | query | inject (swappable) | `ryo_validate::CheckPort` (already injected) | - | L6 |
| the judge adapter over plan | crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:20 | query | inject (swappable) | `ryo_validate::JudgePort` (already injected) | - | L5 |
| the language port | crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:22 | query | inject (swappable) | `ryo_language::LanguagePort` (already injected) | - | - |
| tokens and grammar inside the check | crates/ryo/crates/sdk/src/resources/query/validate/composition.rs:40 (winnow syntax, ryoql's) | per token | none: per-token | ryoql's own (its bead) | - | L6 |

Validate has no loop of its own. Its body is four port calls (crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:50-55).

## Constructors after
```
pub struct ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl<I>  [changed: PROFILING-DI 29 Nov: generic over the kit it keeps; the three ports stay `Arc<dyn ..Port>` (crossed once per query)]
pub struct ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts<I: ryo_measure::Instruments> { pub check: std::sync::Arc<dyn ryo_validate::CheckPort>, pub judge: std::sync::Arc<dyn ryo_validate::JudgePort>, pub language: std::sync::Arc<dyn ryo_language::LanguagePort>, pub instruments: I }  [changed: PROFILING-DI 29 Nov: + `instruments: I`]
pub fn ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::new(ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts<I>) -> Self where I: ryo_measure::Instruments  [changed: PROFILING-DI 29 Nov: was `new(ValidatePorts) -> Self`; the kit arrives in the ports and is kept]
impl<I: ryo_measure::Instruments> ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase for ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl<I>  [changed: PROFILING-DI 29 Nov: was the impl for the non-generic struct; enters `ValidatePoint::Validate`, and inside it Kinds, Check, Judge and (on a refusal) Locate]
impl<I> core::fmt::Debug for ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl<I>  [changed: PROFILING-DI 29 Nov: no bound (`finish_non_exhaustive`)]
```
`ryoql(C)` and `plan(L)` do not change. Ryoql's `CheckService` and plan's `LowerService` carry their own kit through their own `new` (their beads), so validate only measures the crossing.

## Traits added
None.

## Composition (the edge)
```rust
// SDK `query::validate`, the SDK's `SdkRefusal`, the command line's `query validate`; `ActiveInstruments` is the edge's alias (bead .20/.21)
let validate = ValidateUseCaseImpl::new(ValidatePorts {
    check: Arc::new(ryoql(CheckService::<SdkCheck>::new(SyntaxService::new(OperatorCatalogService::new(), instruments.clone()), CatalogService::default(), instruments.clone()))),
    judge: Arc::new(plan(LowerService::<SdkLower>::new(CompareService::new(), CatalogService::default(), OperatorCatalogService::new(), instruments.clone()))),
    language: Arc::new(linked(languages.clone())),
    instruments: instruments.clone(),
});
// product and gate: instruments = ryo_measure::Kit::all_off()           (ActiveInstruments = ryo_measure::AllOff)
// *_metered images: instruments = profile_tools::instruments::factory::metered()   (ActiveInstruments = profile_tools::instruments::types::MeteredKit)
```
How ryoql's and plan's services take the kit is written as I expect their beads to write it (the last argument of `new`). See "Not checked".

## Points (the crate's point type, api.txt form)
```
pub enum ryo_validate::inbound::use_cases::validate::types::ValidatePoint  [new: PROFILING-DI 29 Nov: validate's typed points]
pub enum ryo_validate::inbound::use_cases::validate::types::ValidatePoint::Validate  [new: PROFILING-DI 29 Nov: "validate.validate"]
pub enum ryo_validate::inbound::use_cases::validate::types::ValidatePoint::Kinds  [new: PROFILING-DI 29 Nov: "validate.validate.kinds"]
pub enum ryo_validate::inbound::use_cases::validate::types::ValidatePoint::Check  [new: PROFILING-DI 29 Nov: "validate.validate.check"]
pub enum ryo_validate::inbound::use_cases::validate::types::ValidatePoint::Judge  [new: PROFILING-DI 29 Nov: "validate.validate.judge"]
pub enum ryo_validate::inbound::use_cases::validate::types::ValidatePoint::Locate  [new: PROFILING-DI 29 Nov: "validate.validate.locate"]
impl core::convert::From<ryo_validate::inbound::use_cases::validate::types::ValidatePoint> for ryo_measure::PointName  [new: PROFILING-DI 29 Nov: a const match]
impl core::clone::Clone, core::marker::Copy, core::fmt::Debug, core::cmp::PartialEq, core::cmp::Eq for ryo_validate::inbound::use_cases::validate::types::ValidatePoint  [new: PROFILING-DI 29 Nov: derived]
```
Outcomes at `validate.validate`: `refused`, `uncompilable` and `unknown_kind` (the three `ValidateError` variants), and `valid`.

## Landing-gate lines
None. Validate has no per-step seam: every point is crossed once per query. Its G1 line holds as drafted in the brief: `ryo_validate::` at +0.2% instructions or less against build 139's core validate functions, with AllOff.

## Removed profiling code
None in the current pages: validate's api.txt, sheet and brief carry no `Profile`, ledger, metered attribute, `Timed` wrapper or Env Profile slot. Design A had planned `#[metered]` on `ValidateUseCase`, `CheckPort` and `JudgePort` (profiling.md 6.2, row inbound/validate), and `Timed` impls for the same three traits (edges/measure/api.txt, the three `ryo_validate` impl lines). Neither is built.

## Done when
- `grep -c 'pub instruments: I' inbound/validate/api.txt` prints 1. `grep -cE 'ValidatePoint::[A-Za-z]+  \[new' inbound/validate/api.txt` prints 5. The COUNT header is restated: 11 public items become 12 (+`ValidatePoint`), and the lines are recounted.
- `cargo tree -p idiomatic-sh-ryo-validate -e normal,dev | grep -c idiomatic-sh-profile-tools` prints 0.
- `cargo test -p idiomatic-sh-ryo-validate validate_enters_every_point`. It runs over fixture ports with `RecordingKit`: one valid query (Validate, Kinds, Check, Judge) and one query with an unknown kind (adds Locate). `reports_every_point` passes for the five points.
- The tests drafted for validate (its brief's 16 rows) pass, with `Kit::all_off()` in every fixture composition. The SDK oracle `validate_contract` (31 answers) and the command line's 45 frozen answers are unchanged.
- `tm check` over `crates/ryo/crates/inbound/idiomatic-sh-ryo-validate` reports 0 violations of three rules:
  - `service-takes-instruments`: the use case takes `I` through `new` in `ValidatePorts`. Validate has no `<Concept>Service`.
  - `instruments-composed-at-edge`.
  - `no-local-timing`.

## Not checked
- What ryoql's `CheckService`, `SyntaxService` and plan's `LowerService` constructors look like after their beads. I wrote the kit as their last `new` argument, but their beads may route it through `CheckEnv`/`LowerEnv` (an associated type), as I did for lint's `LintEnv`.
- Whether the `Kinds` point is worth its line. It is one `LanguagePort` call per query; it is kept because the language port is a `dyn` boundary whose cost is otherwise invisible.
