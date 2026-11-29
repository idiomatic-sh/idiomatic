# ryoql: one page
DESCRIBE DROPPED 29 Nov (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): the `describe/` concept (`Describe`, `DescribeService`, `DescribeReport`, `DescribeError`) and the grammar description (`Syntax::grammar`, `Grammar`, `Production`, `ProductionForm`, `ProductionName`) go, with the describe test and scenario; the crate-private GRAMMAR rows stay for grammar-lists-every-parser and the examples test. Sections below that name them are the record.

**What it does.** Reads RyoQL, the language rules are written in: turns query text into a checked program, or a
refusal a person can read with its place in the text. It runs the front checks (syntax, names, links, declarations,
parameter types). It does not turn the program into a plan, and it does not run the checks that need an input's columns;
`plan` does both.

**Where that code is today.** The crate `query_language` on the perf branch: 197 files, 20,838 lines (14,188 without
tests). About 4,700 lines are the real front (read, link, check). It also holds the plan's lowering and the kind check
(3,148 lines, which move to `plan`), and an older lowering (5,625 lines) that is **deleted** in the same landing: its
refusals move, texts verbatim, to plan's `typing` (design-ryoql-lowering.md). The executor parses rules for itself
with its own copy of the front door; that moves in here.



**How it is measured.** Its services take the measuring kit through `new` (`SyntaxService::new`, `ParseService::new`, `CheckService::new`; RECHECK 29 Nov: J3: `ParseService::new` added) and call it at 12 named points (`ryoql.parse.modules`, `ryoql.parse.rules`, `ryoql.syntax.read`, `ryoql.syntax.fragment`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (1). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match. Three
concepts, each a directory holding one interface and its service; `lib.rs` re-exports them flat.
[changed: REVIEW 29 Nov: this page matched the listing of 28 Nov (with `describe`, `Syntax::grammar`, `QueryRequest.modules`, no
`check_parsed`); it now matches api.txt after the review (review.md)]

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// parse/: the lint path's front end (handed to `programs`).
pub trait Parse: Send + Sync {
    /// Once per module catalog per load: one module that does not read refuses the whole catalog.
    fn modules(&self, catalog: &QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment>;
    /// Once per load: every rule's text, answered in the order given.
    fn rules(&self, rules: &[&RuleText]) -> Vec<RuleProgram>;
}
// check/: the front checks; validate and `query run` call it.
pub trait Check: Send + Sync {
    /// Once per request: read, link and check the query (its modules too); hand on everything read.
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError>;
    /// The same, with the modules already parsed once per catalog: reads only the root.
    fn check_parsed(&self, request: QueryRequest, modules: &ParsedModules) -> Result<CheckedQuery, CheckError>;
    /// At most once per request: where the query compares `kind` with a word, for an "unknown kind" refusal.
    fn locate(&self, query: &CheckedQuery, word: QueryView<'_>) -> Attribution;
}
// What goes in and comes out.
pub struct QueryRequest { text: RyoQlQuery, hosted: Vec<HostedRelation>, observations: Vec<BoundObservationInput> }
pub struct CheckedQuery { source, root, modules, linked, parameters, observations, hosted, reads, operators }
pub struct PlanParameter { name: ParameterName, kind: ParameterType }      // plan makes each placeholder from `kind`
pub enum RuleText { Written(QueryText), Missing }
pub enum RuleProgram { Parsed(SharedProgram), Unread(UnreadQuery) }   // SharedProgram: the one parse, shared, behind a private field
pub struct UnreadFragment { id, error }                                // prints "module {id}: {error}", as today
pub enum Attribution { Located(QueryOrigin), Unlocated }
// Values a user makes (the SDK re-exports them), each in its own value.rs with its checked construction.
pub struct RyoQlQuery { .. }          // TryFrom<QueryText>, with_modules(QueryView, QueryView, &catalog), modules()
pub struct QueryModuleCatalog { .. }  // try_new(..), content() (the benchmark tool asks it), Eq
pub struct ParsedModules { .. }       // fragments(): plan's expansion reads the parsed modules
pub struct QuerySourceId { .. }       // From<QueryView>, Display
pub enum CheckError { Syntax{..}, UnknownRelation{..}, Type{..}, Invalid{..}, Located{..}, ObservationInputs{..} }
impl From<CheckError> for RefusedQuery;   // plan's typed refusals come back as a CheckError and print the same way
// The written program, listed with every field: what plan's lowering and typing read.
pub struct WrittenProgram { linked, imports, origins, fragment_contracts, step_origins, emit_origin, parameters, steps, observations, emit }
pub struct FragmentProgram { imports, inputs, parameters, output, output_span, steps, result }
pub struct LetStep { name: StepName, expression: Expression, span: QuerySpan }
pub enum Expression { Select(Select), Call(Call) }   // and Select, Condition, Filter, Call, Argument, ArgumentValue, ... as in api.txt
pub struct QueryOrigin { source_id, span, trace: QueryTrace }   // QueryTrace: the shared trace behind a private field
```

### PORTS

```rust
// syntax/: RyoQL text to a written program. Needed by ParseService and CheckService; SyntaxService is its adapter,
// a fixture the other (with syntax/fixtures/contract.rs, the cases every implementer runs).
pub trait Syntax: Send + Sync {
    fn read(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError>;
    fn read_bundle(&self, query: &RyoQlQuery) -> Result<ParsedQueryBundle, SyntaxError>;
    fn read_fragment(&self, id: &QuerySourceId, text: QueryView<'_>) -> Result<FragmentProgram, SyntaxError>;
    fn read_root(&self, query: &RyoQlQuery) -> Result<WrittenProgram, SyntaxError>;
}
```

### FACTORIES (not a contract)

```rust
// Why this shape: two services call it, once per text (rule, fragment, query), never per token; a test hands Check a
// Syntax answering one canned program; a hand-written parser could replace winnow without a caller changing.
pub struct SyntaxService<E>;      // new(E::Operators, E::Instruments) where E: SyntaxEnv: the winnow parsers, operator words through operators' catalog
pub trait SyntaxEnv: Send + Sync { type Operators: ryo_operators::OperatorCatalog + Send + Sync; type Instruments: ryo_measure::Instruments; }
// Why this shape: programs' load is its one caller, per catalog and per load; a fixture answers rules from a map.
pub struct ParseService<S, I>;    // new(S, I); impl<S: Syntax, I: ryo_measure::Instruments> Parse
// Why this shape: validate and the SDK's `query run`, once per query; a fixture answers a fixed CheckedQuery or CheckError.
pub struct CheckService<E>;       // new(E::Syntax, E::Catalog, E::Instruments) where E: CheckEnv
pub trait CheckEnv: Send + Sync { type Syntax: Syntax; type Catalog: ryo_relations::Catalog + Send + Sync; type Instruments: ryo_measure::Instruments; }
// The points the services enter (parse/types.rs): RyoqlPoint, 12 variants (`ryoql.parse.rules` ..), From<RyoqlPoint> for PointName.
```
[changed: RECHECK 29 Nov: J3: the factories showed `new` without the kit and `ParseService<S>`; the listing has the kit in all three (api.txt:268-285) and `RyoqlPoint` (api.txt:242-255)]

Private: the catalog's source view (`CatalogSource`) and `sources()`, read by `ParseService` alone; `QuerySourceId::text`;
the parser's word views (`BareWord`, `QuerySpelling`). Dropped in the review: `identity` and `CatalogIdentity` (no reader left).
Each is listed with its reason under NO LONGER PUBLIC in api.txt.

No `dyn`, no `Arc`, no factory function: callers hold each interface as a type parameter, so it costs nothing.

## The contract: what it promises

1. **Text in, checked query or a placed refusal out.** It never lowers to a plan, judges one, or types a step's columns;
   that is `plan`'s, which answers a typed refusal as this crate's `CheckError`, so the bytes users read stay the same.
2. **Parsed once.** `check` hands on the program it read and linked, its root's id and the hosted relations, so `plan`
   never parses the query again.
3. **The lint path never runs the checks.** It calls `modules` and `rules` only; `check` stays off it.
4. **Today's front refusals are kept**: same error kinds and places, an unreadable module refuses its whole catalog, and
   an unreadable rule comes back as `Unread`, in order. The unknown parameter type is refused here, text verbatim.
5. **Parsed results can be shared by every worker** (`Send + Sync`, no `Rc` or `RefCell`).
6. **It imports nothing above it**: only `table`, `relations` and `operators`.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `ryoql` may depend on exactly 3 crates (`table`, `relations`, `operators`): `internal-package-allowlist`, and the `domain` spec's `domain-dependencies` (domain crates only, dev-dependencies too). Today's edges to `plan`, `matching` and `language` fail to build. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. | every gate |
| The `domain` spec (`idiomatic.arch/domain@0.1.0`, entry `domain-ryoql`) | Each of `syntax/`, `parse/`, `check/` is a concept (concept 0.2.0): `interface.rs` with one trait named for its directory and no `UseCase`/`Port` suffix (`kind-suffix` 0.2.0, `interface-shape` 0.2.0), `service.rs` holding only `impl <Interface> for <Dir>Service` (`service-shape` 0.2.0); values in `<value>/value.rs`. `no-hex-folders` (no inbound/outbound/use_cases/adapters), `root-declares` (lib.rs only `mod` and `pub use`), `io-at-boundary`, `orphan-rust-files`, `no-default-trait-methods`, `no-runtime-fixtures`, `hollow-artifacts`, and the module files hold `mod` lines only (`part-module`). | pre-commit and CI |
| Workspace rules | `static-domain-interfaces` (no `dyn Syntax`, `dyn Check` ... anywhere in the workspace); `crate-ryoql`; `grammar-lists-every-parser` (the grammar names every parser); `relation-columns-by-name`. | pre-commit and CI |
| Contract tests in the crate | Carried: syntax 3 tests (28 rows), the front's harnesses. Driven through fakes: `CheckService` with a fixture Syntax and Catalog, `ParseService` with a counting fixture Syntax; contracts for `Syntax`, `Parse` and `Check`. Restated against `check`: typecheck's refusal rows. New: a `Parse` contract (a bad module fails its catalog, order kept, an unread rule reported, a catalog read once per round); a `DeclaredType` row table (`set<>` refused with today's text); a `locate` row table; a seam test that `check` does not parse twice. | every test run |
| The gate against build 139 | Same findings on all twelve workloads; validate's 31 contract rows, the span oracle's front and older-lowering classes and the 45 frozen `query run` answers byte-identical (the changes design-ryoql-lowering.md section 3 names excepted); no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md). | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. The older lowering. Settled 28 Nov (domain pattern): **deleted**, as design-ryoql-lowering.md applies it; its computed-column stop and start-up items are plan's.
2. The validate report and the kind check. Settled 28 Nov: **plan's**; `locate` stays here as `Check::locate`.
3. Parsing as its own step. Settled 28 Nov: **`Parse` is a concept of its own** (modules once per catalog, rules per call).
4. `read_root` and "modules already parsed" in the request have no caller today, but they are the room to stop
   re-parsing 410 rule texts at Python start-up (64 ms). **Keep both. And, by your "no optional" rule, not as a field
   that is empty when absent: two calls, `check(query)` and `check_parsed(query, &modules)`.**
   Accepted 29 Nov (owner: accept all picks for now): `read_root` is kept, and modules already parsed are a second call: `Check::check(QueryRequest)` parses the query's modules itself, `Check::check_parsed(QueryRequest, &ParsedModules)` reads only the root and takes the parsed modules; `QueryRequest` loses its `modules` field.
5. Who owns a request's declared inputs. Settled in the review round: **`HostedRelation` is relations'; `BoundObservationInput` and `ObservationName` are this crate's**.
6. **File length.** The work order moves the tip's eight front modules (about 1,860 lines without tests) into one
   `check/service.rs`, the winnow parser and the grammar's operation shapes (1,160 + 353 lines) into `syntax/service.rs`, two
   constants files (376 + 291) into `syntax/constants.rs`, and the whole written vocabulary (about 750 lines) into
   `syntax/types.rs`. Each is over the file-length rule (D4; the tip's 1,160-line parser is already over it, under a lock). The
   pattern has no primitive for a concept's types or service larger than one file except a private sibling concept, which needs an
   interface. **Pick: each tip module becomes a private sibling concept named for it (`binding/`, `checking/`, `expanding/`,
   `linking/`, `remapping/`, `rooting/`, `validation/`, `observation_inputs/`; the parser's parts likewise), its `interface.rs` one
   `pub(crate)` trait whose methods are the module's `pub(crate)` entry functions, its code moved verbatim into `service.rs`;
   and the vocabulary split by the three tip modules it came from (`program`, `query_syntax`, `query_tokens`) as private
   concepts re-exported flat, so no file is over the rule and no public item changes (only the module path in each api.txt line,
   which listing-diff.py normalises).** Until you answer, the work order
   builds to the files as drafted.
   Accepted 29 Nov (owner: "sure whatever those look fine"): each tip module becomes a crate-private sibling concept named for it (`binding/`, `checking/`, `expanding/`, `linking/`, `remapping/`, `rooting/`, `validation/`, `observation_inputs/`, `operation_shapes/`; the parser's parts `program_text/`, `program_line/`, `conditions/`), its `interface.rs` one `pub(crate)` trait, its code moved verbatim into `service.rs`; the vocabulary split by its three tip modules (`program`, `query_syntax`, `query_tokens`) re-exported flat; no file over the length rule, no public item changed.
7. **A2 for a domain interface.** The checklist asks one method per use case; `Parse` has two, `Check` three, as the code does
   it and as you accepted (decision 4 made `check_parsed` a second call). Tastemaker's `use-case-methods` admits several methods
   beside a `fixtures/contract.rs`, and V34 says the rule does not reach a domain crate. **Pick: keep both as they are, each
   with its contract (`parse/fixtures/contract.rs`, `check/fixtures/contract.rs`, now drafted), and read A2 for domain crates
   as use-case-methods reads it.**
   Accepted 29 Nov (owner: "sure whatever those look fine"): `Parse` keeps two methods and `Check` three, each with its contract (`parse/fixtures/contract.rs`, `check/fixtures/contract.rs`); checklist A2 now reads several methods per use case, one trait per concept for a domain crate.

Settled by the design and no longer asked: the older lowering (deleted; its typed checks are plan's), where the validate
report and kind check go (plan), `Parse` as its own concept, and who owns the request's inputs (applied).

## Callers to update

Needed after the review (29 Nov; review.md, Needs other crates): programs refuses a catalog with `UnreadFragment`; plan reads the vocabulary now listed; tm-entries.md carries `lint-path-never-checks`.

Applied 28 Nov (reconcile). validate: `UnknownKind.origin: Attribution`; sdk: re-exports `ryo::query::Attribution`.

Applied 28 Nov (domain reconcile): `Check`, `Parse`, `Syntax` and `CheckService`, `ParseService`, `SyntaxService` in validate, plan, programs, cli and sdk (describe since dropped); `catalog::language()` replaced by relations' `CatalogService`; validate's `Deferred` route and row removed (`PlanError::Refused` answers `Refused`); the SDK's `query run` headings come from plan's `JudgedQuery`.

**Full detail for a builder:** `sheet.md` (section 5p for this pass) and `api.txt`. You don't need them to decide.
