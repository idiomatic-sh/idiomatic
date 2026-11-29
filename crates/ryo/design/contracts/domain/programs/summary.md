# programs: one page
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132; dataflow.md D16-D19; sheet 5df): the load records each rule's text in the operators' `Profile` ledger (`query`), as build 139 did; named on the listing's CALLS line. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.148; review.md; sheet 5r): the page now says what build 139 does (mechanisms.md M8-M11): rules are lowered once per call, then bound once per worker by a second call, `bind`, which execute makes when a worker opens. `Profile` is handed in at construction. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]

**What it does.** Takes a lint call's rules as text and lowers them once per call (`load`), as build 139 admits them. Then,
once per worker and language, it binds the rules that worker needs and merges them into the worker's own plan (`bind`),
as build 139's visit does before its first file. [changed: REVIEW 29 Nov: was "prepares them once ... and hands every
worker the same frozen, read-only set", the withdrawn picks 2, 3 and 7.]

**Where that code is today.** There is no crate. It is spread over five places in the executor and the SDK, about
1,020 lines and 42 public items: the lowering (`lower.rs`, 249 lines), the per-rule `Program`, the session schedule
and the per-worker `bind` (`check_session.rs`), the admission (`replay/batch.rs`), plus `query.rs`, `shared.rs` and
`kinds.rs`. Today every worker binds the rules it needs on every visit; the new crate keeps that (mechanisms.md M8), with the
binding behind one call, so a later perf step can bind once for every worker without changing a caller.



