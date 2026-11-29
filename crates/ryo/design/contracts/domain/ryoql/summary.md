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

## The public API


Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match. Four
concepts, each a directory holding one interface and its service; `lib.rs` re-exports them flat.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// syntax/: RyoQL text to a written program.
pub trait Syntax: Send + Sync {
    fn grammar(&self) -> Grammar;
    fn read(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError>;
    fn read_bundle(&self, query: &RyoQlQuery) -> Result<ParsedQueryBundle, SyntaxError>;
    fn read_fragment(&self, id: &QuerySourceId, text: QueryView<'_>) -> Result<FragmentProgram, SyntaxError>;
    fn read_root(&self, query: &RyoQlQuery) -> Result<WrittenProgram, SyntaxError>;
}
// parse/: the lint path's front end (handed to `programs`).
pub trait Parse: Send + Sync {
    /// Once per module catalog per round: one module that does not read refuses the whole catalog.
    fn modules(&self, catalog: &QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment>;
    /// Once per load: every rule's text, answered in the order given.
    fn rules(&self, rules: &[&RuleText]) -> Vec<RuleProgram>;
}
// check/: the front checks; validate and `query run` call it.
pub trait Check: Send + Sync {
    /// Once per request: read, link and check the query; hand on everything read so nobody parses it again.
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError>;
    /// At most once per request: where the query compares `kind` with a word, for an "unknown kind" refusal.
    fn locate(&self, query: &CheckedQuery, word: QueryView<'_>) -> Attribution;
}
// describe/: the grammar, for `query describe`.
pub trait Describe { fn describe(&self) -> Result<DescribeReport, DescribeError>; }
// What goes in and comes out.
pub struct QueryRequest { text: RyoQlQuery, hosted: Vec<HostedRelation>, observations: .., modules: ParsedModules }
pub struct CheckedQuery { source, root, modules, linked, parameters, observations, hosted, reads, operators }
pub enum RuleText { Written(QueryText), Missing }
pub enum RuleProgram { Parsed(SharedProgram), Unread(UnreadQuery) }   // SharedProgram: the one parse, shared, behind a private field
pub enum Attribution { Located(QueryOrigin), Unlocated }
// Values a user makes (the SDK re-exports them), each in its own value.rs with its checked construction.
pub struct RyoQlQuery { .. }          // TryFrom<QueryText>, with_modules(QueryView, QueryView, &catalog), modules()
pub struct QueryModuleCatalog { .. }  // try_new(..), content(), identity(), sources()
pub enum CheckError { Syntax{..}, UnknownRelation{..}, Type{..}, Invalid{..}, Located{..}, ObservationInputs{..} }
impl From<CheckError> for RefusedQuery;   // plan's typed refusals come back as a CheckError and print the same way
// Plus the RyoQL vocabulary moved in whole from `values` (program, syntax, tokens, bindings).
```

### PORTS

```rust
// none
```

### FACTORIES (not a contract)

```rust
// Why this shape: three services call it, once per text (rule, fragment, query), never per token; a test hands Check a
// Syntax answering one canned program; a hand-written parser could replace winnow without a caller changing.
pub struct SyntaxService<O: OperatorCatalog>;  // new(O): the winnow parsers, operator words through O (STUB 28 Nov)
// Why this shape: programs' load is its one caller, per catalog and per load; a fixture answers rules from a map; a
// parse reusing a session's parsed modules could replace it; Unread and Missing stand where an Option would.
pub struct ParseService<S: Syntax>;           // new(S)
// Why this shape: validate and the SDK's `query run`, once per query; a fixture answers a fixed CheckedQuery or
// CheckError; an editor's incremental checker could replace it; Attribution stands where an Option would.
pub struct CheckService<S: Syntax, C: ryo_relations::Catalog>;   // new(S, C): the catalog read through relations
// Why this shape: inbound/describe and the grammar help, once per request; a fixture is a one-production grammar.
pub struct DescribeService<S: Syntax>;        // new(S)
// Added by the surface pass (bead .115): in api.txt, not shown on this page before.
pub trait SyntaxEnv: Send + Sync {
    type Operators: ryo_operators::OperatorCatalog + Send + Sync;
}
pub trait CheckEnv: Send + Sync {
    type Syntax: Syntax;
    type Catalog: ryo_relations::Catalog + Send + Sync;
}
```

Private now: 12 items leave the public surface, among them those this page showed: `DeclaredType`, `ParameterDeclaration`, `ParameterType`, `QueryModuleCatalog::content`, `QueryModuleCatalog::identity`, `QueryModuleCatalog::sources`, `QuerySourceId::text`, `TypeName`. Each is listed with its reason under NO LONGER PUBLIC in api.txt.

No `dyn`, no `Arc`, no port, no factory: callers hold each interface as a type parameter, so it costs nothing.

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
| The `domain` spec (`idiomatic.arch/domain@0.1.0`, entry `domain-ryoql`) | Each of `syntax/`, `parse/`, `check/`, `describe/` is a concept (concept 0.2.0): `interface.rs` with one trait named for its directory and no `UseCase`/`Port` suffix (`kind-suffix` 0.2.0, `interface-shape` 0.2.0), `service.rs` holding only `impl <Interface> for <Dir>Service` (`service-shape` 0.2.0); values in `<value>/value.rs`. `no-hex-folders` (no inbound/outbound/use_cases/adapters), `root-declares` (lib.rs only `mod` and `pub use`), `io-at-boundary`, `orphan-rust-files`, `no-default-trait-methods`, `no-runtime-fixtures`, `hollow-artifacts`, and the module files hold `mod` lines only (`part-module`). | pre-commit and CI |
| Workspace rules | `static-domain-interfaces` (no `dyn Syntax`, `dyn Check` ... anywhere in the workspace); `crate-ryoql`; `grammar-lists-every-parser` (the grammar names every parser); `relation-columns-by-name`. | pre-commit and CI |
| Contract tests in the crate | Carried: syntax 3 tests (28 rows), describe 1 and its scenario, the front's harnesses. Restated against `check`: typecheck's refusal rows. New: a `Parse` contract (a bad module fails its catalog, order kept, an unread rule reported, a catalog read once per round); a `DeclaredType` row table (`set<>` refused with today's text); a `locate` row table; a seam test that `check` does not parse twice. | every test run |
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

Settled by the design and no longer asked: the older lowering (deleted; its typed checks are plan's), where the validate
report and kind check go (plan), `Parse` as its own concept, and who owns the request's inputs (applied).

## Callers to update

Applied 28 Nov (reconcile). validate: `UnknownKind.origin: Attribution`; sdk: re-exports `ryo::query::Attribution`.

Applied 28 Nov (domain reconcile): `Check`, `Parse`, `Describe`, `Syntax` and `CheckService`, `ParseService`, `DescribeService`, `SyntaxService` in validate, describe, plan, programs, cli and sdk; `catalog::language()` replaced by relations' `CatalogService`; validate's `Deferred` route and row removed (`PlanError::Refused` answers `Refused`); the SDK's `query run` headings come from plan's `JudgedQuery`.

**Full detail for a builder:** `sheet.md` (section 5p for this pass) and `api.txt`. You don't need them to decide.
