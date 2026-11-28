# ryoql: one page

**What it does.** Reads RyoQL, the language rules are written in: turns query text into a checked program, or a
refusal a person can read with its place in the text. It does not turn the program into a plan; `plan` does.

**Where that code is today.** The crate `query_language` on the perf branch: 197 files, 20,838 lines (14,188 without
tests). About 4,700 lines are the real front (read, link, check). It also holds the plan's lowering and the kind check
(3,148 lines, which move to `plan`), and an older lowering (5,625 lines) kept only for its spanned refusals. The
executor parses rules for itself with its own copy of the front door; that moves in here.

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

```rust
// Check a query: validate, `query run` and a refused lint rule call it.
pub trait CheckUseCase: Send + Sync {
    /// Once per request: read, link and check the query; hand on everything read so nobody parses it again.
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError>;
    /// At most once per request: where the query compares `kind` with a word, for an "unknown kind" refusal.
    fn locate(&self, query: &CheckedQuery, word: QueryView<'_>) -> Attribution;
}

// Parse without checking: the lint path's front end (handed to `programs`).
pub trait ParseUseCase: Send + Sync {
    /// Once per module catalog per round: one module that does not read refuses the whole catalog.
    fn modules(&self, catalog: &QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment>;
    /// Once per load: every rule's text, answered in the order given.
    fn rules(&self, rules: &[&RuleText]) -> Vec<RuleProgram>;
}

// The grammar, for `query describe`. Once per request.
pub trait DescribeUseCase { fn describe(&self) -> Result<DescribeReport, DescribeError>; }
// What it must be handed: the parser (winnow) and the catalog of relations.
pub trait SyntaxPort  { fn read(..); fn read_bundle(..); fn read_root(..); fn read_fragment(..); fn grammar(&self) -> Grammar; }
pub trait CatalogPort { fn relations(&self) -> Result<Relations, CatalogError>; }

// How an edge builds it, once: syntax::winnow(), catalog::language(), then
// CheckUseCaseImpl::new(syntax, catalog), ParseUseCaseImpl::new(syntax), DescribeUseCaseImpl::new(syntax).

// What goes in and comes out.
pub struct QueryRequest { text: RyoQlQuery, hosted: Vec<HostedRelation>, observations: .., modules: ParsedModules }
pub struct CheckedQuery { root, modules, linked, parameters, observations, reads, operators, outcome: Checked }
pub enum Checked { Lowered { headings, steps }, Deferred(CheckError) }
pub enum RuleText { Written(QueryText), Missing }
pub enum RuleProgram { Parsed(SharedProgram), Unread(UnreadQuery) }   // SharedProgram: the one parse, shared, behind a private field
pub enum Attribution { Located(QueryOrigin), Unlocated }
// A query a user makes (the SDK re-exports these).
pub struct RyoQlQuery { .. }          // TryFrom<QueryText>, with_modules(QueryView, QueryView, &catalog), modules() -> &QueryModuleCatalog
// TM 28 Nov: every error text is a RefusalMessage, a relation name a RelationName; no String, usize, tuple or Arc in a public line
pub struct QueryModuleCatalog { .. }  // try_new(..), content(), identity(), sources()
pub enum CheckError { Syntax{..}, UnknownRelation{..}, Type{..}, Invalid{..}, Located{..}, ObservationInputs{..}, Catalog{..} }
// Plus the RyoQL vocabulary moved in whole from `values` (program, syntax, tokens, bindings).
```

The ports are `dyn` (`Arc<dyn SyntaxPort>`): each call is a whole parse, never per file, so the indirection is free.

## The contract: what it promises

1. **Text in, checked query or a placed refusal out.** It never lowers to a plan or judges one; that is `plan`'s.
2. **Parsed once.** `check` hands on the program it read and linked, so `plan` never parses the query again.
3. **The lint path never runs the checks.** It calls `modules` and `rules` only; `check` stays off it.
4. **Today's refusals are kept**: same error kinds and places, an unreadable module refuses its whole catalog, and an
   unreadable rule comes back as `Unread`, in order.
5. **Parsed results can be shared by every worker** (`Arc`, no `Rc` or `RefCell`).
6. **It imports nothing above it**: only `table`, `relations` and `operators`.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `ryoql` may depend on exactly 3 crates (`table`, `relations`, `operators`); any other import, including today's edges to `plan`, `matching` and `language`, fails to build. `Send`/`Sync` on the parse results is checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-ryoql` and `nu-hex-ryoql` (inside: `inbound` → `application` → `domain`/`outbound`, never back); `grammar-lists-every-parser` (the grammar names every parser); `relation-columns-by-name`. | pre-commit and CI |
| Contract tests in the crate | Carried: syntax 3 tests (28 rows), catalog 3, describe 1 and its scenario, the front's harnesses. Restated against `check`: typecheck's 3 tests and 2 scenarios (10 refusal rows and the failing-catalog row). New: a `ParseUseCase` contract (a bad module fails its catalog, order kept, an unread rule reported, a catalog read once per round); a parameter-kind row table; a `locate` row table (one place, two places, in a module); a seam test that `check` does not parse twice. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure more than 0.5% worse; instructions in this crate no more than 0.2% worse. | once, at the end of the build |

## Your decisions (my pick in bold)

1. The older lowering (5,625 lines) is a second lowering beside the plan's, but today it is the only source of the
   33 refusals that point at a place in the text. **Keep it private for this build, for those refusals only; one
   tracked bead adds places to the plan's refusals and deletes it.** If you rule "no half-way state", that bead joins
   this build.
2. Where the validate report and the kind check go: in ryoql they make a loop with `plan`. **Both go to `plan`;
   the glob/prefix/regex comparison goes to `operators`; only "where is this word written" (`locate`) stays here.**
3. Should parsing for the lint path be ryoql's own use case instead of the executor parsing for itself? **Yes,
   `ParseUseCase` with two calls, so the caller keeps one catalog's answer for the whole round, as today.**
4. `read_root` and "modules already parsed" in the request have no caller today, but they are the room to stop
   re-parsing 410 rule texts at Python start-up (64 ms). **Keep both. And, by your "no optional" rule, not as a field
   that is empty when absent: two calls, `check(query)` and `check_parsed(query, &modules)`.**
5. Which crate owns the request's declared inputs. **Hosted relations to `relations`; observations and the request
   itself to ryoql.**

## Callers to update

Applied 28 Nov (reconcile). validate: `UnknownKind.origin: Attribution` (already on its listing; its sheet's section 2 quotes main); sdk: re-exports `ryo::query::Attribution`; at the build, the SDK's `Some`/`None` match on the origin goes.

**Full detail for a builder:** `sheet.md` (521 lines) and `api.txt` (172 lines). You don't need them to decide.
