# ryoql: Technical Requirements

## Ryoql crate directory structure

Target package layout derived from the [move inventory](moves.tsv), [test inventory](tests.tsv) and [build
brief](brief.md). The Django capture filenames below are proposed deliverables.

```text
idiomatic-sh-ryo-ryoql/
├── Cargo.toml
├── LICENSE
├── README.md
├── src/
│   ├── binding.rs
│   ├── binding/
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   └── types.rs
│   ├── cases.rs
│   ├── check.rs
│   ├── check/
│   │   ├── errors.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── service_test/
│   │   │   └── test.rs
│   │   └── types.rs
│   ├── checking.rs
│   ├── checking/
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   └── types.rs
│   ├── conditions.rs
│   ├── conditions/
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   └── service_test.rs
│   ├── describe/
│   │   └── service_test.rs
│   ├── expanding.rs
│   ├── expanding/
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   └── service_test.rs
│   ├── lib.rs
│   ├── linking.rs
│   ├── linking/
│   │   ├── errors.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   └── service_test.rs
│   ├── observation_inputs.rs
│   ├── observation_inputs/
│   │   ├── errors.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   └── service_test.rs
│   ├── operation_shapes.rs
│   ├── operation_shapes/
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   └── types.rs
│   ├── parse.rs
│   ├── parse/
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── service_test/
│   │   │   ├── fixtures.rs
│   │   │   └── test.rs
│   │   └── types.rs
│   ├── program.rs
│   ├── program/
│   │   └── types.rs
│   ├── program_line.rs
│   ├── program_line/
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   └── service_test.rs
│   ├── program_text.rs
│   ├── program_text/
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   └── service_test.rs
│   ├── query_syntax.rs
│   ├── query_syntax/
│   │   └── types.rs
│   ├── query_tokens.rs
│   ├── query_tokens/
│   │   ├── constants.rs
│   │   └── types.rs
│   ├── remapping.rs
│   ├── remapping/
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   └── types.rs
│   ├── rooting.rs
│   ├── rooting/
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   └── service_test.rs
│   ├── syntax.rs
│   ├── syntax/
│   │   ├── constants.rs
│   │   ├── errors.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── service_test/
│   │   │   ├── grammar.rs
│   │   │   ├── grammar/
│   │   │   │   └── test.rs
│   │   │   ├── scenarios.rs
│   │   │   ├── scenarios/
│   │   │   │   ├── fixtures.rs
│   │   │   │   └── test.rs
│   │   │   └── test.rs
│   │   └── types.rs
│   ├── validation.rs
│   └── validation/
│       ├── errors.rs
│       ├── interface.rs
│       ├── service.rs
│       ├── service_test.rs
│       └── types.rs
├── benches/
│   ├── performance.rs
│   └── suites/
│       ├── binding.rs
│       ├── check.rs
│       ├── checking.rs
│       ├── conditions.rs
│       ├── expanding.rs
│       ├── linking.rs
│       ├── observation_inputs.rs
│       ├── operation_shapes.rs
│       ├── parse.rs
│       ├── program_line.rs
│       ├── program_text.rs
│       ├── remapping.rs
│       ├── rooting.rs
│       ├── syntax.rs
│       └── validation.rs
└── tests/
    ├── allocations.rs
    ├── bdd.rs
    ├── check/
    │   ├── acceptance.feature
    │   └── acceptance.rs
    ├── contracts.rs
    ├── fixtures/
    │   └── check/
    │       └── django/
    │           ├── case.toml
    │           ├── expected.capture
    │           └── rule.ryoql
    ├── suites/
    │   ├── check/
    │   │   └── contract.rs
    │   └── syntax/
    │       └── allocations.rs
    └── support/
        └── instruments/
            └── recorder.rs
```

### Source role ownership

| Concept | Data or contract | Operations and their owner |
|---|---|---|
| `check` | RefusalMessage holds diagnostic text. | Compose and report refusals during checking. |
| `parse` | ParsedModules and SharedProgram retain parsed fragments and a shared program. | Resolve fragments and lend or construct the parsed program. |
| `syntax` | ByteOffset, QueryModuleCatalog, QueryModuleSource, QuerySourceId, QueryTrace, QueryView, RyoQlQuery and StepIdentity carry syntax data. QueryBundleError belongs in errors.rs. | Validate query inputs and identifiers, build catalogs and module queries, compare catalog identities and read trace sites. |

