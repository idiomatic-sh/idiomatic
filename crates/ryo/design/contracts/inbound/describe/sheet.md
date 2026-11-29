DROPPED 29 Nov (owner: "crate? delete both.")
# inbound/describe
STATUS: drafted (28 Nov 2026; bead ryo-fmx3.1.13.23.4.20). Not reviewed, not agreed.
Revised after review.md (28 Nov): decisions 1 (keep the language port) and 2 (a typed written operator name, which is
the review's `Join` fix) are settled as the review resolved them; `OperatorSummary.name` takes operators' `OperatorName`.
Adversarial review (28 Nov): the operator pair is bounded `Send + Sync`, a reader's text resolves only to an operator
the catalog lists (never `base`), owners and imports are corrected, and the build waits on operators adding
`OperatorName::{named, word}` (adversarial-review.md; changed lines say "ADV").
System review (28 Nov): item 1 is met (the word listed, `ryo_operators::OperatorCatalog::word` since DOMAIN 28 Nov, and the lookup, now `OperatorCatalog::find -> OperatorLookup`; the words byte-identical), item 3 (`RelationAnswer` fields) stays on the language sheet as open; nothing in this listing changed.
Owner, 28 Nov, no Option ("optional is moronic"): a language's absence reason lives only in
`RelationReadability::DoesNotRead(AbsenceReason)`, a column's words are `ColumnWords::{Closed, AnyText}`, and the
operator lookup matches text against each listed operator's word instead of `OperatorName::named` (section 5d).

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). Build 133 (f0219b3b3)
was not needed: the concept is the same on main and the tip, file for file. Every path below is in
`/workspaces/idiomatic-public-benchmark`, read with `git -C ... show "REV:PATH"`. A quote is one line, two spaces,
`@REV:PATH:LINE`. The listing is `api.txt` beside this sheet.

## 1. Owns
Ryo's catalog as a reader sees it: each relation (with what every linked language says of it) or operator, listed
whole or described one at a time.

One thing: the reader's view of the catalog. The catalog itself is domain/relations'; what an operator says of itself
is domain/operators'; the RyoQL grammar is domain/ryoql's `Describe` (decision 3). This crate turns those into
the four answers `tm explain`, `tm list` and `ryo relation|operator list|describe` print. It runs no rule and reads no
file, so it is off every path the benchmarks time.

## 2. On main (f4ae3bd802)

**Where.** Four use cases in `core`, one domain helper in `core`, one application service in `core`, and the relation
description types in `values`:

| Place | Files (without tests) | Lines |
|---|---|---|
| `crates/ryo/crates/core/src/inbound/use_cases/{list_relations, describe_relation, list_operators, describe_operator}/` | `interface.rs`, `types.rs`, `errors.rs`, `use_case.rs` each (16) | 373 |
| `crates/ryo/crates/core/src/domain/relation_lookup/` | `service.rs`, `errors.rs` | 37 |
| `crates/ryo/crates/core/src/application/metadata/service.rs` | the `kernel_metadata()` bridge, plus main's `RunDecisions` bridge (not this concept) | 56 |
| `crates/ryo/crates/values/src/domain/descriptions/` | `types.rs` (189), `service.rs` (52), `constants.rs` (36): the relation half is this concept's, the operator half the operators', the grammar half ryoql's | 277 |

**The contract, word for word.** Four use-case traits:
```
pub trait ListRelationsUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/list_relations/interface.rs:7
fn list_relations(&self) -> Result<ListRelationsReport, ListRelationsError>;  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/list_relations/interface.rs:13
pub trait DescribeRelationUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/describe_relation/interface.rs:7
fn describe_relation(  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/describe_relation/interface.rs:13
pub trait ListOperatorsUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/list_operators/interface.rs:7
fn list_operators(&self) -> Result<ListOperatorsReport, ListOperatorsError>;  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/list_operators/interface.rs:13
pub trait DescribeOperatorUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/describe_operator/interface.rs:7
fn describe_operator(  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/describe_operator/interface.rs:13
```
(`describe_relation(&self, request: DescribeRelationRequest) -> Result<DescribeRelationReport, DescribeRelationError>`
and `describe_operator(&self, request: DescribeOperatorRequest) -> Result<DescribeOperatorReport, DescribeOperatorError>`
run over lines 13 to 16 of their files.)

Their types and errors:
```
pub struct ListRelationsReport {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/list_relations/types.rs:7
pub struct DescribeRelationRequest {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/describe_relation/types.rs:8
pub struct DescribeRelationReport {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/describe_relation/types.rs:15
pub struct ListOperatorsReport {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/list_operators/types.rs:7
pub struct OperatorSummary {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/list_operators/types.rs:14
pub struct DescribeOperatorRequest {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/describe_operator/types.rs:8
pub struct DescribeOperatorReport {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/describe_operator/types.rs:15
pub enum ListRelationsError {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/list_relations/errors.rs:7
Language(#[from] LanguageError),  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/list_relations/errors.rs:10
pub enum DescribeRelationError {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/describe_relation/errors.rs:5
pub enum ListOperatorsError {}  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/list_operators/errors.rs:5
pub enum DescribeOperatorError {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/describe_operator/errors.rs:5
```
`DescribeRelationError` has `UnknownRelation { name: String }` and `Language { reason: String }`;
`DescribeOperatorError` has `UnknownOperator { name: String }`. Note the two relation errors carry the same failure two
ways: `ListRelationsError::Language` wraps core's `LanguageError`, `DescribeRelationError::Language` its text.

The relation description types the reports carry, from `values`:
```
pub struct RelationSummary {  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:62
pub struct RelationDescription {  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:25
pub struct LanguageDescription {  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:38
pub struct ColumnDescription {  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:51
pub enum RelationReadability {  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:16
pub struct AbsenceReason(pub Box<str>);  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:8
pub struct ColumnKind(pub Box<str>);  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:12
pub fn summarize(relation: Relation) -> RelationSummary {  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/service.rs:23
pub fn describe(relation: Relation) -> RelationDescription {  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/service.rs:32
```
and the text names the requests carry:
```
pub struct RelationName(pub Box<str>);  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:130
pub struct OperatorName(pub Box<str>);  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:71
pub struct OperatorDescription {  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:100
pub struct Purpose(pub Box<str>);  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:75
```

**Public items: 27** in core (per use case: trait, method, report, error, `*UseCaseImpl`, `new`; plus the two requests
and `OperatorSummary`), plus 9 in `values::descriptions` that only this concept reads (the 7 relation types above and
`summarize`, `describe`). The modules are public: `pub mod describe_operator;` and the three others in
`core/src/inbound/use_cases.rs`, under `pub mod inbound;` in `core/src/lib.rs`.