**How it is measured.** Its services take the measuring kit through `new` (`LoadService::new`, `BindService::new`) and call it at 6 named points (`programs.load`, `programs.load.parse`, `programs.load.lower`, `programs.load.assemble`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (2). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// Concept 1, `load/`. `lint` calls it once per lint call, never per file.
pub trait Load: Send + Sync {
    /// Once per call: lower every rule; a rule that cannot be lowered is listed in `refused`, never an error.
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules;
}
// What goes in: the rules as text, the host's declared relations, and each linked language's kinds and declarations.
pub struct LoadRequest<'a> { packs: &'a [PackSource<'a>], hosted: &'a [HostedRelation], languages: &'a [LinkedLanguage] }
pub struct RuleSource<'a> { rule: &'a RuleId, role: RuleRole, text: &'a RuleText, parameters: &'a [Parameter], .. }
pub struct LinkedLanguage { vocabulary: KindVocabulary, supplies: Vec<RelationSupply>, declares: Vec<DeclaredRelation> }
// What comes out, once per call.
pub struct LoadedRules { programs: Programs, refused: Vec<RefusedRule> }
pub enum RuleRefusal { Plan(PlanError), Operator(OperatorFault), UnknownRelation { name }, ProjectFacts { name }, NoEngineSchema, Module(UnreadFragment) }   // [changed: RECHECK 29 Nov: J3: + Module (api.txt:68)]
// The lowered rules, a value: built only by `load`, read by every worker, a clone shares it.
impl Programs {
    pub fn cut(&self, rule: RuleOrdinal) -> &RuleCut;     // file-local, project-only, or what crosses
    pub fn emit(&self, rule: RuleOrdinal) -> &PlanEmit;   // the rule's findings step in its own plan
    pub fn symbols(&self) -> &FrozenDictionary;           // the words each worker's dictionary starts with
}

// Concept 2, `bind/`. Execute calls it when a worker opens, once per language among that worker's files.
pub trait Bind: Send + Sync {
    /// Once per worker and language: bind the rules it needs and merge them into the worker's own prepared plan.
    fn bind(&self, programs: &Programs, request: BindRequest<'_>, words: &mut impl Intern) -> BoundPrograms;
}
pub struct BindRequest<'a> { language: BindLanguage<'a>, rules: &'a [RuleOrdinal] }
pub enum BindLanguage<'a> { Claimed(&'a LinkedLanguage), Unclaimed }   // a file a language claims, or one none claims
// One worker's bound rules for one language. Each read is a borrowed index, no allocation.
impl BoundPrograms {
    pub fn plan(&self) -> &PreparedProgram;                                   // the worker's merged plan
    pub fn emit(&self, rule: RuleOrdinal) -> &BoundEmit;                      // the rule's node in it
    pub fn reads(&self, rule: RuleOrdinal) -> Result<&RuleReads, &RuleRefusal>; // what the rule reads in a file
    pub fn input(&self, input: RelationInput) -> InputSource;                 // where one input's rows come from
    pub fn crossings(&self, rule: RuleOrdinal) -> &[BoundCrossing];           // what crosses, keys bound
}
pub enum InputSource { Filled(Relation), Named(RelationName), Project(RelationName), Hosted(HostedNumber), Absent }
```

### PORTS

```rust
// none: this crate needs no port (`CrossingOutput`, listed here before, is a type `BoundCrossing` names: USE CASES)
```

### FACTORIES (not a contract)

```rust
// Built once by an edge. Why this shape: crossed once per call (load) or once per worker (bind); a test gets the real
// services over one rule's text in milliseconds; a second backend for `bind` (bind once, hand every worker the same
// `BoundPrograms`: the frozen set, a later perf step) swaps in without a caller change. Nothing is `dyn`.
pub struct LoadService<E: LoadEnv>;
impl<E: LoadEnv> LoadService<E> { pub fn new(parse: E::Parse, lower: E::Lower, instruments: E::Instruments) -> Self; }
pub trait LoadEnv: Send + Sync {
    type Parse: ryo_ryoql::Parse;
    type Lower: ryo_plan::Lower;
    type Instruments: ryo_measure::Instruments;   // the measuring kit; `InstrumentsOff` in product and gate images [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]   // [changed: SIMPLER 29 Nov: owner "simplify it"]
}
pub struct BindService<E: BindEnv>;
impl<E: BindEnv> BindService<E> { pub fn new(lower: E::Lower, prepare: E::Prepare, instruments: E::Instruments) -> Self; }
pub trait BindEnv: Send + Sync {
    type Lower: ryo_plan::Lower;
    type Prepare: ryo_operators::Prepare + Send;
    type Instruments: ryo_measure::Instruments;
}
// The points the services enter (load/types.rs): ProgramsPoint { Load, LoadParse, LoadLower, LoadAssemble, Bind, BindRule },
// each with its stable name (`programs.load` ..) through From<ProgramsPoint> for PointName.
```
[changed: RECHECK 29 Nov: J3: the factories showed `new(parse, lower, profile)`, `LoadEnv::Profile` and `BindService::new(lower, prepare)`; the listing has the kit in both (api.txt:150, 154, 173, 174) and `ProgramsPoint` (api.txt:136-143)]

Private now: 1 item leaves the public surface, among them those this page showed: `Programs::accepted`. Each is listed with its reason under NO LONGER PUBLIC in api.txt. Gone (REVIEW 29 Nov): six `Programs` reads, now `BoundPrograms` reads, and `LanguageNumber`.

## The contract: what it promises

1. **One load per call, as build 139.** Each catalog's rules are lowered together when two or more share it, the rest alone;
   an observing rule is lowered alone with its producers' texts parsed again.
2. **One bad rule refuses only itself.** `load` and `bind` never fail; each failure is one rule's, in `refused` or from
   `reads`, with today's refusal sentences kept byte for byte.
3. **Lowered once, bound per worker.** `Programs` is `Send + Sync` and a clone shares it. Each worker binds the rules it
   needs once, at open, into its own plan and dictionary, as build 139's visit does; nothing is bound per file.
4. **It owns only the prepared rules.** Parsing is ryoql's, lowering and the cut are plan's, kernels are operators',
   which rules run on a file is screen's, running them is execute's.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `programs` may depend on exactly 6 crates (`table`, `symbols`, `relations`, `operators`, `ryoql`, `plan`); any other import fails to build. A compile-time assertion holds `Programs: Send + Sync`; a doctest that it cannot be built outside `load`, and one that `BoundPrograms` cannot be built outside `bind`. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-programs`, and `domain-programs`: the `idiomatic.arch/domain` spec (tm-entries.md section 5). It places each concept, `load/` and `bind/` (`concept` 0.2.0: an `interface.rs` with one trait named for its directory, a `service.rs` of impls only, values as `<value>/value.rs`); `domain-dependencies` (only domain crates), `no-hex-folders` (no `inbound`, `outbound`, `application`, `use_cases`, `adapters`), `root-declares` (lib.rs holds `mod` and `pub use` only), `io-at-boundary` (no file system, clock, network or process), `no-default-trait-methods`, `orphan-rust-files`, `hollow-artifacts`; and the workspace rule `static-domain-interfaces` (no `dyn Load`, `dyn Bind`, `dyn Parse`, ...). | pre-commit and CI |
| Contract tests in the crate | Restated from main: 4 compile rows (a shared pattern compiled once, fragments parsed once, an unknown kind refused before any file, an unknown producer refused by name), 2 blank-rule rows, 3 scenarios; from build 133, 8 load scenarios; the tip's 5 kind tests, carried. New: parses counted through a fake parser (producers parsed again for an observing rule, as today), two binds give equal reads, one bad rule refuses only itself, the binding's two refusal sentences, bound crossings equal today's per-worker ones on the benchmark pack. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md); `ryo_programs` instructions within +0.2%. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Prepare once per lint call, per request, or cache across calls? **Once per call; lint may keep the set for an
   equal next call; no plan cache inside programs.**
   Accepted 29 Nov (owner: accept all picks for now): prepare once per lint call; lint may keep the set for an equal next call; no plan cache inside programs.
