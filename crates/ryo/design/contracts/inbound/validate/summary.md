# validate: one page

**What it does.** Takes one RyoQL query and says whether it is valid against ryo's relations, the host's relations
and the linked languages' kinds; when it is, it reports what the query uses (relations, operators, plan steps).

**Where that code is today.** In core, `inbound/use_cases/validate/`: 119 lines without tests, one function that hands
everything to the query language's `typecheck_kinds`. Its tests (3 tests over 24 cases, 5 scenarios) were deleted on
27 Nov; only the SDK's oracle test (31 recorded answers) is left. The report type sits in `values`. The new crate keeps
the same call and composes the query language's check and the plan's judgement, lowering nothing itself.



**How it is measured.** Its services take the measuring kit through `new` (`ValidateUseCaseImpl::new`) and call it at 5 named points (`validate.validate`, `validate.validate.kinds`, `validate.validate.check`, `validate.validate.judge`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (3). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API


Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// What the crate offers. The SDK's `query::validate`, the command line's `query validate` and the
// SDK's wording of a refused lint rule call it.
pub trait ValidateUseCase: Send + Sync {
    /// Once per query: valid, with what it uses, or refused, with why and where.
    fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;
}
// What goes in.
pub struct ValidateRequest { observations: Vec<BoundObservationInput>, text: RyoQlQuery, hosted: Vec<HostedRelation> }
// What comes out.
pub struct ValidateReport { relations: Vec<RelationName>, operators: Vec<OperatorName>, steps: StepCount }
pub enum ValidateError {
    Refused { error: RefusedQuery },                              // the text or its types are wrong
    Uncompilable { error: RefusedQuery },                         // valid text the plan cannot run
    UnknownKind { reason: RefusalMessage, origin: Attribution },          // a kind no linked language has, and where
}
// Where an unknown kind is written (ryoql's type, the one every refusal uses).
pub enum Attribution { Located(QueryOrigin), Unlocated }
```

### PORTS

```rust
pub trait CheckPort { fn check(..) -> Result<CheckedQuery, CheckError>; fn locate(..) -> Attribution; }   // adapter: ryoql
pub trait JudgePort { fn judge(..) -> Result<JudgedQuery, PlanError>; }                                     // adapter: plan
```

### FACTORIES (not a contract)

```rust
// How an edge builds it, once: the query check (ryoql), the plan's judge (plan) and the language port.
// TM 28 Nov: two ports of this crate, each with one adapter, and the language port; PROFILING 29 Nov: one type parameter,
// the edge's measuring kit `I: Instruments` (`ryo_measure::InstrumentsOff` in the product). [changed: RECHECK 29 Nov: J3: the kit added]  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)]   // [changed: SIMPLER 29 Nov: owner "simplify it"]
impl<I: Instruments> ValidateUseCaseImpl<I> { pub fn new(ports: ValidatePorts<I>) -> Self; }
pub struct ValidatePorts<I> { check: Arc<dyn CheckPort>, judge: Arc<dyn JudgePort>, language: Arc<dyn LanguagePort>, instruments: I }
// The crate's measuring points, each with its stable name (`validate.validate.check` ..).
pub enum ValidatePoint { Validate, Kinds, Check, Judge, Locate }
// Added by the surface pass (bead .115): in api.txt, not shown on this page before.
pub fn check::factory::ryoql<C: ryo_ryoql::Check + 'static>(C) -> impl CheckPort;
pub fn judge::factory::plan<L: ryo_plan::Lower + 'static>(L) -> impl JudgePort;
```

No type parameter but the kit [changed: RECHECK 29 Nov: J3]: the service holds the three ports as `Arc<dyn ..>`, each crossed once per query, so a `dyn` call
costs nothing measurable (PATTERN.md section 7, form C). [changed: REVIEW 29 Nov: J3: was "The three type parameters
are fixed at build time", the generic form TM 28 Nov replaced]

## The contract: what it promises

1. **One query in, one verdict out.** There is no other entry and no state kept between calls.
2. **One path.** Validate checks the text with ryoql and asks plan to judge it; it has no rule of its own, so it can
   never disagree with what the engine runs.
3. **The step count is the count of the plan that actually runs**, not a separate estimate.
4. **An unknown kind is refused where it is written:** `Located` when the word is compared in exactly one place in a
   module, `Unlocated` (shown over the whole text) when it is written nowhere, more than once, or in the root.
5. **Each refusal has its own variant:** a bad text is `Refused`, a plan that cannot be built is `Uncompilable` (over
   the whole text), a missing kind is `UnknownKind`.
6. **The languages are asked for their kinds once per call**; with no language linked, kinds are not checked.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `validate` may depend on exactly 6 crates (`relations`, `operators`, `ryoql`, `plan`, `language`, and `measure`, the kit) [changed: RECHECK 29 Nov: J3: was 5]; any other import fails to build. No application crate, no other inbound crate, no table type. `Send`/`Sync` are checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-validate` and `nu-hex-validate` (inside: `inbound` → `application` → `domain`/`outbound`, never back). | pre-commit and CI |
| Contract tests in the crate | Main's 3 tests (24 cases) and 2 scenario outlines (5 cases) restated over fakes of the check port, the judge port and the language; new cases for a plan refusal (`Uncompilable`) and a typed-check refusal (`Refused`). Main's 17 operator-example cases need the real check and plan, so they run in the SDK's test. The oracle (31 cases) reads benchmark packs, so it is restated in the benchmark tool. [changed: REVIEW 29 Nov: J3, I3: was "a query with observations whose check stopped early" (that route is gone) and "the oracle restated beside the SDK" (LEAK 29 Nov moved it)] | `cargo test` |
| The gate against build 139 | The validate oracle (in the benchmark tool, `tools/benchmark/tests/validate_contract.rs`): all 31 recorded answers equal in kind, message, span and origin, row for row, checked by its generator. Same findings on all twelve workloads. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Validate keeps the language port for its one call. Settled by the review: **keep it** (main's shape).
2. `Uncompilable` is in the type and handled by the SDK and the command line, but nothing builds it today (a plan
   refusal comes out as `Refused` at byte 0). **Build it again from the plan's refusals**, with the whole text as its
   place, plus a new oracle case. The other way: delete the variant from three crates and keep today's bytes.
   Accepted 29 Nov (owner: accept all picks for now): `Uncompilable` is built again from the plan's refusals, with the whole text as its place, plus a new oracle case.
3. A refused rule's wording during lint. Settled: **the SDK edge asks validate**; lint does not import validate.
4. The report's operator words (`join`). Settled by the review: **operators keeps `Join` as a written name with no kernel**, so the report keeps its bytes.
5. The SDK has its own copy of validate's types and 318 lines translating one into the other. Re-exporting this
   crate's types changes how 29 of the 31 oracle refusals print (for example `Invalid { span, message }` becomes
   `Refused { error: RefusedQuery { kind: Invalid, .. } }`). **Re-export, and prove each old answer equal in meaning
   (kind, message, span, origin) by the oracle's generator**, rather than keep a second family of error types.
   Accepted 29 Nov (owner: accept all picks for now): the SDK re-exports this crate's types; each old answer is proved equal in meaning (kind, message, span, origin) by the oracle's generator.
6. Byte identity of `ryo::query::validate` once the SDK re-exports this crate's types. **Semantic identity row for row, checked by the generator** (message, span and origin equal).
   Accepted 29 Nov (owner: accept all picks for now): semantic identity row for row, checked by the generator (message, span and origin equal).

Already settled by the reviews: the language port stays; lint's refused rules are worded by the SDK asking validate;
a written `join` stays a reportable operator name.

## Callers to update

Applied 28 Nov (reconcile). sdk: re-exports `ryo::query::Attribution` (the origin's type). At the build: the cli test `outcome/remedy_test.rs:52` writes `origin: Attribution::Unlocated`; the SDK's `Some`/`None` match (`schemas.rs:251-266`) goes.

Applied 28 Nov (domain reconcile): `Check`, `Lower`; `JudgePort::judge -> JudgedQuery`; the `Deferred` route, planted bug and row go; `PlanError::Refused` answers `Refused`.

**Full detail for a builder:** `sheet.md` (415 lines) and `api.txt` (78 lines). [REVIEW 29 Nov: J3: was 366 and 54] You don't need them to decide.