**Who implements it.** One implementation each, in `core`:
```
pub fn new(language: Arc<dyn LanguagePort>) -> Self {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/list_relations/use_case.rs:27
pub fn new(language: Arc<dyn LanguagePort>) -> Self {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/describe_relation/use_case.rs:36
pub struct ListOperatorsUseCaseImpl;  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/list_operators/use_case.rs:11
pub struct DescribeOperatorUseCaseImpl;  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/describe_operator/use_case.rs:11
```
The relation pair asks core's language port for the catalog and, for describe, each linked language's answer:
```
pub trait LanguagePort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/language/interface.rs:17
fn relations(&self) -> Result<RelationList, LanguageError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/language/interface.rs:23
fn supports(&self, relation: Relation) -> Answers;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/language/interface.rs:35
Ok(RelationList(all().to_vec()))  @f4ae3bd802:crates/ryo/crates/core/src/outbound/language/adapters/use_case/adapter.rs:110
```
so the real adapter's `relations` never fails: it is the relations crate's `all()`. The name is resolved by
```
pub(crate) fn resolve(  @f4ae3bd802:crates/ryo/crates/core/src/domain/relation_lookup/service.rs:16
```
over `relation_named`. The operator pair asks the kernel through a crate-private bridge:
```
pub(crate) fn kernel_metadata() -> impl MetadataUseCase {  @f4ae3bd802:crates/ryo/crates/core/src/application/metadata/service.rs:20
fn operators(&self) -> &'static [QueryOperator];  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/metadata/interface.rs:132
fn describe(&self, operator: QueryOperator) -> OperatorDescription;  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/metadata/interface.rs:134
pub fn describe(operator: QueryOperator) -> OperatorDescription {  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/operator/constants.rs:47
```
(`MetadataUseCase` has 23 methods on main; these two are the only ones this concept calls.)

**Who calls it.** Two edges, each composing the same use cases itself:
- the SDK, `crates/ryo/crates/sdk/src/resources/{relation/{list,describe}, operator/{list,describe}}/` (composition,
  entry, schemas; 3 files each, 12 files), behind four of the five public functions:
```
pub fn ryo::operator::describe(ryo::operator::DescribeRequest) -> core::result::Result<ryo::operator::DescribeReport, ryo::operator::DescribeError>  @f4ae3bd802:crates/ryo/crates/sdk/api.txt:2510
pub fn ryo::operator::list() -> core::result::Result<ryo::operator::ListReport, ryo::operator::ListError>  @f4ae3bd802:crates/ryo/crates/sdk/api.txt:2511
pub fn ryo::query::describe() -> core::result::Result<ryo::query::DescribeReport, ryo::query::DescribeError>  @f4ae3bd802:crates/ryo/crates/sdk/api.txt:3283
pub fn ryo::relation::describe(ryo::linter::Languages, ryo::relation::DescribeRequest) -> core::result::Result<ryo::relation::DescribeReport, ryo::relation::DescribeError>  @f4ae3bd802:crates/ryo/crates/sdk/api.txt:3668
pub fn ryo::relation::list() -> core::result::Result<ryo::relation::ListReport, ryo::relation::ListError>  @f4ae3bd802:crates/ryo/crates/sdk/api.txt:3669
```
  The fifth, `query::describe`, composes ryoql's `Describe` directly, not core.
- the command line, `crates/ryo/cli/src/resources/{relation,operator}/{list,describe}/` (command, composition,
  schemas; 12 files) and `crates/ryo/cli/src/outcome/remedy.rs` (one `Remedy` per error). It does NOT go through the
  SDK for these: the same use case has two composition paths today. The command line has no `query describe`.
