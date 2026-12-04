# Levers: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.167 | the lever-to-crate map | open |
| ryo-wmbk | first perf work after the rebuild: win back the three-driver join loss | open |
| ryo-fmx3.1.16 | stage 3 perf: pass the perf bars on every bench (children .1, .3, .4, .5, .6, .9, .10, .11, .12, .13) | open |
| ryo-fmx3.1.13.19 | one admission (L1, L2) | open |
| ryo-fmx3.1.16.13 | I001 on the general forms (L29) | open |

## 1. Purpose

The rebuilt architecture should be modular enough to profile and swap approaches quickly. That holds only where a perf
lever's change stays inside one crate. This page lists every known future perf lever, the crates its change touches, and
whether it crosses a contract, tested against the drafted listings (`*/api.txt`).

Status: drafted, not reviewed.

## 2. Scope

| In | Out |
|---|---|
| 46 future perf levers (L1 to L46), each with a verdict | An experiment convention for PATTERN.md (dropped by the owner: "feels like process we dont actually want or need when we're rapidly prototyping") |
| Proposed listing lines for each lever that crosses a contract | Editing sheets, listings or PATTERN.md (the proposals are for the sheets' author) |
| Changes that are not levers, and why | Running any lever |

## 3. Definitions

| Term | Meaning |
|---|---|
| ONE-CRATE | The change is in one crate's private code; no api.txt line changes. |
| SPLITS | Two crates' private code, still with no line changes; each part lands and is measured on its own. |
| CROSSES-CONTRACT | At least one api.txt line, or a contract the listing states in words, must change. |
| SPLIT FIRST | The cost has not been located, so no crate can be named yet. |
| M<n> | A mechanism row of mechanisms.md. |
| perf row n | Row n of perf-gains.tsv. |
| 10.4 | The plan's section 10.4 (`~/.claude/plans/squishy-sniffing-fountain.md:900-919`), the operator CPU breakdown. |
| K | The findings-only kept store (M26). |
| 5b' | Cross-file answers replayed on a full hit, part of K's draft (cache sheet section 5b'). |
| nf139 | Build 139 measured against itself in one window; it sets each gate cell's noise floor (gate-outcome.md). |
| Aim 3 | Each sheet's section 7 paragraph listing past changes that would and would not land in one crate. |

A quoted line is quoted from its listing without its tag, cited as `<crate dir>/api.txt:<line>`.

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| every crate's api.txt and sheet (Aim 3, sections 5b', 7, 11 of the cache sheet) | perf-gains.tsv; the plan's section 10.4; the stage 3 beads | the PM and builders picking perf work | lever |

Sources: mechanisms.md (REVERT rows marked "later perf iteration"); gate-outcome.md (best figure ever against build 139,
the join loss, the rule-pack caveat); perf-gains.tsv (parked rows 13 and 53; lost rows 15, 26, 27, 34, 46-48; the "not
measured" rows); the beads of section 0.

## 5. Contract

### 5.1 Use cases (what the crate offers)

The call-level seam for L7 is on execute's listing (application/execute/api.txt:51-53). In this build `share` fills
`Shared` with the frozen prepared set (the bound programs, the screens and the frozen words), once per call, and `open`
reads it ([upgrades.md](upgrades.md) section 4, which supersedes M8 and M14 for the parts it names):

```rust
/// Opens the scan's workers (application/execute); the call-level seam where perf row 13's frozen prepared set is
/// made once per call (upgrades.md section 4).
pub trait ryo_execute::inbound::use_cases::scan::interface::ScanWorkers {
    /// What one call's workers all read: the frozen prepared set (`ryo_execute::FrozenScan`, upgrades.md section 4).
    type Shared<'p>: Sync;
    /// Called once per call by lint before it spreads the jobs; binds each language and prepares its screens once.
    fn share<'p>(&self, inputs: ryo_execute::ScanInputs<'p>) -> Self::Shared<'p>;
    /// Makes one worker's scratch over the shared set; the worker seeds its dictionary from the frozen one.
    fn open<'s, 'p>(&self, shared: &'s Self::Shared<'p>, share: ryo_table::WorkerShare) -> ryo_execute::ScanScratch<'s, Self::Store>;
}
```

Lint's use case calls `share` once per call before `LintEnv::Spread`, and each job calls `open(&shared, share)`; no lint
line changes. The shape has no `Option` and no bare primitive. Its cost is one method and one associated type, crossed
once per call; execute's listing names the frozen set (upgrades.md section 4.3).

### 5.2 Ports (what the crate needs or implements)

None.

### 5.3 Factories (how an edge builds it)

None.

### 5.4 Key types

Shape of a new RyoQL operation (L30), when one is added (operators only):

```rust
/// Every RyoQL operation a plan step can call; a new general operation is one more variant (L30).
pub enum ryo_operators::operator_catalog::types::OperatorCall {
    /// The new operation, with its arguments struct (`Name` stands for the operation's word).
    Name(ryo_operators::NameArguments),
}
/// The new operation's arguments, written by plan's lowering and read by its kernel.
pub struct ryo_operators::operator_catalog::types::NameArguments { /* .. */ }
```

Smallest shape for L39, proposed only if the owner reopens K (section 11):

```rust
/// A packed block in the store's own byte form, worker numbers inside, so it can be kept between runs.
pub struct ryo_table::tables::types::KeptBlock(pub Box<[u8]>);
/// Turns a packed block into its kept form for the cache.
pub fn ryo_table::tables::interface::Tables::keep(&mut self, &Self::Packed) -> ryo_table::KeptBlock;
/// Restores a kept block into this run's numbering, with the two maps `renumber` already takes.
pub fn ryo_table::tables::interface::Tables::restore(&mut self, &ryo_table::KeptBlock, ryo_table::FileRenumbering<'_>, ryo_table::WordRenumbering<'_>) -> Self::Packed;
/// Hands the cross-file phase an unchanged file's block, in place of re-running its per-file part.
pub fn ryo_cross_file::Handover::restored(&mut self, ryo_relations::FileId, ryo_execute::CarriedBlock, S::Packed);
```

Lint would write each `KeptBlock` into the file's `KeptScope.files` record, with no cache line, and keep the words the
blocks name.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-LEV-01 | A ONE-CRATE lever MUST land with no api.txt line changed in any crate. | listing diff (`checks/listing-diff.py`) on the lever's change |
| REQ-LEV-02 | A SPLITS lever MUST land as separate changes, one per crate, each measured on its own. | one gate run per part |
| REQ-LEV-03 | A CROSSES-CONTRACT lever MUST have its listing lines proposed (section 5) before any builder starts it. | this page, section 5 |
| REQ-LEV-04 | A SPLIT FIRST lever MUST be split per crate (`PRICE_BY_CRATE=1`) before it gets a crate. | `price-root-split.py` output |
| REQ-LEV-05 | No lever MUST special-case a benchmarked rule; the rule text changes first, then general levers. | review against perf work (owner: "we dont want an engine built around rules we're benchmarking on") |

## 7. Behaviour

```gherkin
Feature: Verdict of a lever

  Scenario: The change stays in one crate's private code
    Given a lever whose change touches one crate
    And no api.txt line or listed contract changes
    Then its verdict is ONE-CRATE

  Scenario: The change needs a listing line
    Given a lever that must change or add an api.txt line, or a contract stated in words on a listing
    Then its verdict is CROSSES-CONTRACT
    And its smallest listing change is proposed in section 5

  Scenario: The cost is not located
    Given a lever whose cost no measurement has split by crate
    Then its verdict is SPLIT FIRST
```

## 8. Performance

**46 levers: 38 ONE-CRATE, 2 SPLITS, 5 CROSSES-CONTRACT, 1 SPLIT FIRST.** The levers marked "in this build" are
built in their crates from the start ([upgrades.md](upgrades.md), the section named); the rest are perf work after the
build.

| Crossing lever | Why |
|---|---|
| L7, the frozen prepared set shared by every worker | Execute's `Shared` names a listed type; `BoundPrograms` is `Sync`; `PreparedProgram` holds the shared records (upgrades.md section 4.3) |
| L24, languages interning straight into the run's dictionary | Crosses by nature; the one-crate half is L25. |
| L28, a new relation so a rule stops re-deriving a fact the language holds | Additive; the designed extension point. |
| L30, a new general RyoQL operation | Adds lines to operators only. |
| L39, keeping each file's cross-file contribution so one edit re-runs only that file | Needs an owner decision (section 11). |

Several past changes the sheets' Aim 3 paragraphs list as "still crossing" (perf rows 6, 7, 8, 18, 20, 37, the RUF100
room) are not crossing levers under the drafts: they cross only through calls already on the listings
(`Programs::cut`, `Tables::answers`, `FileBuffers::release`, `Lower::logical`, `Crossing.columns`).

### 8.1 The table

| # | lever | source | what it changes | crates whose code it touches | api.txt line that must change | verdict |
|---|---|---|---|---|---|---|
| L1 | one admission, lint half; **in this build: upgrades.md section 3** | M48; ryo-fmx3.1.13.19 (empty epoch 19 ms) | lint stops re-shaping each request per round and stops counting an empty epoch; one `load` per call | lint | none: `LintUseCase::lint(&self, Vec<ryo_lint::LintRequest>) -> ryo_lint::LintRound` (inbound/lint/api.txt:46) hides the rounds | ONE-CRATE |
| L2 | one admission, programs half; **in this build: upgrades.md section 3** | M48; .13.19 (per-rule typing 103 ms) | `load` types each merged node once, not each rule in a throwaway run (`Admission::prepare`) | programs | none: `Load::load(&self, LoadRequest<'_>) -> LoadedRules` (domain/programs/api.txt:45) | ONE-CRATE |
| L3 | producers parsed once (RUF100); **in this build: upgrades.md section 2** | M11; .13.19 (64 ms) | an observing rule's producers are read from the load's own parsed rules, not re-pushed as text | programs | none: `ObservationProducer { pub rule: ryo_operators::RuleOrdinal, .. }` (domain/plan/api.txt:55) already names them by ordinal | ONE-CRATE |
| L4 | one lowering per load; **in this build: upgrades.md section 2** (the merge once per call; the per-rule split stays, section 2.6) | M9; perf rows 1, 8, 20 | `Lower::logical` called once at load over every rule, not per worker at bind; equal steps across catalogs become one node | programs (where `logical` is called); plan (`SharedSteps`, private) | none: `Lower::logical<T>(&self, &ryo_plan::Plan, &[ryo_operators::RuleOrdinal], ..)` (domain/plan/api.txt:47) | ONE-CRATE |
| L5 | faster lowering | .13.19 (412 rules 95-98 ms) | lowering's own passes | plan | none | ONE-CRATE |
| L6 | faster parse at start-up | ryoql sheet 8 (no parse bench yet) | the winnow adapter | ryoql | none | ONE-CRATE |
| L7 | frozen prepared set shared by every worker; **in this build: upgrades.md section 4** | row 13 parked 89d13a19e; M8, M12, M14; ryo-wmbk | bind, merge and screens made once per call and read by every worker; the worker's dictionary seeded from the frozen one (a copy, as measured; the layer is L8) | execute, programs, screen, operators (`PreparedProgram` holds the shared records) | yes: application/execute/api.txt:174 (`Shared<'p> = ryo_execute::FrozenScan<'p>`, and that struct listed), domain/programs/api.txt:113 (`BoundPrograms` Send + Sync), domain/operators/api.txt:38 and :103 (the shared records); the lines are in upgrades.md section 4.3 | CROSSES-CONTRACT |
| L8 | worker dictionary as a layer, not a copy | M12; symbols api.txt:121 note | `Dictionary::seeded` copies the base; `FrozenDictionary::layer` does not | symbols (or execute, by calling `layer`) | none: both `Dictionary::seeded(&FrozenDictionary)` (domain/symbols/api.txt:59) and `FrozenDictionary::layer(&self)` (:53) are listed | ONE-CRATE |
| L9 | language facts asked once per call; **in this build: upgrades.md section 4** (implied by binding once per call) | M10 | `LinkedLanguage` built once per call, not per worker at `open` | execute | none: `ScanLanguage { .., pub linked: &'p ryo_programs::load::types::LinkedLanguage, .. }` (application/execute/api.txt:63) | ONE-CRATE |
| L10 | cross-file rules run as their inputs become ready | .16.6 (owner: "you could use rayon for that") | project orders its jobs by readiness and spreads them in waves | project | none for waves (`SchedulerPort::run`, outbound/scheduler/api.txt:49). A dynamic spawn would need a new scheduler method, added only if waves fail | ONE-CRATE |
| L11 | cross-file spreading threshold | M37 (≥128 works, >1 group) | the cohort rule | project | none | ONE-CRATE |
| L12 | select kernel | 10.4 (select 64.8% of operator CPU) | select's `prepare` and kernel | operators | none | ONE-CRATE |
| L13 | antijoin probe keys; union | M6 (REMOVED; spike K2 prices it); 10.4 (antijoin 13.0%, union 7.9%) | read keys by cursor with the store's `distinct`, or gather the key column into a store table first | operators (the store's `distinct` internals if needed) | none: `TableWrite::gather` (domain/table/api.txt:92) and `Tables::distinct` (:72) are listed. Only a return of `TableRead::column_into` (:160, NO LONGER PUBLIC) would cross, and the owner struck it | ONE-CRATE |
| L14 | a cheaper semijoin or keyed read | operators sheet 7a caveat; rows 26, 36 | a narrower keyed read inside a kernel | operators | none | ONE-CRATE |
| L15 | release a step's table after its last reader | 10.4 (rows kept past their last reader); .16.3 (peak) | today every step keeps its table until the file ends | operators (`FileBuffers`) | none: `FileBuffers::release(&mut self, S::Table)` (domain/operators/api.txt:128) | ONE-CRATE |
| L16 | push tests into scans and joins | row 16 | plan writes any condition into `SelectArguments.condition` | plan | none: `RowCondition::Tested(ryo_operators::SharedExpression)` (domain/operators/api.txt:254) takes any expression | ONE-CRATE |
| L17 | prepared functions: answer per interned subject | rows 21, 22 | a regex or glob test compiled once and answered once per `TextId` | operators | none | ONE-CRATE |
| L18 | phase clocks only when asked | M18 (SUPERSEDED) | the per-file phase clocks are read only by the injected run-counters adapter, which only `ryo-profile` and the `*_metered` images pass; a cheaper read is that adapter's change | outbound/profile | none: execute reads no clock | ONE-CRATE |
| L19 | fill order and granularity | row 12 (not measured); the reverted two-step fill | the per-file cache behind `PlanInputs` and `ScreenFile` | execute | none | ONE-CRATE |
| L20 | one screen call per file, fills on demand | M15 | execute makes `ScreenFile::facts` fill on first use; screen merges its two passes | execute, screen | none: `ScreenFile::facts(&self, ryo_relations::Relation) -> ryo_screen::Facts<Self::Reader<'_>>` (application/screen/api.txt:84); `ScreenPass` (:65) stays | SPLITS |
| L21 | screen reads filled relations in place | M16 | no copy into a screen table; node cells stripped of their file number on read | execute (its `ScreenFile` impl) | none: `ScreenFile::Reader<'r>: TableRead + Copy` is listed | ONE-CRATE |
| L22 | screening: more pairs decided, cost order, caches; **the per-file filter is in this build: upgrades.md section 1** | 10.4 (most gain); rows 11, 19, 28, 29, 35, 49 | the witness algebra and the screens' own caches | screen | none | ONE-CRATE |
| L23 | step-level early stops | rows 38, 41; operators sheet 7a | `Gate` and `empty_when` | operators | none | ONE-CRATE |
| L24 | languages intern straight into the run's dictionary | M13; symbols' rejected decision 3 (M13) | the dictionary lent to `fill` becomes the run's; the store's word map becomes identity | the nine languages, execute, store | yes, in words: language/api.txt:7 states "every `&mut ryo_symbols::Dictionary` a language is handed is the file's own words". The signatures (`FactSource::fill`, :120) keep their types | CROSSES-CONTRACT |
| L25 | cheaper word translation in the store | row 39 (Django 16.29 -> 13.93) | the store's word cache behind `write_filled` | store | none: `Tables::write_filled(&mut self, &Self::Prepared, ryo_table::RowCount, &ryo_table::WordMap) -> Self::Writer` (domain/table/api.txt:71) | ONE-CRATE |
| L26 | parse and walk per language | 10.4 (11-22%); rows 33, 44 | the walker and tree writer | languages/<one language> (domain/tree for the layout) | none | ONE-CRATE |
| L27 | fill per language | 10.4 (13%); rows 24, 31 | each `Fillers::<relation>` | languages/<one language> | none | ONE-CRATE |
| L28 | a new relation, so a rule stops re-deriving a language fact | 10.4 cause 2; rows 31, 44, 56 | a catalog item, each language's fill, the rule text | relations, language (generated method), each language, the pack | yes, additive: a new `ryo_relations::catalog::collections::relations::<module>::item::<Relation>` (domain/relations/api.txt:158) and a generated `Fillers::<relation>` (outbound/language/api.txt:56) | CROSSES-CONTRACT |
| L29 | I001 and the rule-pack slowdown; **route (a), the rule text, is in this build: upgrades.md section 7** | row 3; ryo-fmx3.1.16.13; gate-outcome.md (pack caveat); ryo-wmbk | (a) rewrite the rule text; (b) a keyed join in place of the comment-by-import cross join; (c) the regex scan's cost | (a) the pack only; (b) plan; (c) operators | none | ONE-CRATE |
| L30 | a new general RyoQL operation | .16.13's fallback ("a RyoQL operation .. general") | a new operator word with its kernel and screening meaning | operators; plan (lowering, private); ryoql only for a new argument shape (private) | yes, additive: a new variant of `pub enum ryo_operators::operator_catalog::types::OperatorCall` (domain/operators/api.txt:144) and its arguments struct | CROSSES-CONTRACT |
| L31 | answers as store tables | M1; draft execute decision 5 | `AnswerRows` laid out as a table | store | none: `Tables::Answers: ryo_table::TableRead + Send + Sync + 'static` (domain/table/api.txt:77) is opaque | ONE-CRATE |
| L32 | answer words without the lock | M2 | `Words` behind `Arc<RwLock>` inside `AnswerRows` | store | none | ONE-CRATE |
| L33 | hand-over read in place, not renumbered by copy | M3, M4 (the removed `lend`) | `renumber` returns a mapped view instead of a copy | store | none: `Tables::renumber(&mut self, Self::Packed, ryo_table::FileRenumbering<'_>, ryo_table::WordRenumbering<'_>) -> Self::Packed` (domain/table/api.txt:75) | ONE-CRATE |
| L34 | pool the retained columns | M47 | `write_retained`'s columns from the worker's pool | store | none: `Tables::write_retained` (domain/table/api.txt:70) | ONE-CRATE |
| L35 | pool sizes and budget | rows 37, 54; 10.4 (teardown and allocation about 12%) | size classes, room, per-worker budget | store | none | ONE-CRATE |
| L36 | carry fewer columns and rows out of each file | 10.4 ("cross-file rules carry every row of their cut input"); row 7 carry half | the cut moves filters before the crossing and narrows `Crossing.columns` | plan | none: `Crossing { .., pub columns: ryo_operators::ColumnSet, .. }` (domain/plan/api.txt:91) | ONE-CRATE |
| L37 | cache adapter internals | cache sheet 7 (fc1631d5b1, cdde3779e1, 1654f52371, 9d7c6fc751) | shards, short-key digest, append only the changed records | cache | none | ONE-CRATE |
| L38 | warm-run cost around the cache | cache sheet 5c, decision 6 | stat per file and tree walk dropped; no write on an unchanged store | lint | none | ONE-CRATE |
| L39 | one edit re-runs only the changed file's cross-file part | the 177 ms bar; .16.5, .16.10, .16.11; cache sheet 7 ("what the draft does not reach") | each file's crossing blocks kept between runs and restored for unchanged files | table (a kept form of `Packed`), store, project (accept restored blocks), lint (write them into `KeptScope.files`) | yes: the table listing has no kept form of `Packed`, and project has no way to take a restored block. Today's lines are `CrossFileSink::rows(&mut self, FileId, CarriedBlock, S::Packed)` and `CrossFileSink::frontier(&mut self, FileId, RuleOrdinal, RequestPlace, CutFrontier<'_>)` (application/execute/api.txt, decision 15); a restored file sends both again. Cache needs none, since `KeptScope { pub whole: KeptRecord, pub files: BTreeMap<KeptKey, KeptRecord> }` (outbound/cache/api.txt:62) holds opaque bytes | CROSSES-CONTRACT |
| L40 | scoped Tastemaker requests touch only their files | .16.1 (half the 294 cases read one file; parses 6,856 -> 9,072) | a scoped request reads and parses only the files in its scope, each once per call | lint | none: `Rule { .., pub include: Vec<ryo_lint::Glob>, pub exclude: Vec<ryo_lint::Glob> }` (inbound/lint/api.txt:85) | ONE-CRATE |
| L41 | one Python file in many versions read once | .16.9 | the project environment keyed by content, not by version | inbound/lint (its private `FileProject` implementation over corpus's memo) | none | ONE-CRATE |
| L42 | session without a thread-local or the owner thread | M19 | a lock in place of `on_owner` | lint | none: `SchedulerPort::on_owner` (outbound/scheduler/api.txt:50) stays listed, unused | ONE-CRATE |
| L43 | decoding answers | 10.4 (2-3%) | lint's decode of `AnswerRows` (M44) | lint | none | ONE-CRATE |
| L44 | the three-driver join loss, its CPU half; **in this build: upgrades.md sections 1, 2, 3, 5 and 6** | gate-outcome.md (Django 5.77 -> 7.80 s, peak 272 -> 433 MiB); split on fastapi at one worker by `build/join-split/REPORT.md` (driver +6.097 billion Ir, pack +2.279 billion) | the per-file screen filter, one plan and one lowering, one admission, the file-existence lookups, the index builds | screen; plan, programs, execute, operators; lint; languages, corpus; table, operators | see each section of upgrades.md | SPLITS |
| L45 | `query run`, one large query | .16.12 (2.18 -> 2.66 CPU-s, 87 -> 115 MB) | unknown: in read, parse or evaluation of the function relation | candidates: execute, operators, languages/rust | unknown | SPLIT FIRST |
| L46 | release any of the five between calls (six with the screens' requirement cache) | owner D4 part (3); mechanisms.md M19; perf rows 7 and 23 (peak memory), row 10 (hashing) | whether the lint session keeps answered pairs, populations, admissions, interned host tables, the selection memo and glob filters, and each `Programs`' `ScreenRequirements` between calls, and the cost of file content keys and records on keeping calls (`off()` makes no key): decided by a measurement on Ryo's own cells after the move, not on Tastemaker's needs | lint | none | ONE-CRATE |

### 8.2 Per-lever notes

Notes are given only where the table needs a reason.

- **L1, L2 (one admission).** The lint sheet's Aim 3 lists "row 6's one load (programs)" as still crossing. Under the
  listings it is two separate changes. Lint builds one `LoadRequest` per call; this is the empty epoch, 19 ms. Programs
  types once inside `load`; this is the 103 ms. Neither touches the other's listing, so each is measured alone on Python
  start-up (nf139 297.8-299.1 ms, gate-outcome.md).
- **L3.** The plan and ryoql sheets list "the RUF100 room (ryoql, plan, programs)" as crossing. That room is now on the
  listings: `RuleRole::Observed` (domain/plan/api.txt:73) and producers by ordinal (:55). The programs sheet puts M11 in
  `load/service.rs`, so the lever is now programs alone.
- **L4.** The programs sheet places the per-worker merge in `bind/service.rs`. Moving the one `logical` call into
  `load` is a programs change. Plan's hash-consing (`SharedSteps`) is private to plan. The plan sheet's decision 3
  guard still holds: the cut stays per rule (`PlannedRule.cut`).
- **L7 (row 13).** In this build (upgrades.md section 4). Its own figure is the tip's `prep=` counter on fastapi, 1.637
  CPU-s at ten workers against 0.351 at one: about 1.29 CPU-s of re-binding (`build/join-split/GAINS-SCOPE.md`, gain
  1b). The 3.619 against 1.380 CPU-s headline mixes it with the one-worker driver gap and the pack.
  - Each part except one is already private:
    - programs: a second `Bind` (programs sheet);
    - operators: `PreparedProgram` caches made `Sync` at prepare, in place of `Rc` and lazy (M8);
    - screen: `Screens: Send + Sync` (screen/sheet.md:618);
    - symbols: L8.
  - What it needs is a place that lives for one call and that every worker reads. `open` takes `ScanInputs` by value,
    per worker, and lint builds them. So the bound set must either ride in `ScanInputs`, which changes execute's listing
    and lint's composition, or come from a call-level step that execute owns.
  - The `share` seam (section 5.1) is that place: execute owns the once-per-call step (upgrades.md section 4).
  - Word identity, the condition that makes it correct: what bind and `prepare_screens` intern must be the same
    `TextId` in every worker. With the seam, execute binds into one call-level `Dictionary` seeded from
    `Programs::symbols()`, freezes it (`Dictionary::freeze`), and each worker takes `FrozenDictionary::layer()`. All
    three calls are listed today.
- **L10.** The owner's rayon remark. Waves are spreads over the existing `SchedulerPort::run`, inside project. A dynamic
  spawn (a task started when its inputs are ready) would add a `SchedulerPort` method, and is to be added only if
  measured waves leave wall time on the table. Rows 13 and 54 are the ten-worker levers on record. This one has no
  measurement.
- **L13.** M6 was REMOVED by the owner, so the build reads probe keys by cursor and dedups them through the store.
  Spike arm K2 prices that against build 139's copy (gate-outcome.md section 8.9, S1). If the cursor read loses,
  gathering the key column into a store table (`gather`, then `distinct`) is still operators alone. The cells end in the
  store, so NOCOPY holds.
- **L20.** It cannot be one crate. Execute owns the per-file cache, and screen owns the passes. It splits cleanly, in
  this order:
  1. execute makes `ScreenFile::facts` fill on first use;
  2. screen answers both passes in one call;
  3. execute drops the fill between the passes.
- **L21.** In-place reading is execute's alone only if stripping the file number and interning closed terms can happen
  inside a `Copy` reader. Interning needs `&mut`, so the closed-term half may have to move into screen. No line changes
  either way.
- **L24.** The operators sheet already names this kind of crossing: "12, 21 and 22 cross because the work is truly
  split (a fill is the language's, a dictionary is symbols')". It stays a cross-crate change. Most of its gain (row 39)
  sits in the store's translation, which is L25 and needs only the store.
- **L28.** A relation is a vocabulary word. The catalog line, each language's fill and the rule that reads it go
  together by design (relations/sheet.md:619). It is additive: no existing line changes, and the generator writes the
  `Fillers` method. No shape would make it one crate without giving up the one catalog.
- **L29.** The rule pack is a benchmark asset, not engine code. The owner: "we dont want an engine built around
  rules we're benchmarking on" (ryo-wmbk). So the rule text comes first. Then come general levers: a keyed join chosen
  by plan where a cross join filters on equality, and a prepared regex in operators. Both help every rule. Gate-outcome
  says no Python CPU cell can reach the c63 figures until this closes.
- **L30.** Only additive lines in operators. Ryoql reads operator words through `E::Operators`, and its operation
  shapes are private. Plan matches only the variants it needs, with every other variant meaning "every column" (plan
  decision 6(a)). Screen reads a step's meaning from operators' `StepSummary` (M39). So a new variant touches plan's
  lowering and, for a new argument shape, ryoql's grammar, both privately.
- **L31-L35.** Each sits behind an opaque associated type (`Answers`, `Packed`) or a store call (`renumber`,
  `write_retained`, `write_filled`, pools), which is what the table spike and the mechanism audit were for. The table
  sheet
  says it plainly: "a perf change lands in the store .. without touching this listing, which is the point of the crate".
- **L39.** See section 11. It means keeping carried rows between runs: the 48.9 MB of fastapi's 53 MB whole-session
  store (project decision 3). The owner decided against that store (M26 KEEP: findings only, bead ryo-fmx3.1.11.14).
- **L44.** Split on fastapi at one worker (`build/join-split/REPORT.md`): the pair screen +1.00 billion Ir, one plan
  lowered, cut and merged +1.03 billion, the per-file environment lookups +0.90 billion, evaluation machinery +0.62
  billion, unattributed library code +0.63 billion, and zero-file start-up +2.234 billion. Its parts are upgrades.md
  sections 1, 2, 3, 5 and 6. The peak half is not split (REPORT section 8) and stays a lever.

### 8.3 Not levers, and why

- **In the build already, not future:**
  - K, the findings-only kept store (M26), with 5b' (cross-file answers replayed on a full hit, part of the draft; not
    owed at the gate, since K's Django warm 87 ms is inside NF 6.67%);
  - variant C's table (M25);
  - the whole-call memo dropped (M27);
  - the per-worker budget (row 54);
  - generic `Rows` in one language's 26 helpers (languages sheet).
- **Lost designs, not to be repeated** (10.4; perf-gains rows 15, 26, 27, 34, 46-48):
  - several files through one operator start;
  - exact keyed probes in the screen;
  - rules as programs anchored at a node;
  - a typed projection kernel and a fused tuple-at-a-time pass;
  - set-at-a-time engines;
  - keyed or demand-driven evaluation at run time;
  - batching across files;
  - pushing whole inputs before a kernel (M7, which would lose lazy sources and the early exit of 263,799 empty
    selects).
  
  Each would have been one crate under the drafts: execute, screen, plan and operators, according to the sheets' Aim 3
  paragraphs.
- **Bugs and tools, not levers:** ryo-fmx3.1.14 (edit scenarios), ryo-ffn1 (the perf tool), ryo-fmx3.1.16.14
  (measurement features), and Tastemaker's own host-side 8 s in an edit rerun (.16.11; outside the Ryo bar).

## 9. Dependency injection and measurement

Measuring tools that already exist:

| Level | Tool |
|---|---|
| Per crate | `price-root-split.py` with `PRICE_BY_CRATE=1`: Callgrind instructions by new crate, old against new. |
| Per operator | The injected instruments' clock and counts at each operator's points (profiling.md; replaces the STEP-COSTS ledger, M46). |
| Per kernel | main's operators `kernels`/`graphs` divan benches, restored by the operators work order, and one language's `fillers` bench. Ryoql's bench is an empty divan main; nothing at the tip benches a kernel today. |

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | L7: a call-level seam on execute's listing | `ScanWorkers::Shared`, `share`, `open(&shared, share)` listed; `share` builds the frozen prepared set once per call (upgrades.md section 4); test `share_binds_nothing` (execute tests.tsv, seams group) inverts | Settled | owner: "i thought we were aligning on moving the speed upgrades in right off the bat"; PATTERN.md rule 3 |
| 2 | L24: interning straight into the run's dictionary | no change now; if ever done, only the comment contract at outbound/language/api.txt:7 changes, signatures keep their types | Made | the work is split by design (the fill is the language's, the dictionary symbols', the translation the store's); the store's `write_filled` already confines row 39's gain to one crate (L25) |
| 3 | L28: a new relation | no change now; additive by design (one catalog item at domain/relations/api.txt:158, a generated `Fillers::<relation>` at outbound/language/api.txt:56, each language's fill, the rule text) | Made | one crate would need a second catalog, which one-definition-per-concept forbids |
| 4 | L30: a new RyoQL operation | no change now; additive in operators only (section 5.4); plan's matches over `OperatorCall` keep a fallback arm (plan decision 6(a)), so a new variant forces no plan edit beyond lowering | Made | plan's lowering and ryoql's operation shapes are private |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| L39 against the one-edit bar | owner | see below |
| L44, the join loss (peak half) | PM | the CPU half is split and in this build (upgrades.md sections 1, 2, 3, 5, 6); the peak half (Django 272 -> 433 MiB) is not split (`build/join-split/REPORT.md` section 8) |
| L45, `query run` on one large query | PM | not split by crate |
| L10, a dynamic spawn in the scheduler | project, scheduler | added only if measured waves leave wall time on the table |

**L39 against the one-edit bar.** The one-edit bars (Django 177 ms, pandas 177, fastapi 122, dagster 228) come from the
old image's `retained.rs`. The cache sheet (:257-259, :611-612) says that image "replayed every program per file with no
file-local guard": it reused cross-file findings for unchanged files even when another file had changed, which is not
correct for cross-file rules. Options:

1. Keep K (the owner's decision) and take K plus 5b' as the one-edit target: Django 475 ms against build 139's 2,313 ms.
2. Reopen K and keep carried blocks between runs (section 5.4's four lines); the store would grow again, by up to about
   49 MB on fastapi against K's 0.84 MB.
3. Keep the bars and find another route through the cross-file phase.

Recommended: option 1. The 177 ms figure was set by an incorrect replay; the store-size bar (no bigger than the old
image's) and K are both owner decisions; and L36 (narrower crossings) and L11 (spreading) can cut the cross-file rerun
inside one crate each without keeping rows. The owner decides; the bar is unchanged until then.