The first tree is the package inventory. Use the [domain role rules](../../PATTERN.md#62-domain-roles-and-operation-ownership)
for each role. The destination columns in [moves.tsv](moves.tsv) and [tests.tsv](tests.tsv) locate implementation and proof.


### Package suites and migration

Apply the [domain test suites](../../PATTERN.md#domain-test-suites) at this package’s PR. Use the destinations below
when an older ledger row or command names the previous target. The named predicates and budgets carry forward.

| Inventory item | Target package location | Required evidence |
|---|---|---|
| `tests/points.rs` | `tests/suites/check/contract.rs` via `--test contracts` | `ryoql_enters_every_point` runs its recorded inputs through the public services, checks all 13 points and their outcomes, and verifies balanced checks for accepted and refused inputs. |
| Test body in `tests/allocations.rs` | `tests/suites/syntax/allocations.rs` via the thin `tests/allocations.rs` target | `borrowed_standalone_allocations` checks the empty view and compares the valid input with the build-139 borrowed constructor. |
| Local point recorder | `tests/support/instruments/recorder.rs` | Restore its individual event and outcome expectations. |
| `tests/bdd.rs`, `tests/check/acceptance.feature`, `tests/check/acceptance.rs` | Same BDD target, feature and steps shown above | Preserve the native scenarios. |

The proposed Django case stores real rule text with the recorded parse/check result or diagnostic.
Run `contracts`, `allocations` and `bdd` independently. Keep the parser and checker unit tests at their
source roles. Preserve the original rule text, outcomes and N/4N lock when exercising the performance target.

The suite roots register ordinary `#[test]` functions. CI verifies that the expected test names actually pass. Run
the allocation target alone with `-- --test-threads=1` and reset the profiler for each test. TM checks the domain
suite placement and the replay files paired with the production services. Use
`cargo bench -p idiomatic-sh-ryo-ryoql --bench performance` for the crate-local replay comparison.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.10 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.9 | the crate's build | open |

## 1. Purpose

ryoql reads RyoQL, the language rules are written in. It turns query text into a checked program, or into a refusal a
person can read, placed in the text. It owns one thing, reading RyoQL, in three steps: the syntax (text to a written
program), the parse the lint path uses (module catalogs and rule texts), and the front checks (names, links,
declarations, parameter types). It is
its own crate so that the language's grammar and its refusals live in one place below `plan`, which lowers what ryoql
reads, and so that the lint path can parse rules without checking a rule that lowers successfully.

## 2. Scope

| In | Out |
|---|---|
| the `Syntax` port and its one adapter `SyntaxService` (the winnow parsers): RyoQL text to a `WrittenProgram`, a fragment, a bundle or a root | lowering to the plan, step counts, the typed checks that need an input's columns, judging a plan: plan's |
| `Parse`: a module catalog once per catalog, every rule text once per load, for programs' load | checking a kind word against the linked languages: plan's (`locate` stays here) |
| `Check`: read, link and check a query for validate and `query run`; `locate` a kind comparison for an "unknown kind" refusal | what a comparison means (glob, prefix, suffix, regex): operators' |
| the RyoQL vocabulary: the written program with every field, the values a user makes (`RyoQlQuery`, `QueryModuleCatalog`, `QueryModuleSource`, `QuerySourceId`), the refusal types | the relation catalog: relations' (`ryo_relations::Catalog`, injected) |
| refusal texts of the front checks, byte for byte, including "no parameter type `{name}`" | an older second lowering: deleted; its texts move to plan's `typing/errors.rs` |
| private tests for SyntaxService, ParseService and CheckService | a grammar description or describe use case: not built |
| a relation outside relations' catalog read by name: `check` accepts it as one of the request's `named` declarations, hosted relations or observations (`validate_with_observations(.., &names, ..)`) | a language's named relations, `indent-region` and `mention` among them (owner D2, ledger L4): the language declares them, plan lowers a read of one as `InputSource::Named` |

## 3. Definitions

| Term | Meaning |
|---|---|
| RyoQL | the query language rules and queries are written in |
| written program | `WrittenProgram`: what the parser reads from one text, before linking; plan's lowering reads it field by field |
| fragment | a module of a module catalog, read with `Syntax::read_fragment` into a `FragmentProgram` |
| module catalog | `QueryModuleCatalog`: the modules a query or a pack of rules may import |
| front checks | the checks that need no input's columns: names, links, declarations, parameter types, observation inputs |
| lint path | Programs parses during ordinary admission. Only an eligible lowering refusal calls validation through lint’s injected RefusalPort for the diagnostic. |
| refusal | a `CheckError`, `SyntaxError` or `UnreadFragment`: a message a person reads, with its place in the text |
| `Attribution` | where a refusal sits: `Located(QueryOrigin)` or `Unlocated` (never `Option`) |
| `Instruments` | the measuring adapter every constructor takes (domain/measure); `InstrumentsOff` in the product and gate images |
| point | a named place where the crate enters and leaves the measuring adapter (`ryoql.<name>`) |
| build 139 | the frozen perf baseline, commit 2a207464c |
| M9, M11, M48 | The load, producer and admission mechanisms in upgrades sections 2–4 consume shared parse products. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, relations, operators, measure | winnow =0.7.15, thiserror =2.0.20 | domain/programs (`Parse`), domain/plan (the vocabulary, `CheckedQuery`, `CheckError`), inbound/validate and edges/sdk `query run` (`Check`), edges/sdk and edges/cli (factories) | request (`check`); catalog and load (`modules`, `rules`); never per file |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// The lint path's front end: reads module catalogs and rule texts into written programs, without running the checks.
/// Programs uses this during ordinary lint admission.
pub trait Parse: Send + Sync {
    /// Reads every module of one catalog. Takes the user's catalog; returns the parsed modules, or `UnreadFragment` when
    /// one module does not read, which refuses the whole catalog. Called once per catalog per load.
    fn modules(&self, catalog: &QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment>;
    /// Reads every rule text of a load. Takes the texts in order; returns one `RuleProgram` per text in the same order,
    /// `Unread` for a text that does not read or is missing. Never fails as a whole. Called once per load.
    fn rules(&self, rules: &[&RuleText]) -> Vec<RuleProgram>;
}

/// The front checks: read, link and check one query and hand on everything read, so plan never parses it again.
/// Lives in check/interface.rs; validate and the SDK's `query run` hold it.
pub trait Check: Send + Sync {
    /// Reads, links and checks a query and its modules. Takes the query text, the host's relations and the
    /// observation inputs; returns the checked query, or `CheckError` (syntax, unknown relation, invalid declaration,
    /// observation inputs) placed in the text. Called once per request.
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError>;
    /// The same as `check`, with the modules already parsed once per catalog: reads only the root. Exists so a caller
    /// that parsed the catalog does not parse it again; answers what `check` answers for the same bundle.
    fn check_parsed(&self, request: QueryRequest, modules: &ParsedModules) -> Result<CheckedQuery, CheckError>;
    /// Finds where the query compares `kind` with `word`, for an "unknown kind" refusal. Returns `Located` (the
    /// comparison's step origin, its span the comparison's) when exactly one such comparison exists in the linked
    /// program and its step has an origin, root steps included; else `Unlocated`. Never fails. Called at most once per
    /// request.
    fn locate(&self, query: &CheckedQuery, word: QueryView<'_>) -> Attribution;
    /// Summarizes catalog and named reads and operators after judge succeeds, excluding hosted and observation reads.
    fn summary(&self, query: &CheckedQuery) -> QuerySummary;
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// RyoQL text to a written program: the grammar. ParseService and CheckService need it; SyntaxService (the winnow
/// parsers) is its adapter and a private syntax test double the other; private tests exercise SyntaxService directly.
pub trait Syntax: Send + Sync {
    /// Reads one query text into a written program, or `SyntaxError` with its place. Called once per text.
    fn read(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError>;
    /// Reads a query's root and every module it carries into one bundle, or the first `SyntaxError`.
    fn read_bundle(&self, query: &RyoQlQuery) -> Result<ParsedQueryBundle, SyntaxError>;
    /// Reads one module text, named by its id, into a fragment program, or `SyntaxError`. Called once per module.
    fn read_fragment(&self, id: &QuerySourceId, text: QueryView<'_>) -> Result<FragmentProgram, SyntaxError>;
    /// Reads only a query's root, for `check_parsed`, whose modules are already parsed; or `SyntaxError`.
    fn read_root(&self, query: &RyoQlQuery) -> Result<WrittenProgram, SyntaxError>;
}
```

### 5.3 Factories (how an edge builds it)

```rust
/// The winnow parsers behind `Syntax`. Generic over its environment so the measuring kit is fixed at compile time.
pub struct SyntaxService<E: SyntaxEnv>;
impl<E: SyntaxEnv> SyntaxService<E> {
    /// Builds the parser from `instruments`, the measuring kit (`InstrumentsOff` in default builds). The parser looks
    /// no operator up (build 139's winnow adapter has no operator lookup). Called once by the edge.
    pub fn new(instruments: E::Instruments) -> Self;
}
/// What `SyntaxService` is built from; the edge names one marker type that implements it.
pub trait SyntaxEnv: Send + Sync {
    /// The measuring kit.
    type Instruments: instrumentation::Instruments;
}

/// The lint path's parse over a `Syntax`; holds only this crate's parser, so no environment trait.
pub struct ParseService<S, I>;
impl<S: Syntax, I: Instruments> ParseService<S, I> {
    /// Builds the parse from `syntax` (the parser it calls per text) and `instruments`. Called once by the edge.
    pub fn new(syntax: S, instruments: I) -> Self;
}

/// The front checks over a `Syntax`, the relation catalog and the operator catalog.
pub struct CheckService<E: CheckEnv>;
impl<E: CheckEnv> CheckService<E> {
    /// Builds the checks from `syntax`, `catalog` (relations' catalog, which names every relation and column a
    /// query may read), `operators` (operators' catalog, which names every operation a query may call) and
    /// `instruments`. Called once by the edge.
    pub fn new(syntax: E::Syntax, catalog: E::Catalog, operators: E::Operators, instruments: E::Instruments) -> Self;
}
/// What `CheckService` is built from; the edge names one marker type that implements it.
pub trait CheckEnv: Send + Sync {
    /// The parser the checks read with.
    type Syntax: Syntax;
    /// The relation catalog the checks resolve relations and columns against.
    type Catalog: ryo_relations::Catalog + Send + Sync;
    /// The operator catalog the checks resolve a call's operation against (an unknown one is refused) and from which
    /// `QuerySummary.operators` is collected.
    type Operators: ryo_operators::OperatorCatalog + Send + Sync;
    /// The measuring kit.
    type Instruments: instrumentation::Instruments;
}
```

### 5.4 Key types

```rust
/// What `check` takes: one query and the inputs the request declares.
pub struct QueryRequest {
    /// The query, its root and modules (a value the user made).
    pub text: RyoQlQuery,
    /// The relations the host declares for this request (relations' type).
    pub hosted: Vec<HostedRelation>,
    /// Named schemas for language-owned reads preserve their declared column kinds.
    pub named: Vec<NamedRelationSchema>,
    /// The observation inputs bound to the query's `observe` names.
    pub observations: Vec<BoundObservationInput>,
}

/// A language-owned input with the full column kinds needed by judge.
pub struct NamedRelationSchema {
    /// The declared name used for resolution and success reporting.
    pub name: ryo_relations::RelationName,
    /// Ordered columns, including Span where the language supplies it.
    pub columns: Vec<ryo_table::ShapeColumn>,
}

/// A successful validation report reads both lists from the linked program.
pub struct QuerySummary {
    /// Distinct catalog and declared named reads in first-use order.
    pub relations: Vec<ryo_relations::RelationName>,
    /// Distinct operators in first-use order, including select and join forms.
    pub operators: Vec<ryo_operators::OperatorName>,
}

/// One rule's text, or the fact that a rule has none; never an empty string standing for "none".
pub enum RuleText {
    /// The rule's RyoQL text.
    Written(QueryText),
    /// The rule has no text; `rules` answers `Unread` for it without calling the parser.
    Missing,
}

/// What `check` hands on, so plan lowers and judges without parsing again (fields listed in api.txt).
pub struct CheckedQuery {
    /// The root's id: the frame plan places a typed refusal in.
    pub source: QuerySourceId,
    /// The root as written.
    pub root: WrittenProgram,
    /// The modules it imports, parsed once.
    pub modules: ParsedModules,
    /// The root with its modules linked in.
    pub linked: WrittenProgram,
    /// Each declared parameter of the linked program with the kind `check` resolved after validation; plan makes a
    /// placeholder from each.
    pub parameters: Vec<PlanParameter>,
    /// Language-owned declarations preserve each column kind for judge, including Span.
    pub named: Vec<NamedRelationSchema>,
    /// Observation bindings carried through to judgment.
    pub observations: Vec<BoundObservationInput>,
    /// Host declarations used while checking this query.
    pub hosted: Vec<HostedRelation>,
}

/// One declared parameter as plan reads it.
pub struct PlanParameter {
    /// The parameter's name (operators' one definition).
    pub name: ryo_operators::ParameterName,
    /// The parameter's kind, resolved by `check` from the written type.
    pub kind: ParameterType,
}

/// One rule's parse result, answered in the order the rules were given.
pub enum RuleProgram {
    /// The rule read; one parse, shared behind a private field, so every worker can read it.
    Parsed(SharedProgram),
    /// The rule did not read, or had no text; the reason a person reads.
    Unread(UnreadQuery),
}

/// A catalog load retains the module id and syntax error for every affected rule.
#[derive(Clone, Debug)]
pub struct UnreadFragment {
    /// Which module did not read.
    pub id: QuerySourceId,
    /// Why, with its place in the module.
    pub error: SyntaxError,
}

/// Where a refusal sits in the text; two cases instead of an `Option`.
pub enum Attribution {
    /// The refusal points at this place.
    Located(QueryOrigin),
    /// No single place to point at; the refusal covers the whole query.
    Unlocated,
}

/// One declared parameter, as written; a root's and a fragment's declarations share it and each reads `kind`
/// against its own vocabulary (fields listed in api.txt).
pub struct ParameterDeclaration {
    /// The parameter's name.
    pub parameter: WrittenParameter,
    /// Its type as written (`integer`, `list<string>`); `check` resolves it, and refuses one the language does not
    /// have with "no parameter type `{name}`".
    pub kind: TypeName,
    /// Where it is declared.
    pub span: QuerySpan,
}

/// The seven kinds a parameter can have.
pub enum ParameterType {
    /// A true or false switch.
    Flag,
    /// One number.
    Number,
    /// One text.
    Text,
    /// A list of numbers.
    Numbers,
    /// A list of texts.
    Texts,
    /// A list of text sets.
    TextSets,
    /// A list of tables.
    Tables,
}

/// Why a query is refused, placed in the text; the bytes a person reads are kept from today.
pub enum CheckError {
    /// The text does not read.
    Syntax {
        /// Where the text stops reading.
        span: QuerySpan,
        /// What the reader could not read.
        message: RefusalMessage,
    },
    /// The name is absent from the catalog, declared named relations, hosted relations and observations.
    UnknownRelation {
        /// The relation's name.
        name: RelationName,
        /// Where the query names it.
        span: QuerySpan,
    },
    /// Two sides of a test or a column have kinds that do not fit; only plan's typed refusal carries it, `check`
    /// never answers it.
    Type {
        /// Where.
        span: QuerySpan,
        /// What does not fit.
        message: RefusalMessage,
    },
    /// A declaration is invalid (an unknown parameter type among them).
    Invalid {
        /// Where.
        span: QuerySpan,
        /// What is invalid.
        message: RefusalMessage,
    },
    /// An attributed error in a root or fragment step, with its origin.
    Located {
        /// The module place it came from.
        origin: QueryOrigin,
        /// The error itself.
        error: Box<CheckError>,
    },
    /// The observation inputs do not fit the query's `observe` names.
    ObservationInputs {
        /// What does not fit.
        message: RefusalMessage,
    },
}

/// Why a text does not read, with its place.
pub enum SyntaxError {
    /// The reader stopped at a known place in a module or the root.
    Located {
        /// The place.
        origin: QueryOrigin,
        /// What it could not read.
        message: RefusalMessage,
    },
    /// The reader stopped at a span of the text it was given.
    Unreadable {
        /// The span.
        span: QuerySpan,
        /// What it could not read.
        message: RefusalMessage,
    },
}

/// The refusal validate and `query run` print; plan's typed refusals become one through `From<CheckError>`.
pub struct RefusedQuery {
    /// Which kind of refusal.
    pub kind: RefusedKind,
    /// The text a person reads.
    pub message: RefusalMessage,
    /// The byte span it covers.
    pub span: QuerySpan,
    /// Where it sits.
    pub origin: Attribution,
}
/// Turns a check error into the printed refusal, byte for byte, so plan's refusals print the same way.
impl From<CheckError> for RefusedQuery;
/// What validate, lint and `query validate` print, build 139's text less its Catalog arm: Syntax "{message} at byte
/// {start}", UnknownRelation "no relation named `{message}`", Type and Invalid "{message}".
impl Display for RefusedQuery;
/// The message's text as is.
impl Display for RefusalMessage;

/// A query made from borrowed QueryView, owned QueryText or with_modules;
/// read with `modules()` and `root()`. Prints its text.
pub struct RyoQlQuery;
/// Prints the query's text.
impl Display for RyoQlQuery;
/// The modules a query or a pack may import. Made with `try_new`; `content()` says whether it is empty (the benchmark
/// tool asks it); compared with `Eq`, so lint groups rules by catalog.
pub struct QueryModuleCatalog;
/// The modules of a catalog, each parsed once; `fragments()` lends them by id for plan's expansion.
pub struct ParsedModules;
/// A module's or the root's id; made from a `QueryView`, printed with `Display`.
pub struct QuerySourceId;
/// The chain of imports a place came through; `sites()` lends it.
pub struct QueryTrace;
// The written program and fragments expose the fields listed in api.txt.
// Call, QuerySource, LetStep and ParameterDeclaration carry QuerySpan. Select and Argument use enclosing positions.
// Plan reads its fields directly, e.g. `WrittenProgram.emit_origin`, `FragmentProgram.parameters`, `SignatureColumn.kind`.
```

External syntax adapters borrow root_id(), root(), and modules().sources() in catalog key order. CatalogSource lends
the lookup name, document id and text separately. syntax::service::query_source_id_text lends the id spelling. Eq compares contents.
CatalogIdentity retains the catalog's Arc and compares and hashes its address. During one scope encoding, lint
indexes a HashMap by catalog.identity(), digesting ordered (name, document id, text) triples once per backing.
Frame that content digest after every rule's root id and text, including cache hits. Separate equal backings encode
identically. Addresses stay inside the temporary map.
Checking tests supplied membership with a private BTreeMap::contains_key
lookup, also used for with_modules collisions. Only then does expansion look up a parsed fragment.
ParsedModules::from takes the fragment map by value. SharedProgram::from takes the written program by value.
The empty parsed map is ParsedModules::default(). Each value lends its contents to the next stage.

`TryFrom<QueryView>` validates borrowed text before making shared storage. Both standalone conversions use BlankQuery
("a query is not blank"). with_modules checks BlankRootText ("root query text is blank"), BlankSourceId
("query source id is blank"), then DuplicateSourceId ("query source id `{id}` is duplicated").
QueryBundleError, SyntaxError and CheckError implement Display and Error. Direct formatting preserves the placed
message, including module parse context and root or fragment step origins. RefusedQuery keeps the structured origin
and the query-sized span separately.
The edge conversion preserves the innermost attributed QuerySpan at usize width; observation inputs use a zero span.
SyntaxError::Located prints "{message} in query source `{id}` at byte {offset}". An unread module adds "module {id}: ".
CheckError::Located prints "{error} (from `{source}` at byte {offset})".
Select and Argument use their enclosing spanned call or source.

Parse and link before resolving a requested relation. Search request.named in declaration order at that lookup.
Coalesce equal shapes. Incompatible shapes for that name return CheckError::Invalid at the whole-root QuerySpan
with message `incompatible named relation {name}`. An unused conflict cannot mask a parse, link or lookup diagnostic.
At observation binding, compare against catalog, hosted and named sources before validating columns. An exact match
returns SourceCollision through ObservationInputs.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-RYOQL-1 | `check` MUST answer a `CheckedQuery` or a placed refusal, and MUST NOT lower to a plan, judge one, or type a step's columns; plan's typed refusals MUST print through `From<CheckError> for RefusedQuery` and `Display for RefusedQuery` with today's bytes. | tests `refused_query_bytes`, `check_through_fixtures`, `front_refusal_rows` |
| REQ-RYOQL-2 | `check` MUST hand on the program it read and linked, its root id, hosted relations and declared named schemas including Span, so plan never parses the query again. | tests `checked_query_source_and_hosted`, `check_hands_on_the_parse` |
| REQ-RYOQL-3 | Lint and programs MUST use Parse for ordinary admission and have no direct dependency on Check. Except for MissingParameter and UnknownKind, a lowering refusal MUST use the injected RefusalPort to obtain the validation diagnostic. | RyoQL tests `parse_rules_and_modules` and `unread_fragment_text` cover the Parse answers. Caller routing belongs to lint. |
| REQ-RYOQL-4 | Today's front refusals MUST be kept: the same error kinds and places; an unreadable module MUST refuse its whole catalog; an unreadable rule MUST come back as `RuleProgram::Unread`, in order; an unknown parameter type MUST be refused with "no parameter type `{name}`"; a fragment parameter type MUST be read against the fragment vocabulary. | tests `unknown_parameter_type_refused`, `fragment_parameter_types_as_written`, `parse_contract`, `unread_fragment_text`, typecheck `refuses` rows; oracle-span front answers |
| REQ-RYOQL-5 | Parse outputs MUST be shareable by every worker: `Send + Sync`, no `Rc`, `RefCell` or `Cell`. | tests `shared_program_rows`, `parsed_modules_rows` |
| REQ-RYOQL-6 | The crate MUST import only `table`, `relations`, `operators` and `measure`. | Tastemaker `domain-dependencies`, `internal-package-allowlist`; `cargo tree` |

## 7. Behaviour

```gherkin
Feature: parse rules and module catalogs for the lint path

  Scenario: rules are answered in order
    Given a ParseService over the fixture Syntax
    When rules is called with three rule texts, the second unreadable
    Then it answers three RuleProgram values in the same order
    And the second is RuleProgram::Unread with the parser's message

  Scenario: a missing rule text
    Given a rule whose text is RuleText::Missing
    When rules is called
    Then that rule is RuleProgram::Unread and the parser is never called for it

  Scenario: one bad module refuses its catalog
    Given a module catalog of two modules, one of which does not read
    When modules is called
    Then it answers Err(UnreadFragment) naming that module
    And the fragment prints "module {id}: {error}"

  Scenario: a catalog is read once
    Given a counting fixture Syntax
    When modules is called for one catalog
    Then read_fragment is called once per module

Feature: check a query

  Scenario: a query that reads and checks
    Given a CheckService with fixture syntax, both catalogs and instruments
    When check is called with a valid RyoQlQuery
    Then it answers a CheckedQuery whose source is the root's id
    And whose hosted relations and parameters are those of the request and the declarations

  Scenario: check_parsed equals check
    Given one bundle and its modules parsed once
    When check and check_parsed are called with it
    Then the two CheckedQuery values are equal
    And check_parsed reads only the root

  Scenario: an unknown parameter type
    Given a query declaring a parameter of type set<>
    When check is called
    Then it answers CheckError::Invalid at the declaration's span
    And the message is "no parameter type `set<>`"

  Scenario: a fragment parameter type the fragment vocabulary does not have
    Given a module declaring a parameter of type path
    When check is called with a query importing it
    Then it answers the refusal "unsupported fragment parameter type `path`" at the declaration

  Scenario: an unknown relation
    Given an attributed step reading nothing, absent from catalog, named, hosted and observed inputs
    When check is called
    Then Located wraps UnknownRelation with the written name and span at its root or fragment origin
    And the standalone root prints "no relation named `nothing` (from `<query>` at byte 0)"

Feature: locate a kind comparison

  Scenario: exactly one comparison in a module
    Given a checked query that compares kind with a word once, in an imported module
    When locate is called with that word
    Then it answers Attribution::Located with the module's origin and the comparison's span

  Scenario: exactly one comparison in the root
    Given a checked query that compares kind with a word once, in a step of the root
    When locate is called with that word
    Then it answers Attribution::Located with the root's source id and the comparison's span

  Scenario: no place to point at
    Given a checked query with no comparison of kind with the word, or more than one
    When locate is called
    Then it answers Attribution::Unlocated

Feature: measuring points

  Scenario: every point entered and left
    Given every service built with a local instruments mock
    When the crate's fixture queries run
    And a successfully judged request is summarized once
    Then each of the 13 ryoql points is entered and left

  Scenario: unchanged answers with the local no-op kit
    Given every constructor handed the private no-op Instruments mock
    When the contract runs
    Then every contract row still passes
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf-gains row 40: the in-process lowering replaces the earlier out-of-process chain (pack preparation 8.0-8.8 to 0.093-0.095 CPU-s); the parse is in process into typed programs, no text plan | `syntax/service.rs` and the parser concepts | `Syntax::read`, `WrittenProgram` |
| row 8: pack lowered once per request (fastapi lowering and parsing 888 to 586 M instructions): modules once per catalog per round, rules once per load, each module read once | `parse/service.rs` | `Parse::modules`, `Parse::rules`, `Syntax::read_fragment` per source, `ParsedModules` shared behind a private field; rules grouped by catalog through `syntax::service::modules` and the catalog's `Eq` |
| row 1: one front end (start-up 341.3 to 317.9 ms) | Ordinary admission only parses and lowers; a refused lowering obtains its message through validation. | direct dependency rule |
| row 45: 21 rules and one fragment rewritten as per-candidate checks (19.93 to 15.00 CPU-s) | the grammar and the front checks, unchanged | `Syntax`, `Check`; the 22 texts pass `check` with the same answer |
| row 13 (upgrades section 4): parse outputs shared by workers | `parse/shared_program`, `parse/parsed_modules`, `syntax/query_source_id` | `SharedProgram`, `ParsedModules`, `QuerySourceId` are `Send + Sync` |
| bdd9c5fc54 (not in perf-gains.tsv): fragments read once each per pack | `parse/service.rs` | `read_fragment`, `ParsedModules` an `Arc` map |

| Mechanism it must not change | Why |
|---|---|
| M9, upgrades sections 2 and 4 | Execute prepares each (target, compatible load) group, including unclaimed targets. Workers share that group’s prepared plan. |
| M11, upgrades section 2 | Plan reads producers by ordinal from the same lowering. Ryoql lends shared parses. |
| M48, upgrades section 3 | Lint admits once per call. |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_ryoql` and the program total (Callgrind exclusive Ir) | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less (the crate judged alone when it is at least 1% of build 139's total, else inside the total) |
| allocator calls | same five workloads | +0.5% or less |
| zero-file start-up: dagster 299.1 ms, Django 298.0, pandas 297.8, fastapi 298.5 (orientation) | fresh reference median and noise floor per workload | candidate median ≤ reference × (1 + floor) |
| zero-file start-up: hono 27.4 ms, vite 27.4 (orientation) | fresh reference median and noise floor per workload | candidate median ≤ reference × (1 + floor) |
| zero-file start-up: ripgrep 21.7 ms, clap 21.7 (orientation) | fresh reference median and noise floor per workload | candidate median ≤ reference × (1 + floor) |
| every other cell (bar-cell rule) | build 139 re-measured in the same window, medians of three passes | no worse beyond that cell's measured noise floor |
| findings | the span oracle and the twelve workloads of `short-check.sh` | `same` for every oracle row but the named ones; 12 of 12 workloads equal |

Each module is parsed once per catalog per load. The caller upgrades use this contract from the start.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `SyntaxService::new` | `E::Instruments: Instruments` (`E: SyntaxEnv`) | edges/sdk, edges/cli |
| `ParseService::new` | `S: Syntax`, `I: Instruments` | edges/sdk, edges/cli (handed to programs' load) |
| `CheckService::new` | `E::Syntax: Syntax`, `E::Catalog: ryo_relations::Catalog + Send + Sync`, `E::Operators: ryo_operators::OperatorCatalog + Send + Sync`, `E::Instruments: Instruments` (`E: CheckEnv`) | edges/sdk, edges/cli (handed to inbound/validate and the SDK's `query run`) |

All generic, no `dyn`, no `Arc<dyn>`. `SyntaxEnv` and `CheckEnv` sit in their concept's `service.rs`;
`ParseService<S, I>` has no bound on the struct. Only the nine crate-private front concepts (the eight checks and
`operation_shapes`) are built inside `CheckService`; it hands each `&E::Catalog` and `&E::Operators` as method
arguments in place of build 139's free `relation_named`, `name` and `operator_named`.

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a factory, a `Syntax` of its own | `S: Syntax` / `E::Syntax` through `new` |
| an operator catalog or a relation catalog | `E::Operators`, `E::Catalog` through `new` |
| another crate's service, a store, scheduler or cache | none needed |
| a clock, allocator counter, tracing span, measuring kit or tool, `ryo_profile` | `Instruments` through every constructor |
| a global, static or singleton | none |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| none in this code (no `env::var`, no runtime flags in the parser or executor lowering) | nothing to replace; the parser is swappable behind `Syntax` |

RyoQL declares no Cargo features.

| Measuring point | Where | Rows in / out |
|---|---|---|
| `ryoql.parse.modules` (`ParseModules`) | `ParseService::modules` | yes: modules in, fragments out |
| `ryoql.parse.rules` (`ParseRules`) | `ParseService::rules` | yes: texts in, parsed out (an unread rule shows as in > out) |
| `ryoql.syntax.read` (`SyntaxRead`) | `SyntaxService::read` | no |
| `ryoql.syntax.fragment` (`SyntaxFragment`) | `SyntaxService::read_fragment` | no |
| `ryoql.syntax.bundle` (`SyntaxBundle`) | `SyntaxService::read_bundle` | no |
| `ryoql.syntax.root` (`SyntaxRoot`) | `SyntaxService::read_root` | no |
| `ryoql.check` (`Check`) | `CheckService::check` | no |
| `ryoql.check.parsed` (`CheckParsed`) | `CheckService::check_parsed` | no |
| `ryoql.check.link` (`CheckLink`) | `CheckService`, around linking | no |
| `ryoql.check.inputs` (`CheckInputs`) | `CheckService`, around the observation inputs | no |
| `ryoql.check.validate` (`CheckValidate`) | `CheckService`, around validation | no |
| `ryoql.check.locate` (`Locate`) | `CheckService::locate` | no |
| `ryoql.check.summary` (`CheckSummary`) | `CheckService::summary` after successful judge | no |

In parse/types.rs define private OutcomeName constants ACCEPTED, REFUSED, PARSED and UNREAD with
instrumentation::outcome_literal and the lowercase bytes of each name. Both check entries count accepted on Ok and refused on Err.
Parse::modules counts parsed or unread for the catalog result. Parse::rules counts parsed or unread per returned rule
at its batch point. Call Instruments::outcome on the corresponding typed point. Balance enter/leave on both branches.

```rust
/// Count a successful check at the entry that accepted it.
const ACCEPTED: OutcomeName = instrumentation::outcome_literal(b"accepted");
/// Count a refused check at the entry that returned the error.
const REFUSED: OutcomeName = instrumentation::outcome_literal(b"refused");
/// Count the parse result a caller can hand on to lowering.
const PARSED: OutcomeName = instrumentation::outcome_literal(b"parsed");
/// Count the parse result that carries a refusal to the loader.
const UNREAD: OutcomeName = instrumentation::outcome_literal(b"unread");
```

The points are one private enum, `RyoqlPoint` (`parse/types.rs`), with `From<RyoqlPoint> for PointName`; no `PointName(`
is
written outside `types.rs`.

Places with deliberately no point: grammar productions (lines, steps, expressions; per token); the operator word lookup
in the front checks (`OperatorCatalog::find`; per call written). Both are measured out of process, by crate.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | the older lowering (18 modules, 5,625 lines) | deleted, as domain/plan/spec.md applies it; its texts move to plan's `typing/errors.rs`; its computed-column stop and start-up items are plan's | Settled | one lowering, plan's |
| 2 | where the validate report and the kind check go | plan's; `locate` stays here as `Check::locate` | Settled | in ryoql they make a cycle with plan; in validate the lint path would import another inbound crate |
| 3 | parsing as its own step | `Parse` is a concept of its own: modules once per catalog, rules once per load | Settled | the lint path needs parsing without the checks; only edges call factories |
| 4 | `read_root` and "modules already parsed" | both kept, as two calls: `check(QueryRequest)` parses the query's modules, `check_parsed(QueryRequest, &ParsedModules)` reads only the root; `QueryRequest` has no `modules` field | Accepted | a designed contract is not dropped for having no caller; it is the room to stop re-parsing 410 rule texts at start-up (64 ms); no optional field |
| 5 | who owns a request's declared inputs | `HostedRelation` is relations'; `BoundObservationInput` and `ObservationName` are this crate's | Settled | each type with its concept; ryoql is the lowest crate every user imports |
| 6 | file length of the moved front, parser and vocabulary | each tip module is a crate-private sibling concept named for it (`binding/`, `checking/`, `expanding/`, `linking/`, `remapping/`, `rooting/`, `validation/`, `observation_inputs/`, `operation_shapes/`; the parser's parts `program_text/`, `program_line/`, `conditions/`), its `interface.rs` one `pub(crate)` trait, its service preserves mutation and refusal order using borrowed lexical and expansion state; the vocabulary split into `program`, `query_syntax`, `query_tokens`, re-exported flat | Accepted | no file over the length rule, no public item changed |
| 7 | checklist A2 (one method per use case) for a domain interface | `Parse` keeps two methods and `Check` four, each covered directly by private service tests; A2 reads several methods per use case, one trait per concept, for a domain crate | Accepted | the methods follow the callers in decision 4 |
| 8 | where the operator catalog sits | `CheckEnv::Operators`; `CheckService::new(syntax, catalog, operators, instruments)`; `SyntaxService::new(instruments)`; `CheckService` builds `operation_shapes` and hands each private concept `&E::Catalog` and `&E::Operators` | Made | a reading of the code (ledger L29): build 139's front checks look operators and relations up (validation/service.rs:256-263, syntax/service.rs:280, :293-307, :344) and its parser never does |
| 9 | where a declared parameter type is resolved | `ParameterDeclaration.kind` stays the written `TypeName`; `check` resolves the linked program's declarations after validation, refuses the first unknown one unwrapped as `Invalid` ("no parameter type `{name}`") and fills `CheckedQuery.parameters` from the same pass | Made | the code's way: a root and a fragment read the written type against different vocabularies (syntax/constants.rs:221-265, checking/service.rs:73-78); the tip resolved it in assembling/service.rs:44-52 |
| 10 | what a refusal prints | `Display for RefusedQuery` with build 139's text less the Catalog arm, `Display for RefusalMessage` the text as is | Made | the code's way (ledger L28; values program/types.rs:231-241) |
| 11 | the older lowering's only words in syntax/constants.rs and `plan_orders::OrderBound` | left behind (syntax/constants.rs:147-218, :284-291; values plan_orders) | Made | structure: their only readers are the deleted older lowering, and `dead_code = "deny"` refuses them moved |
| 12 | where `locate` places a comparison in the root | `Located` at the step's origin, root steps included; `Unlocated` only for none or more than one comparison | Made | the code's way (ledger L32): rooting/service.rs:94-112 gives every root step an origin, location.rs:41-46 reads it |
| 13 | vocabulary traits | Written names, ObservationBindingName and ObservationName support ordered collections; QueryText also defaults and orders. ParsedModules defaults to an empty map. ParameterType has Clone, Copy, Debug, PartialEq, Eq, Hash. QueryRequest and CheckedQuery support Clone, Debug, PartialEq for the contract comparison. SyntaxError adds Clone for retained UnreadFragment. The bundled values retain content ordering and hashing. WrittenTest, WrittenFunction, Linking, CatalogContent and RefusedKind use only Clone, Copy, Debug, PartialEq, Eq. UnreadQuery uses Clone, Debug, PartialEq, Eq. | Made | reading of query_tokens/types.rs, observations/types.rs:9, program/types.rs:130 and query_bindings/types.rs:58 |
| 14 | speed upgrades at build time | Ryoql supplies shared parse products from the start. The caller assignments for one lowering, one admission and worker sharing follow upgrades sections 2–4. | Accepted | Owner D7: "i thought we were aligning on moving the speed upgrades in right off the bat" |
| 15 | local test dependencies | Tests and probes mock Catalog, OperatorCatalog and Instruments locally. All test support is private. The featureless crate tests its own implementations directly. | Accepted | Owner D8: "we should just assume that contract is correct and we're just running that crate" |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| whether plan's expansion and ryoql's `expanding` (two implementations of fragment linking) agree on every pack | plan sheet | not checked |
| whether `PreparedProgram::shape(emit node)` gives exactly the headings `query run` gives today (names and order for every rule) | plan sheet, integrator | decision 1 relies on it; the 45 frozen `query run` answers prove it |
| the parse share of start-up (inside the 95-98 ms batch lowering and the 64 ms re-lowering of one observing rule) | integrator (crate bench) | not measured; no figure for bdd9c5fc54 was found |
| `price-root-split.py`'s "lower" bucket matches parse and lowering together | integrator | it must match `ryo_ryoql` and `ryo_plan` as two buckets |
| 7 Asymptote lock files keyed `crates/query_language/**` | integrator | they must be re-keyed to the new path |
| no `tm check` on the drafted names (`QuerySummary` holds `Vec<RelationName>`) | integrator (tm check) | not run on a skeleton |

## QA checklist

- [ ] Which caller needs each public operation? [Domain ownership](../../../../../../.agents/skills/ryo-domain-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Domain roles](../../PATTERN.md#closed-domain-package-inventory) · [Tastemaker rules](../../tm-entries.md#58-domain-and-injection)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
