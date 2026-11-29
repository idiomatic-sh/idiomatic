DROPPED 29 Nov (owner: "crate? delete both.")
# describe: one page

**What it does.** Answers a reader's questions about Ryo's catalog: list every relation or operator, or describe one,
including what each linked language says of a relation. It is what `tm explain`, `tm list` and `ryo relation|operator`
print.

**Where that code is today.** Four small use cases in `core` (`list_relations`, `describe_relation`, `list_operators`,
`describe_operator`: 16 files, 373 lines), a 37-line name lookup and an 11-line bridge to the operator metadata in
`core`, and the relation description types in `values` (`descriptions`). Main and the tip are the same file for file.
The new crate takes all of it and builds nothing of another crate's.

## The public API


Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// What the crate offers. The SDK and the command line each build one per request.
/// Once per request: every relation, one line each.
pub trait ListRelationsUseCase: Send + Sync { fn list_relations(&self) -> Result<ListRelationsReport, ListRelationsError>; }
/// Once per request: one relation, its columns, and what each linked language says of it.
pub trait DescribeRelationUseCase: Send + Sync {
    fn describe_relation(&self, request: DescribeRelationRequest) -> Result<DescribeRelationReport, DescribeRelationError>; }
/// Once per request: every operator a query can write, in documentation order.
pub trait ListOperatorsUseCase: Send + Sync { fn list_operators(&self) -> Result<ListOperatorsReport, ListOperatorsError>; }
/// Once per request: one operator, found by the word the reader typed.
pub trait DescribeOperatorUseCase: Send + Sync {
    fn describe_operator(&self, request: DescribeOperatorRequest) -> Result<DescribeOperatorReport, DescribeOperatorError>; }
// TM 28 Nov: the four use cases are named by their full paths; OperatorCatalogPort is this crate's port (adapter: operators).
// What goes in.
pub struct DescribeRelationRequest { pub name: RelationName }
pub struct DescribeOperatorRequest { pub name: OperatorText }   // the reader's text; it may name no operator
// What comes out.
pub struct RelationSummary { pub name: RelationName, pub summary: Holds }
pub struct RelationDescription { name, summary, pub columns: Vec<ColumnDescription>, pub languages: Vec<LanguageDescription> }
pub struct ColumnDescription { pub name: ColumnName, pub kind: ColumnKind, pub words: ColumnWords }
pub enum ColumnWords { Closed(Vec<KindWord>), AnyText }
pub struct LanguageDescription { pub name: LanguageName, pub reads: RelationReadability, pub unknowns: Vec<UnknownName> }
pub enum RelationReadability { Reads, DoesNotRead(AbsenceReason) }
pub struct OperatorSummary { pub name: OperatorName, pub summary: Purpose }
pub struct DescribeOperatorReport { pub operator: OperatorDescription }
pub enum DescribeRelationError { UnknownRelation { name }, Language { reason } }   // ListRelationsError { Language(..) }
pub enum DescribeOperatorError { UnknownOperator { name } }                        // ListOperatorsError {} never fails
```

### PORTS

```rust
// The types other crates' signatures name (full form in api.txt):
// OperatorCatalogPort
```

### FACTORIES (not a contract)

```rust
// How an edge builds them: the relation pair is handed the language port, the operator pair the operators' catalog.
impl ListRelationsUseCaseImpl { pub fn new(language: Arc<dyn LanguagePort>) -> Self; }      // same for DescribeRelation
impl ListOperatorsUseCaseImpl { pub fn new(catalog: Arc<dyn OperatorCatalogPort>) -> Self; } // same for DescribeOperator
pub fn operators<C: OperatorCatalog + Send + Sync + 'static>(catalog: C) -> impl OperatorCatalogPort;  // the port's adapter (DOMAIN 28 Nov: generic, was Box<dyn ..>)
```

The use cases hold the two ports as `Arc<dyn ..Port>` (TM 28 Nov); the operators' catalog behind the `operators` adapter is a
type parameter `C: OperatorCatalog`, never `dyn` (DOMAIN 28 Nov): an edge passes `OperatorCatalogService::new()`, a test passes a
fake. Crossed once per request, so this costs nothing.

## The contract: what it promises

1. **One request, one answer.** Each call answers one question whole; it runs no rule, reads no file and keeps nothing.
2. **A reason only when it means something.** A language either reads a relation or does not, and only "does not"
   carries a reason; a column either holds a closed set of words or any text.
3. **Only real operators answer.** `describe_operator` looks only among the operators the catalog lists, so `base`
   (and any unknown word) is `UnknownOperator`, as today, and it describes just the one it found.
4. **The words print exactly as today.** Operator names are the operators crate's typed names, printed with its own
   `word`, so `ryo operator list` is byte for byte what it is now.
5. **It defines nothing twice.** The catalog stays `relations`', what an operator says of itself stays `operators`',
   and the grammar description stays `ryoql`'s.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `describe` may depend on exactly 4 crates (`table`, `relations`, `operators`, `language`); any other import fails to build. Thread-safety (`Send + Sync` on all four use cases) is checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-describe` and `nu-hex-describe` (inside: `inbound` → `application` → `domain`/`outbound`, never back); as an inbound crate it imports domain and outbound crates and no other inbound crate. | pre-commit and CI |