- **The one product caller** of the SDK functions is Tastemaker's analysis adapter, behind `AnalysisPort::{relations,
  relation, operators, operator, grammar}` for `tm explain` and `tm list`. On main it sits at lines 132 to 191:
```
let listed = ryo::relation::list().map_err(engine)?;  @f4ae3bd802:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:132
let described = ryo::relation::describe(  @f4ae3bd802:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:150
let listed = ryo::operator::list().map_err(engine)?;  @f4ae3bd802:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:165
let described = ryo::operator::describe(ryo::operator::DescribeRequest {  @f4ae3bd802:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:179
let described = ryo::query::describe().map_err(engine)?;  @f4ae3bd802:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:191
```
  The plan (8.2, 11) gives `adapter.rs:161-220` for both revisions; that range is the tip's only. Correction recorded.
- No benchmark, language crate, Asymptote or tool names any of it (`git grep` over `crates/ryo/crates/benchmark`,
  `benchmark_contracts`, `languages`, `tools`, `crates/asymptote` at both revisions: no hit).

**Proof on main.**

| Where | `#[test]` | case rows | scenarios (feature rows) |
|---|---|---|---|
| core `list_relations/use_case_test.rs` | 2 | 2 (`lists_every_relation_ryo_owns` pinned at 77, `fails_when_language_port_fails`) | 2 (succeeds 1, refuses 1) |
| core `describe_relation/use_case_test.rs` | 3 | 5 (`describes_one_relation`, `says_which_linked_language_does_not_read_it`, `a_relation_the_engine_gives_is_read_by_no_language`, `unknown_relation_is_refused`, `fails_when_language_port_fails`) | 2 |
| core `list_operators/use_case_test.rs` | 1 | 1 (`lists_every_operator_in_documentation_order`, pinned at 26) | 1 |
| core `describe_operator/use_case_test.rs` | 2 | 2 (`describes_one_operator`, `unknown_operator_is_refused`) | 2 |
| core `domain/relation_lookup/service_test.rs` | 2 | 3 | 0 |
| core `application/metadata/service_test.rs` | 1 | 1 | 0 |
| values `descriptions/service_test.rs` | 1 | 3 (all three about relation descriptions) | 0 |
| **concept total** | **12** | **17** | **7** (4 features, run by `core/tests/bdd.rs`) |
| SDK `resources/{relation,operator}/*/{entry,schemas}_test.rs` (8 files) | 12 | 13 | 0 |
| CLI `resources/{relation,operator}/*/{command,schemas}_test.rs` (8 files) | 12 | 16 | 0 |

The SDK and command-line tests are those edges' own (their sheets), counted here because they are what proves the
calls end to end.

**Tastemaker entries that name it.** None by name. It is covered by `crate-core` and `nu-hex-core`
(`crates/ryo/tastemaker.toml`, all of `crates/core`), `nu-hex-values`, `crate-layers` and `edges-apart`; and, from the
Tastemaker side, by the rule that pins which SDK names Tastemaker may use, which lists all five functions and their
request, report and error types (see section 3).

## 3. On the perf branch (2a207464c)

**Unchanged in shape.** The same files at the same paths; `git diff --stat f4ae3bd802 2a207464c` over the four use
case folders, `relation_lookup`, the SDK's `relation`, `operator` and `query/describe` resources and ryoql's `describe`
touches only test files (section 4). Every quote of section 2 under `core/src/inbound/use_cases/` holds at the tip at
the same line:
```
pub trait ListRelationsUseCase: Send + Sync {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/list_relations/interface.rs:7
fn list_relations(&self) -> Result<ListRelationsReport, ListRelationsError>;  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/list_relations/interface.rs:13
pub trait DescribeRelationUseCase: Send + Sync {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_relation/interface.rs:7
pub trait ListOperatorsUseCase: Send + Sync {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/list_operators/interface.rs:7
pub trait DescribeOperatorUseCase: Send + Sync {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_operator/interface.rs:7
pub struct ListRelationsReport {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/list_relations/types.rs:7
pub struct DescribeRelationRequest {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_relation/types.rs:8
pub struct DescribeRelationReport {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_relation/types.rs:15
pub struct ListOperatorsReport {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/list_operators/types.rs:7
pub struct OperatorSummary {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/list_operators/types.rs:14
pub struct DescribeOperatorRequest {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_operator/types.rs:8
pub struct DescribeOperatorReport {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_operator/types.rs:15
pub enum ListRelationsError {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/list_relations/errors.rs:7
pub enum DescribeRelationError {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_relation/errors.rs:5
pub enum ListOperatorsError {}  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/list_operators/errors.rs:5
pub enum DescribeOperatorError {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_operator/errors.rs:5
pub fn new(language: Arc<dyn LanguagePort>) -> Self {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/list_relations/use_case.rs:27
pub fn new(language: Arc<dyn LanguagePort>) -> Self {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_relation/use_case.rs:36
pub fn new() -> Self {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/list_operators/use_case.rs:16
pub fn new() -> Self {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_operator/use_case.rs:16
```
**Public items: 27**, the same 27. Lines: the same 373 in the four use cases and 37 in `relation_lookup`; the metadata
service is 11 lines (section 4).

**The interface actually called.** The operator pair still goes through the bridge, now over a 2-method trait:
```
pub(crate) fn kernel_metadata() -> impl MetadataUseCase {  @2a207464c:crates/ryo/crates/core/src/application/metadata/service.rs:9
let operators = kernel_metadata()  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/list_operators/use_case.rs:23
kernel_metadata()  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_operator/use_case.rs:26
pub trait MetadataUseCase {  @2a207464c:crates/ryo/crates/execution/src/inbound/use_cases/metadata/interface.rs:11
fn operators(&self) -> &'static [QueryOperator];  @2a207464c:crates/ryo/crates/execution/src/inbound/use_cases/metadata/interface.rs:13
fn describe(&self, operator: QueryOperator) -> OperatorDescription;  @2a207464c:crates/ryo/crates/execution/src/inbound/use_cases/metadata/interface.rs:15
pub fn describe(operator: QueryOperator) -> OperatorDescription {  @2a207464c:crates/ryo/crates/execution_domain/src/domain/operator/constants.rs:17
```
The relation pair calls the port's two methods, and **they are that port pair's only callers on the tip** (`git grep
'\.relations()'` and `'\.supports('` over `crates/ryo/*.rs` without tests: the two use cases, plus ryoql's own
`CatalogPort::relations` on the tip, a different trait, which the draft removes: ryoql reads relations' `Catalog`, DOMAIN 28 Nov):
```
.relations()?  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/list_relations/use_case.rs:36
.supports(relation)  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_relation/use_case.rs:66
fn relations(&self) -> Result<RelationList, LanguageError>;  @2a207464c:crates/ryo/crates/core/src/outbound/language/interface.rs:21
fn supports(&self, relation: Relation) -> Answers;  @2a207464c:crates/ryo/crates/core/src/outbound/language/interface.rs:39
Ok(RelationList(all().to_vec()))  @2a207464c:crates/ryo/crates/core/src/outbound/language/adapters/use_case/adapter.rs:75
```

**Callers.** The same two edges. The SDK builds a language port with no language to list relations:
```
Arc::new(language::factory::use_case(Vec::new())),  @2a207464c:crates/ryo/crates/sdk/src/resources/relation/list/composition.rs:30
pub fn list() -> Result<ListReport, ListError> {  @2a207464c:crates/ryo/crates/sdk/src/resources/relation/list/entry.rs:14
pub fn describe(  @2a207464c:crates/ryo/crates/sdk/src/resources/relation/describe/entry.rs:15
pub fn list() -> Result<ListReport, ListError> {  @2a207464c:crates/ryo/crates/sdk/src/resources/operator/list/entry.rs:14
pub fn describe(request: DescribeRequest) -> Result<DescribeReport, DescribeError> {  @2a207464c:crates/ryo/crates/sdk/src/resources/operator/describe/entry.rs:14
pub fn describe() -> Result<DescribeReport, DescribeError> {  @2a207464c:crates/ryo/crates/sdk/src/resources/query/describe/entry.rs:15
let syntax = Arc::new(ryo_query_language::outbound::syntax::factory::winnow());  @2a207464c:crates/ryo/crates/sdk/src/resources/query/describe/composition.rs:27
```
The command line does the same, and names the operator use case as a unit-struct literal:
```
service: ListRelationsUseCaseImpl::new(Arc::new(language::factory::use_case(Vec::new()))),  @2a207464c:crates/ryo/cli/src/resources/relation/list/composition.rs:28
service: DescribeRelationUseCaseImpl::new(Arc::new(crate::languages::linked())),  @2a207464c:crates/ryo/cli/src/resources/relation/describe/composition.rs:27
service: ListOperatorsUseCaseImpl,  @2a207464c:crates/ryo/cli/src/resources/operator/list/composition.rs:24
impl Remedy for ryo_core::inbound::use_cases::list_relations::errors::ListRelationsError {  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:101
impl Remedy for ryo_core::inbound::use_cases::describe_relation::errors::DescribeRelationError {  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:109
impl Remedy for ryo_core::inbound::use_cases::list_operators::errors::ListOperatorsError {  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:118
impl Remedy for ryo_core::inbound::use_cases::describe_operator::errors::DescribeOperatorError {  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:124
```
The SDK's five functions, unchanged from main:
```
pub fn ryo::operator::describe(ryo::operator::DescribeRequest) -> core::result::Result<ryo::operator::DescribeReport, ryo::operator::DescribeError>  @2a207464c:crates/ryo/crates/sdk/api.txt:2477
pub fn ryo::operator::list() -> core::result::Result<ryo::operator::ListReport, ryo::operator::ListError>  @2a207464c:crates/ryo/crates/sdk/api.txt:2478
pub fn ryo::query::describe() -> core::result::Result<ryo::query::DescribeReport, ryo::query::DescribeError>  @2a207464c:crates/ryo/crates/sdk/api.txt:3252
pub fn ryo::relation::describe(ryo::linter::Languages, ryo::relation::DescribeRequest) -> core::result::Result<ryo::relation::DescribeReport, ryo::relation::DescribeError>  @2a207464c:crates/ryo/crates/sdk/api.txt:3637
pub fn ryo::relation::list() -> core::result::Result<ryo::relation::ListReport, ryo::relation::ListError>  @2a207464c:crates/ryo/crates/sdk/api.txt:3638
```
and Tastemaker's adapter, the one product caller:
```
let listed = ryo::relation::list().map_err(engine)?;  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:161
let described = ryo::relation::describe(  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:179
let listed = ryo::operator::list().map_err(engine)?;  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:194
let described = ryo::operator::describe(ryo::operator::DescribeRequest {  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:208
let described = ryo::query::describe().map_err(engine)?;  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:220
```
with Tastemaker's own pin on the SDK names it may use (all five functions, `DescribeRequest`, `DescribeError`,
`RelationDescription`, `Reading`, `OperatorDescription`, `Requirement`, `DescribeReport`, `RelationName`,
`OperatorName`):
```
{ rule = "idiomatic.arch/library-surface", include = ["**"],  @2a207464c:crates/tastemaker/tastemaker.toml:10
```

**Proof at the tip.** The same 12 `#[test]`, 17 case rows and 7 scenarios as main; the pins read 80 relations and 34
operators. The four features still run from `core/tests/bdd.rs` (`mod describe_operator;` at `:4`, `mod list_relations;`
at `:13`). SDK 12 / 13 and CLI 12 / 16, as main.

**Tastemaker entries.** As main: `crate-core`, `nu-hex-core`, `nu-hex-values`, `crate-layers`, `edges-apart`, and
Tastemaker's `library-surface` pin above.

## 4. What changed between them

**Added, removed, changed in the concept: nothing in a signature.** `git diff --stat` over every path of section 2:

| File | Change | Commit (date) | Why |
|---|---|---|---|
| `core/.../list_relations/{use_case_test.rs, acceptance.feature}`, SDK `relation/list/entry_test.rs` | the pinned relation count 77 -> 79 -> 80 | `9253e01271` "the pinned catalog size is 79: binding-resolution and lookup-scope were added without it", `baee62831b`, `d9b560788f` "the relation count is pinned at 80", merged by `3e68ba623e` (all 11-26) | relations were added to the catalog |
| `core/.../list_operators/{use_case_test.rs, acceptance.feature}` | the pinned operator count 26 -> 34 and the documented order (`as-of`, `group-min`, `group-max`, `group-ordinal`, `follow`, `order`, `prefixes`, `subtree-class`) | `aa01a7d03b` / `a660a24c08` (11-20), `e21cc5c651` (11-27) | operators were added to RyoQL |
| `core/src/application/metadata/service.rs` | 56 -> 11 lines: main's `impl RunDecisions for Metadata` bridge (8 methods, the old engine's run decisions) deleted; `kernel_metadata()` kept | `6768fafa46` (11-20) added to it, `ff4533b99a` "the old engine arms are deleted" (11-26) removed it | the old engine went; the bridge is not this concept's (the execute and programs sheets carry run decisions) |
| `execution/.../metadata/interface.rs` | `MetadataUseCase` 23 methods -> 2 (`operators`, `describe`) | stage 1 deletions | the 21 others were the old engine's; the two this concept calls survive |
| `values/.../descriptions/types.rs` | +30 lines: `FieldWord`, `FixedName`, two fields on `KindVocabulary` | (executor's kind check) | not this concept: the kind vocabulary is the plan's and language's |

**Lost that should not have been: nothing of this concept.** Its 12 tests, 17 rows and 7 scenarios are all at the tip.
What the stage-1 deletions took from `MetadataUseCase` belongs to the operators, execute and programs sheets.

## 5. The drafted public interface

The listing is `api.txt` beside this sheet: **35 public items plus 8 enum variants**. 18 lines are `[main]`, 22 are
`[changed]` (9 of them the 7 types moved from `values`), 3 are `[new]` (`ColumnWords` and its two variants, owner 28
Nov). Nothing here is agreed.

**The claim it starts from.** Appendix A 3.18 (`PLAN.md:1446-1456`) lists the four traits, "plus ryoql's
`Describe` for the grammar", with operator descriptions from `OperatorsItem::describe`. Checked against the
code: the four traits are right, word for word on both revisions. Two corrections: (a) the operators sheet drafted
`OperatorCatalog { operators, describe }` (the tip's `MetadataUseCase` moved to its owner), not `OperatorsItem::describe`,
so this crate is handed that; (b) the grammar is NOT re-offered here (decision 3).

### 5a. The calls it offers (all `[main]`)

The four traits and their four methods exactly as quoted in section 2, with `Send + Sync` kept. The request and report
shapes are main's. One pair of errors keeps main's inconsistency (`ListRelationsError::Language(LanguageError)` against
`DescribeRelationError::Language { reason: String }`): both are matched by the command line's `remedy.rs`, and making
them one is not worth a change to two edges; noted in section 11.

### 5b. What is handed in

No port of its own. The relation pair is handed outbound/language's `LanguagePort` (that listing keeps
`relations` and `supports` as `[main]`); the operator pair is handed domain/operators' `OperatorCatalog`.

### 5c. How it is built (the 8 `[changed]` constructor lines)

```
pub struct ListRelationsUseCaseImpl<L: LanguagePort>         @new
pub fn new(language: L) -> Self                              @new
pub struct DescribeRelationUseCaseImpl<L: LanguagePort>      @new
pub fn new(language: L) -> Self                              @new
pub struct ListOperatorsUseCaseImpl<C: OperatorCatalog + Send + Sync>       @new
pub fn new(catalog: C) -> Self                               @new
pub struct DescribeOperatorUseCaseImpl<C: OperatorCatalog + Send + Sync>    @new
pub fn new(catalog: C) -> Self                               @new
```
- (ADV) The operator pair's bound carries `Send + Sync`: the four use-case traits keep main's `Send + Sync` supertrait,
  and operators' `OperatorCatalog` has none (operators api.txt:25), so `impl<C: OperatorCatalog> ListOperatorsUseCase for
  ListOperatorsUseCaseImpl<C>` would not compile. `OperatorCatalogService` is a unit struct; no caller pays anything.
- The relation pair: main's `new(language: Arc<dyn LanguagePort>)` (quoted in section 2) becomes generic over the
  port, as inbound/validate's draft made its use case generic over its two. Crossed once per request, so this is for
  one rule ("generics, not `dyn`") and costs nothing; an edge passes `Languages` (the language listing's type that
  implements the port) instead of `Arc::new(...)`.
- The operator pair: main's `new()` held nothing and called core's crate-private `kernel_metadata()`, which names
  execution's `MetadataUseCaseImpl` inside an application service. With `core` and `execution` gone, the catalog is
  handed in by the edge that composes (`ryo_operators::OperatorCatalogService::new()`, on the operators listing), so this
  crate builds nothing of another crate's (decision 5).

### 5d. The types (7 moved from `values`; the names inside them)

- `RelationSummary`, `RelationDescription`, `LanguageDescription`, `ColumnDescription`, `ColumnKind`,
  `RelationReadability`, `AbsenceReason` move from `values::descriptions` (quoted in section 2), with their fields
  unchanged except the two below. Their only users at the tip are this concept's use cases, the SDK and the command line (`git grep -l` per name at
  `2a207464c`: core, sdk, cli and values only), so they belong with the concept, not in a shared vocabulary.
- Inside them, the names other sheets own: `RelationName` and `KindWord` become `ryo_relations::` (as the ryoql, plan,
  programs and validate listings write them; neither is on the relations listing yet: section 11); `Holds` and
  `UnknownName` are the relations listing's; `ColumnName` is the table listing's (that line is UNPROVEN until the
  table spike passes); `LanguageError` is the language listing's; (ADV) `LanguageName` is the relations listing's
  (`ryo_relations::LanguageName`, relations api.txt:190), as api.txt's `LanguageDescription` line already wrote.
- (OWNER 28 Nov, no Option) **Two fields that were sometimes empty become enums.** At the tip a language that reads a
  relation still carries a reason, the empty string, and the command line turns it back into an `Option<String>`:
```
reason: (!reads).then(|| language.reason.0.to_string()),  @2a207464c:crates/ryo/cli/src/resources/relation/describe/schemas.rs:94
```
  So `LanguageDescription.reason` goes and the reason moves into the variant: `RelationReadability::{Reads,
  DoesNotRead(AbsenceReason)}`, built straight from the language's `Absence::{Reads, Because(reason)}`. Tastemaker
  already reads it this way (`Reading::Absent(CatalogName(language.reason.0))`, its `ryo/schemas.rs:744`). Likewise
  `ColumnDescription.words: Vec<KindWord>` was "empty when it holds any text"; it becomes `ColumnWords::{Closed(Vec<
  KindWord>), AnyText}`, one variant per case of the relations' `Vocabulary::{Closed, Open}` it is built from
  (`values/.../descriptions/service.rs`, `describe`).
- `DescribeOperatorReport { operator: ryo_operators::OperatorDescription }`: `OperatorDescription` is on the operators
  listing; `OperatorSummary.summary` is its `Purpose`, which is not on that listing yet.
- `OperatorSummary.name` is operators' `OperatorName`, the typed written name of an operator (review B, "Join": it keeps
  `Join` as a written name with no kernel, and describe decision 2 is the same fix). Main's type was values'
  `pub struct OperatorName(pub Box<str>);` (quoted in section 2). `DescribeOperatorRequest.name` stays `Box<str>`: a
  reader's text is not yet an operator; the use case finds the listed operator whose word it is and answers
  `UnknownOperator` when there is none. Decision 2.
- (ADV; OWNER 28 Nov, no Option) The resolution looks only among `catalog.operators()`, for the one whose
  word (`catalog.word(name)`, DOMAIN 28 Nov: `OperatorCatalog::word` passed through the port; was `OperatorName::word`) equals the text, then calls `catalog.describe` for that one alone. The earlier draft called
  `OperatorName::named(&str) -> Option<OperatorName>` and filtered by the list; the owner's no-Option rule drops that
  call here (operators' lookup is now `OperatorCatalog::find(OperatorWord) -> OperatorLookup { Named, Unknown }`, kept for the
  parser; reconcile 28 Nov: describe calls neither, its own match on `word` among the listed operators stands). `OperatorName` has 35 names (the 34 a query writes plus `Base`, operators api.txt:118)
  and the tip looks only among the 34:
```
pub const OPERATORS: [QueryOperator; 34] = [  @2a207464c:crates/ryo/crates/values/src/domain/query_operators/constants.rs:14
```
  so `ryo operator describe base` stays `UnknownOperator` and `OperatorCatalog::describe` is never asked for `Base`.
- (ADV) **Build precondition (met by the system review for `word`; `named` no longer needed here).** The written word of an operator is on no listing. Today it is two crate-private
  functions of query_language, and the tip's describe matches text against text:
```
pub(crate) fn operator_name(operator: QueryOperator) -> &'static str {  @2a207464c:crates/ryo/crates/query_language/src/domain/syntax/constants.rs:25
pub(crate) fn operator_named(text: &str) -> Option<QueryOperator> {  @2a207464c:crates/ryo/crates/query_language/src/domain/syntax/constants.rs:66
.find(|description| description.name == request.name)  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_operator/use_case.rs:30
```
  With `OperatorDescription.name` and `OperatorSummary.name` typed, `describe_operator` and every edge need
  the written word (to match the reader's text, and to print `ryo operator list` byte for byte). The operators listing has both
  (`OperatorCatalog::word`, `OperatorCatalog::find -> OperatorLookup`; SYS 28 Nov, catalog methods since DOMAIN 28 Nov), so the word exists once;
  this crate reads it through `OperatorCatalogPort::word`.
- The two `pub(crate)` helpers stay crate-private here: `resolve` (core's `relation_lookup`) and `summarize` /
  `describe` (from `values`, public there today, private here: their one caller each is in this crate).

### 5e. What stops being public

Nothing of the 27 that are public today: they move whole. `values::descriptions::{summarize, describe}` stop being
public; values' text `OperatorName` and `RelationName` go; the operator description types go to domain/operators. The
full list is api.txt's `# NO LONGER PUBLIC`.

### 5f. The counts

| Side | Public items for the concept | Traits |
|---|---|---|
| main `f4ae3bd802` | 27 in core, plus 9 in `values::descriptions` read only by it | 4 |
| tip `2a207464c` | 27 in core, plus the same 9 | 4 |
| drafted | 34 (27 carried, 7 moved in; 2 functions made private) | 4 |

### 5u. Domain pattern (DOMAIN 28 Nov, bead ryo-fmx3.1.13.23.4.107 phase C)
- **Renames followed** (domain-interfaces.md section 0): `CatalogUseCase` -> `OperatorCatalog` (`CatalogUseCaseImpl::new()` ->
  `OperatorCatalogService::new()`), `DescribeUseCase` -> `Describe`, `DescribeUseCaseImpl::new(winnow())` ->
  `DescribeService::new(SyntaxService::new())`, `ryo_relations::all()` -> `CatalogService.all()`.
- **No `dyn` domain interface** (`static-domain-interfaces`): the adapter factory `operators(Box<dyn CatalogUseCase>)` becomes
  `operators<C: ryo_operators::OperatorCatalog + Send + Sync + 'static>(C)`; the adapter holds `C`. The two `Arc<dyn ..Port>`
  fields stay: they are this crate's and the language's ports, not domain interfaces.
- **The written word** is `OperatorCatalog::word` (was the inherent `OperatorName::word`, V80), so the port gains
  `OperatorCatalogPort::word` (one listing line, `[new: DOMAIN 28 Nov]`): the lookup matches the reader's text against it and the
  list prints it, byte for byte as before.
- **nu-hex 0.4.0** (PM 28 Nov, tm-entries.md 5b): `src/domain/description/` is a concept. Its interface `Description` (crate-internal;
  relations' `Description` is always named by its path here) holds what the four use cases build: `resolve` (a reader's relation
  name to a relation, core's `relation_lookup`), `summarize` (a `RelationSummary`), `describe` (a `RelationDescription` with its
  columns and the languages' answers), `operator` (an `OperatorSummary` from an `OperatorDescription`). `DescriptionService` is
  stateless. Five tests: callers = the four use cases (owner decision 4's one concept); crossed once per request; fixture = the
  real service (pure); second backend = descriptions rendered from a cached catalog snapshot; no `Option`, no bare primitive.

### 5t. Tastemaker (TM 28 Nov, bead ryo-fmx3.1.13.23.4.104)

Every line obeys the rules of tm-rules.md that reach this crate (`crate-describe`, `nu-hex-describe`, `idiomatic-rust`; tm-entries.md):
rows V11, V23, V46-V49 FIXED; V72 is owner decision 4.

- **Full paths** (`import-directions`, V23): `ryo_describe::inbound::use_cases::<dir>::interface::*UseCase` and `ryo_describe::inbound::use_cases::<dir>::use_case::*UseCaseImpl`, dirs
  `describe_operator`, `describe_relation`, `list_operators`, `list_relations`.
- **No type parameter** (`use-case-ports`, V46-V49): the operator pair holds `Arc<dyn OperatorCatalogPort>`, this crate's port with one
  adapter (`operators`, over a generic `C: ryo_operators::OperatorCatalog`, built by `ryo_describe::outbound::operator_catalog::factory::operators`);
  the relation pair holds `Arc<dyn ryo_language::LanguagePort>`. Once per reader's question: no cost.
- **Typed request and errors** (V11): `DescribeOperatorRequest.name: OperatorText` (the reader's text, matched against `OperatorCatalog::word`, through the port's `word`);
  `UnknownOperator.name: OperatorText`, `UnknownRelation.name: RelationName`, `Language.reason: LanguageFailure`.
- **hex-cohesion** (V72): the operator pair and the relation pair still share no port, concept or service; owner decision 4.

**Files (TM 28 Nov).**
- `src/lib.rs`: `pub mod inbound; pub mod outbound; pub mod domain;` and the flat re-exports of requests, reports, errors and the port.
- `src/inbound/use_cases/<dir>.rs`, `<dir>/interface.rs`, `<dir>/use_case.rs`, `<dir>/types.rs` (its request and report), `<dir>/errors.rs`
  (`DescribeOperatorError`, `DescribeRelationError`, `ListOperatorsError`, `ListRelationsError`), `<dir>/use_case_test.rs`, for each of the four.
- `src/outbound/operator_catalog.rs`, `operator_catalog/interface.rs` (`OperatorCatalogPort`), `operator_catalog/factory.rs` (`operators`),
  `operator_catalog/adapters.rs`, `operator_catalog/adapters/operators/adapter.rs` + `adapter_test.rs`, `operator_catalog/fixtures/fake.rs`,
  `operator_catalog/fixtures/contract.rs`.
- `src/domain/description.rs`, `description/interface.rs` (`Description`) (nu-hex 0.4.0, DOMAIN 28 Nov: concept 0.2.0, PATTERN.md), `description/service.rs` (+ `service_test.rs`:
  `DescriptionService`, `impl Description for DescriptionService`), `description/types.rs`: `ColumnWords`, `RelationReadability`, `AbsenceReason`,
  `ColumnDescription`, `ColumnKind`, `LanguageDescription`, `OperatorSummary`, `RelationDescription`, `RelationSummary`, `OperatorText`, `LanguageFailure`.

### 5w. Enum variants listed (ENUMS 28 Nov, bead ryo-fmx3.1.13.23.4.114)
`ListOperatorsError` is written `{}`: no variant on purpose, as the tip's `pub enum ListOperatorsError {}` (core `list_operators/errors.rs:5`); listing the operators cannot fail, and the SDK's pinned `ryo::operator::list() -> Result<.., ListOperatorsError>` keeps its name.

**Surface (SURFACE 28 Nov, bead ryo-fmx3.1.13.23.4.115).** Owner, 28 Nov: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public lines: 54 before, 54 after (37 USE CASES, 4 PORTS, 13 FACTORIES). 0 lines are listed private, each with its reason. USE CASES: the four use cases and their types. PORTS: `OperatorCatalogPort` (already declared here). FACTORIES: the four services and the operator-catalog factory. Nothing goes private.

## 6. Proof it brings

| Proof | Source (both revisions) | Fate |
|---|---|---|
| `lists_every_relation_ryo_owns` (pin 80), `fails_when_language_port_fails` | `core/.../list_relations/use_case_test.rs` | carried; the fake port is outbound/language's fixture (`LanguageFake`, `core/src/outbound/language/fixtures/fake.rs:26` today) |
| the five rows of `describe_relation` | `core/.../describe_relation/use_case_test.rs` | carried as they are |
| `lists_every_operator_in_documentation_order` (pin 34, the documented order) | `core/.../list_operators/use_case_test.rs` | restated only in its constructor (`ListOperatorsUseCaseImpl::new(OperatorCatalogService::new())`); the pin and the order unchanged (decision 4) |
| `describes_one_operator`, `unknown_operator_is_refused` | `core/.../describe_operator/use_case_test.rs` | as above |
| (ADV) `base_is_refused`: `base` names an `OperatorName` but no listed operator | new case row in `describe_operator/use_case_test.rs` | new; pins the filter by `operators()` |
| (ADV) every listed operator describes by its own word (`describe_operator(word(n))` answers `n`) | Tastemaker's `outbound/analysis/fixtures/contract.rs:73-81` proves it at the far edge today | a case row here, so the round trip is proved in the crate that relies on it |
| the 3 rows of `relation_lookup` | `core/src/domain/relation_lookup/service_test.rs` | carried with `resolve` |
| the 3 rows of `descriptions` | `values/src/domain/descriptions/service_test.rs` | carried with `summarize` and `describe` |
| `the_decisions_it_hands_out_know_the_operators` | `core/src/application/metadata/service_test.rs` | restated against `OperatorCatalog` on the operators sheet (it tests the bridge, which goes) |
| the 4 features, 7 scenarios | `core/src/inbound/use_cases/*/acceptance.{feature,rs}`, run by `core/tests/bdd.rs` | carried; the crate gets its own `tests/bdd.rs` |
| SDK 12 tests, CLI 12 tests | the edges' `*_test.rs` | the edges' sheets; their expected values do not change |

**Missing:** nothing proves that the command line and the SDK give the same answer for the same question (they compose
separately today). One check would do it; it belongs to the edges' sheets, raised there.

## 7. Perf gains it carries

**None.** `perf-gains.tsv` has 57 rows (SYS 28 Nov); no row's `crate` column names `inbound/describe`, and no row's
`files_on_the_tip` names any file of this concept (`grep` for `metadata`, `descriptions`, `use_cases/list`,
`use_cases/describe`, `relation_lookup`, `resources/relation`, `resources/operator`, `query/describe`: no hit). Row by
row that is the whole check.

Why none can touch it: every gain in the table is on `Linter::lint` (loading rules, screening, running files, the
cross-file phase, the kept store, the workers). This crate is reached only by `tm explain`, `tm list` and the four
`ryo relation|operator` commands, once per request, and loads no rule, reads no file and starts no worker. Row 17 (the
Tastemaker check's rounds) and row 2 (bench composition in the SDK) are Tastemaker's `tm check` and the lint edge, not
these calls.

**Aim 3, the history.** No performance change in section 10.3 would have landed in this crate, and none crossed into
it. The changes that DID cross into it were not performance changes: five commits edited its tests only to move a
catalog-size pin when a relation or an operator was added (section 4). Under the draft they still would (decision 4).

## 8. Benchmarks that cover it

**None, today or after.** No benchmark calls it: the Ruff, Oxlint and Clippy linter benchmarks (`crates/ryo/languages/
{python,typescript,rust}/benchmarks/linters/...`) run rule packs through the lint path; the `benchmark` crate,
`benchmark-collector`, `benchmark_contracts`, `profile_tools`, the lint images (`executor/benches/lint_image`), the
provider benches and the retention matrix name nothing here (`git grep` at both revisions: no hit). The Tastemaker
benchmark project times `tm check`, which uses `query::validate` and `Linter::lint`, never the catalog calls.

What they call in this crate today: nothing. Afterwards: nothing. No benchmark changes because of this sheet.

## 9. Checks
IMPORTS: table, relations, operators, language
CROSSED: per request

- **Imports.** (ADV: list corrected) `table` (`ColumnName`, UNPROVEN; `NameText`, which `reason_name`, `name`,
  `column_name` and `words_of` answer and whose `.0` the crate reads), `relations` (`all`, `relation_named`,
  `NameRef`, `class_of`, `Class`, `reason_name`, `name`, `summary`, `columns`, `column_name`, `kind`, `kind_name`,
  `vocabulary_of`, `Vocabulary`, `words_of`, `LanguageName`, and the names in 5d), `operators` (`OperatorCatalog`,
  `OperatorName` with `word`, `OperatorDescription`, `Purpose`), `language` (`LanguagePort`,
  `RelationList`, `Answers`, `RelationAnswer`, `Absence`, `LanguageError`). All allowed: inbound imports domain and
  outbound, and no other inbound crate. Not `ryoql` (decision 3), not `symbols` (`NameText` is the table's, relations
  api.txt:149; the earlier note that it was symbols' was wrong), not `validate` or `lint`.
- **No layout word** in any signature: no table, column store, row slot or cell type crosses; `ColumnName` and
  `ColumnKind` are a column's written name and written kind.
- **How often it is crossed.** Once per request: one `list_*` or `describe_*` call per question. Inside
  `describe_relation`, the language port is crossed twice (`relations` once, `supports` once, which loops over the
  linked languages). Never per file, per row or per cell. (ADV) One command crosses it many times: `tm explain`'s
  export calls a describe per catalog entry (80 relations, 34 operators), each re-listing the catalog:
```
let Some(sections) = self.catalogued(KindWord(kind), &entry.name)? else {  @2a207464c:crates/tastemaker/crates/core/src/inbound/use_cases/explain/use_case.rs:354
```
  At the tip each operator describe builds all 34 descriptions to find one (about 1,156 per export); with the typed
  lookup it builds one. No benchmark runs `tm explain`, so no perf row is involved.
- **No `dyn`** left in the crate (5c).

## 10. Decisions for the owner

**1. Keep `LanguagePort` handed to the relation pair, though `relations` only returns the catalog.**
Example: the real adapter's `relations` is `Ok(RelationList(all().to_vec()))` (section 2), and both edges build a port
with no language (`language::factory::use_case(Vec::new())`) just to list relations. The relations sheet (its decision
3) recommends calling `CatalogService.all()` (relations' `Catalog`, DOMAIN 28 Nov) directly and dropping the wrapper. But these two use cases are the
port's only callers of `relations` and `supports` on the tip: dropping the call here would leave a designed port method
with no caller, and would drop the tested failure path (`fails_when_language_port_fails`, the `catalog_down` scenario).
What we get by keeping: no contract dropped, every test carried, the five SDK calls unchanged. Cost: one empty
`Languages` at two edges, once per request.
**My pick:** keep the port, as drafted. **Settled by the review** (section B, "Language port"): keep the port and its
tested failure path; relations decision 3 withdraws "drop the wrapper ports"; inbound/validate takes the port again too.

**2. The written name of an operator has no type.**
Example: main's `DescribeOperatorRequest { name: OperatorName }` used values' `pub struct OperatorName(pub Box<str>);`.
The operators listing now uses `OperatorName` for the enum of operators (`pub enum ryo_operators::OperatorName`), and
validate's `ValidateReport.operators: Vec<ryo_operators::OperatorName>` and ryoql's `CheckedQuery.operators` follow it.
A reader asking `ryo operator describe sort` hands text that names no operator; it must be refused
(`UnknownOperator`), so it cannot already be the enum.
Why: "one definition per concept": the written name appears in this crate's request and summary, in
`OperatorDescription.name`, and in the SDK's `ryo::query::OperatorName`.
What we get: the request carries the reader's text (`Box<str>`, which may name no operator), and every answer names
the operators listing's `OperatorName`; nothing is defined twice.
**My pick:** the operators sheet adds the written name to its listing (then `OperatorName::named(&str) ->
Option<OperatorName>`, now `find(&str) -> OperatorLookup`, with its inverse `word`), and this crate uses `word`. Then `describe_operator` looks up by name in one call
instead of describing all 34 operators to find one (the tip's loop, harmless at 34). **Settled by the review** (section
B, "Join"): operators' `OperatorName` is that typed written name and keeps `Join` with no kernel, so validate's report
stays byte-identical; `OperatorSummary.name` takes it, the request keeps the reader's text. The operators listing
now carries `OperatorName::Join`; needs operators: the written word (`word`) on its listing; the written word must print exactly as values' text
did (byte identity of `ryo operator list`).
(ADV) **Settled: operators lists both calls**: `OperatorName::find(&str) -> OperatorLookup` (was `named` returning an
`Option`) and `OperatorName::word(self) -> &'static str` (DOMAIN 28 Nov: both `OperatorCatalog` methods, `find`, `word`), moved from query_language's crate-private `operator_name` /
`operator_named` (5d). (OWNER 28 Nov, no Option: this crate now uses only `word`; see 5d.) This is a cross-sheet fix, not an owner question; it is recorded in adversarial-review.md
"Needs other sheets". The use case looks only among `catalog.operators()`, so `base` is never answered.
   Accepted 29 Nov (owner: accept all picks for now): operators list an operator's written name (`find`, `word`) and this crate uses `word`.

**3. The grammar stays ryoql's; the edge composes it.**
Example: the SDK's `query::describe` builds `DescribeService::new(SyntaxService::new())` from ryoql (section 3); the command
line has no `query describe`. Appendix A put ryoql's `Describe` "plus" on this sheet.
Why: re-offering it here would be a second definition of a one-method use case, and this crate would import `ryoql`
for nothing else.
What we get: `query::describe` unchanged; one definition; this crate's imports stay four.
**My pick:** leave `Describe` on the ryoql sheet (`[main]` there); the SDK keeps composing it. This needs the
edges' rule to allow an edge to compose a domain use case directly (Appendix A 2: "plus the factories of the crates they
compose"), which it already does for `OperatorCatalogService`.
   Accepted 29 Nov (owner: accept all picks for now): the grammar description stays in `ryoql`; the SDK keeps building it there.

**4. The catalog-size pins live in four places.**
Example: the relation count is written as a literal in `list_relations/use_case_test.rs`, its feature, the SDK's
`relation/list/entry_test.rs` and the command line's `relation/list/command_test.rs`; it moved 77 -> 79 -> 80 in four
commits on 26 Nov, one of them because two relations were added "without it" (`9253e01271`). The operator count moved
26 -> 34 in three commits.
Why: aim 3. Adding a relation is a relations change; today it edits this crate and both edges too.
What we get with my pick: a relation or operator lands in its own crate alone; the tripwire is kept where the catalog
is defined.
**My pick:** keep ONE pinned count each, on the relations and operators sheets (where the list is), and have this
crate's cases assert that the listing has `ryo_relations::CatalogService.all().len()` relations and
`OperatorCatalogService::new().operators().len()` (ADV: an instance; the method takes `&self`) operators, in the documented
order. The edges' pins follow the same way on their sheets.
   Accepted 29 Nov (owner: accept all picks for now): each count is pinned once, where its list is defined; this crate's tests compare against the catalog's own length.

**5. The operator pair is handed `OperatorCatalog` (generic), not built inside.**
Example: today `ListOperatorsUseCaseImpl::new()` builds nothing and calls core's `kernel_metadata()`, which names
`execution`'s `MetadataUseCaseImpl` (section 3); the command line writes `service: ListOperatorsUseCaseImpl,` as a
unit literal.
Why: "the edge owned by the sdk composes"; an inbound crate building a domain crate's implementation is the bridge that
existed only because `core` sat between them.
What we get: this crate builds nothing; a test can hand a fake catalog; each edge writes one more argument.
**My pick:** `new(catalog: C)` with `C: OperatorCatalog`, as drafted.
   Accepted 29 Nov (owner: accept all picks for now): the operator use cases are handed the catalog (`new(catalog)`).
6. Tastemaker's `hex-cohesion` sees two hexes here: the operator pair (over the operators' catalog) and the relation pair (over the language port) share no port, domain concept or service (row V72). The literal fixes are two crates, or a concept both pairs really use. **One crate; give the operator report its output columns as `ColumnDescription` (the type relation columns already use), so all four use cases name the one `description` concept** (needs operators' `OperatorDescription` to list its output columns; a builder checks it). [changed: CONSIST 28 Nov: numbered here so every decision has one number, DECISIONS.md]
   Accepted 29 Nov (owner: accept all picks for now): one crate; the operator report gives its output columns as `ColumnDescription`, so all four use cases name the one `description` concept.

## 11. Not checked

- **The SDK's and command line's `schemas.rs`** (the translation from these types to `ryo::relation::*`,
  `ryo::operator::*` and the command line's output) were not read line by line; only their imports were grepped. Each
  moved field name above must be re-read against them when the edges' sheets are written.
- **`acceptance.rs` step files** were counted, not read; whether their steps name `core` internals beyond the use case
  is not checked.
- **`ryo_relations::RelationName` and `ryo_relations::KindWord`** are named by this listing and four others but are on
  no listing before the review; review B1 had the relations sheet add them, and it did. Same for `ryo_operators::Purpose`,
  which the operators sheet added (with the other fields of `OperatorDescription`: `FieldDescription`, `FieldName`,
  `FieldRequirement`, `OptionLine`, `Example`; `Example` is also the field type of ryoql's `Production`).
- **`RunDecisions`** (ledger row 126, main `core/src/domain/workers/types.rs:301`): this sheet named it only to say it is
  not this concept (section 4: the bridge left with the old engine). Review D leaves its fate to the execute sheet or to
  the owner ("dropped"); not decided here.
- **Whether `ListRelationsError::Language` and `DescribeRelationError::Language` should become one shape** was not
  weighed beyond 5a.
- **The `symbols` import**: whether reading `reason_name(..).0` without naming `NameText` needs `symbols` in
  `Cargo.toml` was not checked by a build (no Cargo, by rule).
- **Build 133** was not read for this concept (it exists unchanged on both sides, so the brief's rule did not call for
  it); whether 133 had a different shape for these four use cases is not checked.
- **`crates/ryo/docs/README.md`** names these use cases at both revisions; its text was not read.
- **Line counts** are `wc -l` of whole files (comments and doc lines included, tests excluded), not Rust lines by a
  tool.
- **Check scripts**: `check-quotes.py`, `check-types.py` and `check-graph.py` results are stated in the final report
  of this run, not here.