2. Work out what each rule reads per language at load, or per worker per visit as today (1.637 s against 0.351 s
   on ten workers)? **At load, with the linked languages in the request.**
   Accepted 29 Nov (owner: accept all picks for now): reads are worked out per language at load, with the linked languages in the request.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M8): reads and bindings are worked out per worker at execute's `open`, as build 139's visit does (`check_session.rs:951-991`); this crate owns the binding code (`bind`, the reader plan merge) and `Programs` holds the request's lowered programs. Binding once at load (row 13's parked prototype: 1.637 against 0.351 s) is a later perf iteration. The pick above is withdrawn.]
3. One merged plan for the load, or a plan per rule? **One merged plan** (review B4 settles plan's side the same way).
   Accepted 29 Nov (owner: accept all picks for now): one merged plan for the load.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M9): plans split per query at load (`lower.rs:194-203`) and merged per worker at `open` (`shared.rs:42-54`), as today; one merged plan is a later perf iteration. The pick above is withdrawn.]
4. A rule that observes others names them by rule id, without their text, so each is parsed once (64 ms of Python
   start-up today)? **Yes.**
   Accepted 29 Nov (owner: accept all picks for now): an observing rule names the rules it observes by rule id, without their text, so each is parsed once.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M11): an observing rule carries its producers' text, parsed again, as today (`lower.rs:101`); naming them by id is a later perf iteration (64 ms of Python start-up). The pick above is withdrawn.]
5. Who owns the facts a load needs about a language? **programs owns them as data; the language crate answers them
   once, when linked, with this value**, so a language is never described twice.
   Accepted 29 Nov (owner: accept all picks for now): programs owns a language's load facts as data (`LinkedLanguage`, `Supply`); the language crate answers them once, when linked.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M10): the language's load facts are asked at execute's `open`, once per worker, with the binding (M8), as the visit asks them today; `LinkedLanguage` stays the value that carries the answer. The pick above is withdrawn.]
6. Requests in one call that declare host relations differently? Made 28 Nov (owner: make it now): **merge
   declarations by name; load separately only when one name has two shapes.** Both paths are built.
7. One plan across module catalogs, so equal steps from two catalogs are one? **Yes: plan lowers every pack into one.**
   Accepted 29 Nov (owner: accept all picks for now): one plan across module catalogs: plan lowers every pack of the load into one.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M9): lowered per module catalog, as today (`Schedule::prepare_many`); equal steps across catalogs as one node is a later perf iteration. The pick above is withdrawn.]
8. Main's execution seam (rule-intent words, rule spellings, `PublicationUseCase`) is gone at the tip; the load and the run
   dictionary do its jobs. **Superseded, not carried.**
   Accepted 29 Nov (owner: sure.): superseded; the seam's words and its tastemaker.toml lines stay behind.
9. Four tests whose code has no caller: **restate them** over the load and the fill contract; the builder reports any whose
   behaviour no longer exists.
   Accepted 29 Nov (owner: sure.): restate them.
10. `bind` interns into the worker's dictionary, which execute owns: take it as an argument (`&mut impl Intern`), the
    exception operators' `prepare` already has, or have execute intern the words itself? **As an argument, and write the
    exception into PATTERN.md section 7**; the other way splits the binding code over two crates, which M8 rules out.
   Accepted 29 Nov (owner: "sure whatever those look fine"): `bind` takes the worker's dictionary as an argument (`&mut impl Intern`), lent within the one call and never kept; PATTERN.md section 7 says so (pick 1).

## Callers to update

REVIEW 29 Nov (review.md, "Needs other crates"): execute (`ScanEnv` gains `Bind`; `open` calls `bind` and keeps each
`BoundPrograms`; reads move from `Programs` to `BoundPrograms`; its own language number), screen (`prepare_screens` reads a
worker's `BoundPrograms`; `ScreenLanguage.number` goes), project (`Programs::cut` unchanged; `symbols` unchanged), lint
(headings from `Programs::emit` -> `PlanEmit`, or from the worker's `BoundPrograms`), sdk and cli (compose `BindService`, give
`LoadService::new` a `ProfileService` in place of `PrepareService`), plan (each rule's own plan out of `lower`), the probe. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]

Applied 28 Nov (reconcile). execute 5b/5s: `FileLanguage::Claimed(n)` calls `reads(rule, n)`/`input(i, n)`, `Unclaimed` calls `reads_unclaimed`/`input_unclaimed`; screen 5o, 5b and its api.txt comment: `prepare` reads `reads`, `prepare_unclaimed` reads `reads_unclaimed`; system-review S5: `input` plus `input_unclaimed`.

Applied 28 Nov (domain reconcile): `Load`, `LoadService` in lint (api.txt and sheet), sdk (`Ld` type), cli (composition, constructor names) and system-review S5 (`Load::load`).

**Full detail for a builder:** `sheet.md` and `api.txt`. You don't need them to decide.