| Contract tests in the crate | The 16 cases carried from today (list relations 2, describe relation 5, list operators 1, describe operator 2, name lookup 3, relation descriptions 3) and the 4 features (7 scenarios), plus 2 new: `base` is refused, and every listed operator describes by its own word. | `cargo test` |
| The gate against build 139 | No benchmark reaches this crate; the gate shows the SDK's and the command line's own tests unchanged (same expected answers) and `ryo operator list` byte-identical. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. The relation pair keeps the language port though it only lists the catalog. Settled by the review: **keep the port** and its tested failure path.
2. An operator's written name had no type. **Operators list it (`find`, `word`) and this crate uses `word`**, one lookup instead of describing all.
   Accepted 29 Nov (owner: accept all picks for now): operators list an operator's written name (`find`, `word`) and this crate uses `word`.
3. The grammar description (`ryo::query::describe`) stays in `ryoql`, and the SDK keeps building it there.
   **Leave it in `ryoql`**: re-offering it here would define a one-call use case twice.
   Accepted 29 Nov (owner: accept all picks for now): the grammar description stays in `ryoql`; the SDK keeps building it there.
4. The relation and operator counts are pinned as literals in four places each (this crate, its feature, the SDK, the
   command line), so adding one relation edits four crates. **Pin each count once, where the list is defined**; here
   the tests compare against the catalog's own length, in the documented order.
   Accepted 29 Nov (owner: accept all picks for now): each count is pinned once, where its list is defined; this crate's tests compare against the catalog's own length.
5. The operator use cases are handed the operators' catalog instead of reaching into the old engine for it.
   **Hand it in (`new(catalog)`)**: this crate builds nothing, and a test can pass a fake.
   Accepted 29 Nov (owner: accept all picks for now): the operator use cases are handed the catalog (`new(catalog)`).
6. Tastemaker's `hex-cohesion` sees two hexes here: the operator pair (over the operators' catalog) and the relation pair (over the language port) share no port, domain concept or service (row V72). The literal fixes are two crates, or a concept both pairs really use. **One crate; give the operator report its output columns as `ColumnDescription` (the type relation columns already use), so all four use cases name the one `description` concept** (needs operators' `OperatorDescription` to list its output columns; a builder checks it).
   Accepted 29 Nov (owner: accept all picks for now): one crate; the operator report gives its output columns as `ColumnDescription`, so all four use cases name the one `description` concept.

## Callers to update

Applied 28 Nov (reconcile). sdk: `LanguageDescription` (no `reason`), `RelationReadability::DoesNotRead(AbsenceReason)` and `ColumnDescription.words: ColumnWords` tags, `ryo::relation::ColumnWords` re-exported (134 items); operators: the `find` tag no longer says describe filters its answer. At the build: the cli's relation describe output (`schemas.rs:90-94`) and Tastemaker's ryo adapter (`schemas.rs:737`, `:741-744`) read `DoesNotRead(reason)` and `ColumnWords`.

Applied 28 Nov (domain reconcile): `OperatorCatalog` (the adapter factory takes a generic `C`, no `dyn`; `OperatorCatalogPort::word` added), `Describe`, `DescribeService::new(SyntaxService::new())`, `CatalogService.all()`; `src/domain/description/` takes interface `Description` (nu-hex 0.4.0).

**Full detail for a builder:** `sheet.md` (567 lines) and `api.txt` (117 lines). You don't need them to decide.
