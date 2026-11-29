# Levers: every known future perf lever, the crates it touches, and whether it crosses a contract (bead ryo-fmx3.1.13.23.4.167)

STATUS: drafted 29 Nov 2026, not reviewed. Owner, 29 Nov: the hypothesis is that the rebuilt architecture is modular enough
to profile and swap approaches quickly. That holds only where a lever's change stays inside one crate. This file tests it
against the drafted listings (`*/api.txt` as of 29 Nov 12:29). Part (b) of the bead (an experiment convention for
PATTERN.md) was dropped by the owner ("feels like process we dont actually want or need when we're rapidly prototyping").
No sheet, listing or PATTERN.md was edited. The proposed lines in section 5 are for the sheets' author.

Sources: mechanisms.md (REVERT rows marked "later perf iteration"); gate-outcome.md (best figure ever against build 139:
the 25 Nov join loss, the rule-pack caveat at :121-123, the plan's items at :414-427); perf-gains.tsv (parked rows 13 and
53, lost rows 15, 26, 27, 34, 46-48, and the "not measured" rows); epic ryo-wmbk; the children of stage 3 epic
ryo-fmx3.1.16 (.1, .3, .4, .5, .6, .9, .10, .11, .12, .13) and ryo-fmx3.1.13.19; the cache sheet (sections 5b', 7, 11);
the plan's section 10.4 (`~/.claude/plans/squishy-sniffing-fountain.md:900-919`); and each sheet's "Aim 3" paragraph
(section 7), which lists past changes that would and would not land in one crate.

Verdicts:
- **ONE-CRATE**: the change is in one crate's private code. No api.txt line changes.
- **SPLITS**: two crates' private code, still with no line changes. Each part lands and is measured on its own.
- **CROSSES-CONTRACT**: at least one api.txt line, or a contract the listing states in words, must change.
- **SPLIT FIRST**: the cost has not been located, so no crate can be named yet.

A quoted line is quoted from its listing, with its tag cut off. It is cited as `<crate dir>/api.txt:<line>`.

## Counts

**45 levers: 37 ONE-CRATE, 1 SPLITS, 5 CROSSES-CONTRACT, 2 SPLIT FIRST.**

The five that cross:
- L7, the frozen prepared set shared by every worker (perf row 13). A small seam now would let it land in execute later
  (section 5).
- L24, languages interning straight into the run's dictionary. It crosses by nature. The one-crate half is L25.
- L28, a new relation so that a rule stops re-deriving a fact the language holds. It is additive, and is the designed
  extension point.
- L30, a new general RyoQL operation. It adds lines to operators only.
- L39, keeping each file's cross-file contribution so that one edit re-runs only that file. This needs an owner decision
  (section 6).

Several past changes that the sheets' Aim 3 paragraphs list as "still crossing" (rows 6, 7, 8, 18, 20, 37, the RUF100 room)
are no longer crossing levers under the drafts. They cross only through calls already on the listings (`Programs::cut`, `Tables::answers`,
`FileBuffers::release`, `Lower::logical`, `Crossing.columns`).

## 1. The table

| # | lever | source | what it changes | crates whose code it touches | api.txt line that must change | verdict |
|---|---|---|---|---|---|---|
| L1 | one admission, lint half | M48; ryo-fmx3.1.13.19 (empty epoch 19 ms) | lint stops re-shaping each request per round and stops counting an empty epoch; one `load` per call | lint | none: `LintUseCase::lint(&self, Vec<ryo_lint::LintRequest>) -> ryo_lint::LintRound` (inbound/lint/api.txt:46) hides the rounds | ONE-CRATE |
| L2 | one admission, programs half | M48; .13.19 (per-rule typing 103 ms) | `load` types each merged node once, not each rule in a throwaway run (`Admission::prepare`) | programs | none: `Load::load(&self, LoadRequest<'_>) -> LoadedRules` (domain/programs/api.txt:45) | ONE-CRATE |
| L3 | producers parsed once (RUF100) | M11; .13.19 (64 ms) | an observing rule's producers are read from the load's own parsed rules, not re-pushed as text | programs | none: `ObservationProducer { pub rule: ryo_operators::RuleOrdinal, .. }` (domain/plan/api.txt:55) already names them by ordinal | ONE-CRATE |
| L4 | one lowering per load | M9; perf rows 1, 8, 20 | `Lower::logical` called once at load over every rule, not per worker at bind; equal steps across catalogs become one node | programs (where `logical` is called); plan (`SharedSteps`, private) | none: `Lower::logical<T>(&self, &ryo_plan::Plan, &[ryo_operators::RuleOrdinal], ..)` (domain/plan/api.txt:47) | ONE-CRATE |
| L5 | faster lowering | .13.19 (412 rules 95-98 ms) | lowering's own passes | plan | none | ONE-CRATE |
| L6 | faster parse at start-up | ryoql sheet 8 (no parse bench yet) | the winnow adapter | ryoql | none | ONE-CRATE |
| L7 | frozen prepared set shared by every worker | row 13 parked 89d13a19e; M8, M12, M14; ryo-wmbk | bind, merge and screens made once per call and read by every worker; worker dictionary a layer | execute, programs, screen, operators (`PreparedProgram` without `Rc` caches), symbols | yes: `ScanWorkers::open<'p>(&self, ryo_execute::ScanInputs<'p>, ryo_table::WorkerShare) -> ryo_execute::ScanScratch<'p, Self::Store>` (application/execute/api.txt:61) has no call-level place to hold what is bound once | CROSSES-CONTRACT (with section 5: SPLITS, no further lines) |
| L8 | worker dictionary as a layer, not a copy | M12; symbols api.txt:121 note | `Dictionary::seeded` copies the base; `FrozenDictionary::layer` does not | symbols (or execute, by calling `layer`) | none: both `Dictionary::seeded(&FrozenDictionary)` (domain/symbols/api.txt:59) and `FrozenDictionary::layer(&self)` (:53) are listed | ONE-CRATE |
| L9 | language facts asked once per call | M10 | `LinkedLanguage` built once per call, not per worker at `open` | execute | none: `ScanLanguage { .., pub linked: &'p ryo_programs::load::types::LinkedLanguage, .. }` (application/execute/api.txt:63) | ONE-CRATE |
| L10 | cross-file rules run as their inputs become ready | .16.6 (owner: "you could use rayon for that") | project orders its jobs by readiness and spreads them in waves | project | none for waves (`SchedulerPort::run`, outbound/scheduler/api.txt:49). A dynamic spawn would need a new scheduler method, added only if waves fail | ONE-CRATE |
| L11 | cross-file spreading threshold | M37 (≥128 works, >1 group) | the cohort rule | project | none | ONE-CRATE |
| L12 | select kernel | 10.4 (select 64.8% of operator CPU) | select's `prepare` and kernel | operators | none | ONE-CRATE |
| L13 | antijoin probe keys; union | M6 (REMOVED; spike K2 prices it); 10.4 (antijoin 13.0%, union 7.9%) | read keys by cursor with the store's `distinct`, or gather the key column into a store table first | operators (the store's `distinct` internals if needed) | none: `TableWrite::gather` (domain/table/api.txt:92) and `Tables::distinct` (:72) are listed. Only a return of `TableRead::column_into` (:160, NO LONGER PUBLIC) would cross, and the owner struck it | ONE-CRATE |
| L14 | a cheaper semijoin or keyed read | operators sheet 7a caveat; rows 26, 36 | a narrower keyed read inside a kernel | operators | none | ONE-CRATE |
| L15 | release a step's table after its last reader | 10.4 (rows kept past their last reader); .16.3 (peak) | today every step keeps its table until the file ends | operators (`FileBuffers`) | none: `FileBuffers::release(&mut self, S::Table)` (domain/operators/api.txt:128) | ONE-CRATE |
| L16 | push tests into scans and joins | row 16 | plan writes any condition into `SelectArguments.condition` | plan | none: `RowCondition::Tested(ryo_operators::SharedExpression)` (domain/operators/api.txt:254) takes any expression | ONE-CRATE |
| L17 | prepared functions: answer per interned subject | rows 21, 22 | a regex or glob test compiled once and answered once per `TextId` | operators | none | ONE-CRATE |
| L18 | phase clocks only when asked | M18 | `thread_cpu()` around read, screen and evaluate per file | execute | none: `ScanClocks { .. }` (application/execute/api.txt:90) keeps its shape | ONE-CRATE |
| L19 | fill order and granularity | row 12 (not measured); the reverted two-step fill | the per-file cache behind `PlanInputs` and `ScreenFile` | execute | none | ONE-CRATE |
| L20 | one screen call per file, fills on demand | M15 | execute makes `ScreenFile::facts` fill on first use; screen merges its two passes | execute, screen | none: `ScreenFile::facts(&self, ryo_relations::Relation) -> ryo_screen::Facts<Self::Reader<'_>>` (application/screen/api.txt:84); `ScreenPass` (:65) stays | SPLITS |
| L21 | screen reads filled relations in place | M16 | no copy into a screen table; node cells stripped of their file number on read | execute (its `ScreenFile` impl) | none: `ScreenFile::Reader<'r>: TableRead + Copy` is listed | ONE-CRATE |
| L22 | screening: more pairs decided, cost order, caches | 10.4 (most gain); rows 11, 19, 28, 29, 35, 49 | the witness algebra and the screens' own caches | screen | none | ONE-CRATE |
| L23 | step-level early stops | rows 38, 41; operators sheet 7a | `Gate` and `empty_when` | operators | none | ONE-CRATE |
| L24 | languages intern straight into the run's dictionary | M13; symbols decision 3 (before MOVE) | the dictionary lent to `fill` becomes the run's; the store's word map becomes identity | the nine languages, execute, store | yes, in words: language/api.txt:7 states "every `&mut ryo_symbols::Dictionary` a language is handed is the file's own words". The signatures (`FactSource::fill`, :120) keep their types | CROSSES-CONTRACT |
| L25 | cheaper word translation in the store | row 39 (Django 16.29 -> 13.93) | the store's word cache behind `write_filled` | store | none: `Tables::write_filled(&mut self, &Self::Prepared, ryo_table::RowCount, &ryo_table::WordMap) -> Self::Writer` (domain/table/api.txt:71) | ONE-CRATE |
| L26 | parse and walk per language | 10.4 (11-22%); rows 33, 44 | the walker and tree writer | languages/<one language> (domain/tree for the layout) | none | ONE-CRATE |
| L27 | fill per language | 10.4 (13%); rows 24, 31 | each `Fillers::<relation>` | languages/<one language> | none | ONE-CRATE |
| L28 | a new relation, so a rule stops re-deriving a language fact | 10.4 cause 2; rows 31, 44, 56 | a catalog item, each language's fill, the rule text | relations, language (generated method), each language, the pack | yes, additive: a new `ryo_relations::catalog::collections::relations::<module>::item::<Relation>` (domain/relations/api.txt:158) and a generated `Fillers::<relation>` (outbound/language/api.txt:56) | CROSSES-CONTRACT |
| L29 | I001 and the rule-pack slowdown | row 3; ryo-fmx3.1.16.13; gate-outcome.md:121-123; ryo-wmbk | (a) rewrite the rule text; (b) a keyed join in place of the comment-by-import cross join; (c) the regex scan's cost | (a) the pack only; (b) plan; (c) operators | none | ONE-CRATE |
| L30 | a new general RyoQL operation | .16.13's fallback ("a RyoQL operation .. general") | a new operator word with its kernel and screening meaning | operators; plan (lowering, private); ryoql only for a new argument shape (private) | yes, additive: a new variant of `pub enum ryo_operators::operator_catalog::types::OperatorCall` (domain/operators/api.txt:144) and its arguments struct | CROSSES-CONTRACT |
| L31 | answers as store tables | M1; draft execute decision 5 | `AnswerRows` laid out as a table | store | none: `Tables::Answers: ryo_table::TableRead + Send + Sync + 'static` (domain/table/api.txt:77) is opaque | ONE-CRATE |
| L32 | answer words without the lock | M2 | `Words` behind `Arc<RwLock>` inside `AnswerRows` | store | none | ONE-CRATE |
| L33 | hand-over read in place, not renumbered by copy | M3, M4 (the removed `lend`) | `renumber` returns a mapped view instead of a copy | store | none: `Tables::renumber(&mut self, Self::Packed, ryo_table::FileRenumbering<'_>, ryo_table::WordRenumbering<'_>) -> Self::Packed` (domain/table/api.txt:75) | ONE-CRATE |
| L34 | pool the retained columns | M47 | `write_retained`'s columns from the worker's pool | store | none: `Tables::write_retained` (domain/table/api.txt:70) | ONE-CRATE |
| L35 | pool sizes and budget | rows 37, 54; 10.4 (teardown and allocation about 12%) | size classes, room, per-worker budget | store | none | ONE-CRATE |
| L36 | carry fewer columns and rows out of each file | 10.4 ("cross-file rules carry every row of their cut input"); row 7 carry half | the cut moves filters before the crossing and narrows `Crossing.columns` | plan | none: `Crossing { .., pub columns: ryo_operators::ColumnSet, .. }` (domain/plan/api.txt:91) | ONE-CRATE |
| L37 | cache adapter internals | cache sheet 7 (fc1631d5b1, cdde3779e1, 1654f52371, 9d7c6fc751) | shards, short-key digest, append only the changed records | cache | none | ONE-CRATE |
| L38 | warm-run cost around the cache | cache sheet 5c, decision 6 | stat per file and tree walk dropped; no write on an unchanged store | lint | none | ONE-CRATE |
| L39 | one edit re-runs only the changed file's cross-file part | the 177 ms bar; .16.5, .16.10, .16.11; cache sheet 7 ("what the draft does not reach") | each file's crossing blocks kept between runs and restored for unchanged files | table (a kept form of `Packed`), store, project (accept restored blocks), lint (write them into `KeptScope.files`) | yes: the table listing has no kept form of `Packed`, and project has no way to take a restored block. Today's line is `CrossFileSink::rows(&mut self, FileId, CrossingOutput, S::Packed, &[PartialRead])` (application/execute/api.txt:113). Cache needs none, since `KeptScope { pub whole: KeptRecord, pub files: BTreeMap<KeptKey, KeptRecord> }` (outbound/cache/api.txt:62) holds opaque bytes | CROSSES-CONTRACT |
| L40 | scoped Tastemaker requests touch only their files | .16.1 (half the 294 cases read one file; parses 6,856 -> 9,072) | a scoped request reads and parses only the files in its scope, each once per call | lint | none: `Rule { .., pub include: Vec<ryo_lint::Glob>, pub exclude: Vec<ryo_lint::Glob> }` (inbound/lint/api.txt:85) | ONE-CRATE |
| L41 | one Python file in many versions read once | .16.9 | the project environment keyed by content, not by version | execute (its `FileProject` bridge over corpus's memo) | none | ONE-CRATE |
| L42 | session without a thread-local or the owner thread | M19 | a lock in place of `on_owner` | lint | none: `SchedulerPort::on_owner` (outbound/scheduler/api.txt:50) stays listed, unused | ONE-CRATE |
| L43 | decoding answers | 10.4 (2-3%) | lint's decode of `AnswerRows` (M44) | lint | none | ONE-CRATE |
| L44 | the 25 Nov join loss, its CPU and peak half | gate-outcome.md:420 (Django 5.77 -> 7.80 s, peak 272 -> 433 MiB; no split on record); ryo-wmbk | unknown until split | candidates: execute (the per-file driver, `check_session.rs`, 145 commits), lint, programs | unknown | SPLIT FIRST |
| L45 | `query run`, one large query | .16.12 (2.18 -> 2.66 CPU-s, 87 -> 115 MB) | unknown: in read, parse or evaluation of the function relation | candidates: execute, operators, languages/rust | unknown | SPLIT FIRST |

## 2. Per-lever notes

Notes are given only where the table needs a reason.

- **L1, L2 (one admission).** The lint sheet's Aim 3 lists "row 6's one load (programs)" as still crossing. Under the
  listings it is two separate changes. Lint builds one `LoadRequest` per call; this is the empty epoch, 19 ms. Programs
  types once inside `load`; this is the 103 ms. Neither touches the other's listing, so each is measured alone on Python
  start-up (nf139 297.8-299.1 ms, gate-outcome.md).
- **L3.** The plan and ryoql sheets list "the RUF100 room (ryoql, plan, programs)" as crossing. That room is now on the
  listings: `RuleRole::Observed` (domain/plan/api.txt:73) and producers by ordinal (:55). The programs sheet's REVIEW 29
  Nov H2 note puts M11 in `load/service.rs`, so the lever is now programs alone.
- **L4.** The REVIEW 29 Nov H2 note places the per-worker merge in `bind/service.rs`. Moving the one `logical` call into
  `load` is a programs change. Plan's hash-consing (`SharedSteps`) is private to plan. The plan sheet's decision 3
  guard still holds: the cut stays per rule (`PlannedRule.cut`).
- **L7 (row 13).** Measured as a whole only: ten workers on fastapi took 3.619 against 1.380 CPU-s, and prep 1.637
  against 0.351 s. That was the prototype against the tip, not build 139 (symbols/sheet.md:448, :574-575).
  - Each part except one is already private:
    - programs: a second `Bind` (the REVIEW H2 note);
    - operators: `PreparedProgram` caches made `Sync` at prepare, in place of `Rc` and lazy (M8);
    - screen: `Screens: Send + Sync` (screen/sheet.md:618);
    - symbols: L8.
  - What is missing is a place that lives for one call and that every worker reads. `open` takes `ScanInputs` by value,
    per worker, and lint builds them. So the bound set must either ride in `ScanInputs`, which changes execute's listing
    and lint's composition, or come from a call-level step that execute owns.
  - The earlier draft had `ScanLanguage { connection, screens }` (execute/sheet.md:361), and MOVE 29 Nov removed it. The
    smallest shape is section 5's `share` seam: move-only today, with execute owning the once-per-call step later.
  - Word identity, the condition that makes it correct: what bind and `prepare_screens` intern must be the same
    `TextId` in every worker. With the seam, execute binds into one call-level `Dictionary` seeded from
    `Programs::symbols()`, freezes it (`Dictionary::freeze`), and each worker takes `FrozenDictionary::layer()`. All
    three calls are listed today.
- **L10.** The owner's rayon remark. Waves are spreads over the existing `SchedulerPort::run`, inside project. A dynamic
  spawn (a task started when its inputs are ready) would add a `SchedulerPort` method, and is to be added only if
  measured waves leave wall time on the table. Rows 13 and 54 are the ten-worker levers on record. This one has no
  measurement.
- **L13.** M6 was REMOVED by the owner, so the build reads probe keys by cursor and dedups them through the store.
  Spike arm K2 prices that against build 139's copy (scope-table-spike-c2.md). If the cursor read loses, gathering the
  key column into a store table (`gather`, then `distinct`) is still operators alone. The cells end in the store, so
  NOCOPY holds.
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
- **L29.** The rule pack is a benchmark asset, not engine code. The owner, 29 Nov: "we dont want an engine built around
  rules we're benchmarking on" (ryo-wmbk). So the rule text comes first. Then come general levers: a keyed join chosen
  by plan where a cross join filters on equality, and a prepared regex in operators. Both help every rule. Gate-outcome
  says no Python CPU cell can reach the c63 figures until this closes.
- **L30.** Only additive lines in operators. Ryoql reads operator words through `E::Operators`, and its operation
  shapes are private. Plan matches only the variants it needs, with every other variant meaning "every column" (plan
  decision 6(a)). Screen reads a step's meaning from operators' `StepSummary` (M39). So a new variant touches plan's
  lowering and, for a new argument shape, ryoql's grammar, both privately.
- **L31-L35.** Each sits behind an opaque associated type (`Answers`, `Packed`) or a store call (`renumber`,
  `write_retained`, `write_filled`, pools), which is what the table spike and the MOVE audit were for. The table sheet
  says it plainly: "a perf change lands in the store .. without touching this listing, which is the point of the crate".
- **L39.** See section 6. It means keeping carried rows between runs: the 48.9 MB of fastapi's 53 MB whole-session
  store (project decision 3). The owner decided against that store (M26 KEEP: findings only, bead ryo-fmx3.1.11.14).
- **L44.** The command to split it is in gate-outcome.md:420 (`price-line-run.py <rev> <images> cg fastapi dagster`,
  then `price-root-split.py`). Run it with `PRICE_BY_CRATE=1` on the rebuilt tree, which attributes instructions per new
  crate. Once split, each part gets its own row here. Nothing on the listings is known to block any candidate.

## 3. Not levers, and why

- **In the build already, not future:**
  - K, the findings-only kept store (M26), with 5b' (cross-file answers replayed on a full hit, part of the draft; not owed at the gate since K's Django warm 87 ms is inside NF 6.67% [changed: FIXES 29 Nov: was "owed at the gate"]);
  - variant C's table (M25);
  - the whole-call memo dropped (M27);
  - the per-worker budget (row 54);
  - generic `Rows` in python's 26 helpers (languages sheet).
- **Lost designs, not to be repeated** (10.4; perf-gains rows 15, 26, 27, 34, 46-48):
  - several files through one operator start;
  - exact keyed probes in the screen;
  - rules as programs anchored at a node;
  - a typed projection kernel and a fused tuple-at-a-time pass;
  - set-at-a-time engines;
  - keyed or demand-driven evaluation at run time;
  - batching across files;
  - pushing whole inputs before a kernel (M7, which would lose lazy sources and the early exit of 263,799 empty selects).
  
  Each would have been one crate under the drafts: execute, screen, plan and operators, according to the sheets' Aim 3
  paragraphs.
- **Bugs and tools, not levers:** ryo-fmx3.1.14 (edit scenarios), ryo-ffn1 (the perf tool), ryo-fmx3.1.16.14
  (measurement features), and Tastemaker's own host-side 8 s in an edit rerun (.16.11; outside the Ryo bar).

## 4. Measuring tools that already exist (facts)

- Per crate: `price-root-split.py` with `PRICE_BY_CRATE=1` gives Callgrind instructions by new crate, old against new.
  The STEP-COSTS ledger (operators' `Profile`, M46) splits CPU by operator.
- Per kernel: main's operators `kernels`/`graphs` divan benches, restored by the operators work order, and python's
  `fillers` bench. Ryoql's bench is an empty divan main, and nothing at the tip benches a kernel today.

## 5. Proposed sheet changes for each CROSSES-CONTRACT lever

**L7, frozen prepared set: add a call-level seam to execute's listing now.** Today's body is move-only:
- `share` wraps the inputs.
- `open` binds, merges and prepares screens per worker, exactly as build 139 and M8, M12 and M14 do.

Row 13 then lands inside execute, alongside the private `Sync` work in operators and screen. The shape has no `Option`
and no bare primitive, and copies nothing: `Shared` borrows what `ScanInputs` borrows. In application/execute/api.txt,
replace line 61 and add two lines (USE CASES):

```
pub type ryo_execute::inbound::use_cases::scan::interface::ScanWorkers::Shared<'p>: Sync  [new: LEVERS 29 Nov (levers.md L7): what one call's workers all read; at build 139 it holds the ScanInputs and nothing else (M8, M12, M14 unchanged); perf row 13 later fills it with the bound programs, the screens and the frozen words]
pub fn ryo_execute::inbound::use_cases::scan::interface::ScanWorkers::share<'p>(&self, ryo_execute::ScanInputs<'p>) -> Self::Shared<'p>  [new: LEVERS 29 Nov (levers.md L7): called once per call by lint before it spreads the jobs; binds nothing at build 139]
pub fn ryo_execute::inbound::use_cases::scan::interface::ScanWorkers::open<'s, 'p>(&self, &'s Self::Shared<'p>, ryo_table::WorkerShare) -> ryo_execute::ScanScratch<'s, Self::Store>  [changed: LEVERS 29 Nov (levers.md L7): was `open<'p>(&self, ryo_execute::ScanInputs<'p>, ryo_table::WorkerShare) -> ryo_execute::ScanScratch<'p, Self::Store>`; the worker still binds, merges and prepares its screens here, as build 139]
```

The rest of the change:
- **Lint's sheet:** its use case calls `share` once per call before `LintEnv::Spread`, and each job calls `open(&shared,
  share)`. No lint line changes.
- **Execute's tests (section 6):** add `share_binds_nothing` (count `intern` calls on a frozen `Programs`, as row 13's
  missing seam test at execute/sheet.md:717). It holds now and must hold after row 13 lands.
- **Its cost:** one method and one associated type, crossed once per call (form C territory, though it is static here).

**L24, interning straight into the run's dictionary: no change now.** It stays a cross-crate change. Reason: the work is
split by design. The fill is the language's, the dictionary is symbols', and the translation is the store's. The
store's `write_filled` already confines the gain on record (row 39) to one crate (L25). If it is ever done, the only line
that changes is the comment contract at outbound/language/api.txt:7. Signatures keep their types.

**L28, a new relation: no change now.** It is additive by design: one catalog item at domain/relations/api.txt:158,
generated `Fillers::<relation>` at outbound/language/api.txt:56, each language's fill, and the rule text. No existing
line changes. Making it one crate would mean a second catalog, which one-definition-per-concept forbids.

**L30, a new RyoQL operation: no change now.** It is additive in operators only. When an operation is added, its lines
take this form:
```
pub enum ryo_operators::operator_catalog::types::OperatorCall::<Name>(ryo_operators::<Name>Arguments)  [new]
pub struct ryo_operators::operator_catalog::types::<Name>Arguments { .. }  [new]
```
Plan's lowering and ryoql's operation shapes are private. Check before relying on this: plan's matches over
`OperatorCall` keep a fallback arm (decision 6(a)), so a new variant does not force a plan edit beyond lowering.

**L39, keeping each file's cross-file contribution: proposed lines only if the owner reopens K.** These are the smallest
shape: a kept form of a packed block in the table, and a way for project to take it back. They are not proposed for the
sheets now (section 6).

```
pub struct ryo_table::tables::types::KeptBlock(pub Box<[u8]>)  [new: a packed block in the store's own byte form, worker numbers inside]
pub fn ryo_table::tables::interface::Tables::keep(&mut self, &Self::Packed) -> ryo_table::KeptBlock  [new]
pub fn ryo_table::tables::interface::Tables::restore(&mut self, &ryo_table::KeptBlock, ryo_table::FileRenumbering<'_>, ryo_table::WordRenumbering<'_>) -> Self::Packed  [new: the two maps already on the listing, as `renumber` takes them]
pub fn ryo_cross_file::Handover::restored(&mut self, ryo_relations::FileId, ryo_programs::CrossingOutput, S::Packed)  [new: an unchanged file's block, in place of re-running its per-file part]
```

Lint would write each `KeptBlock` into the file's `KeptScope.files` record, with no cache line, and keep the words the
blocks name.

## 6. Owner decision

**L39 against the one-edit bar.** The one-edit bars (Django 177 ms, pandas 177, fastapi 122, dagster 228) come from the
old image's `retained.rs`. Cache sheet :257-259 and :611-612 (FACT 29 Nov) say that image "replayed every program per
file with no file-local guard". It reused cross-file findings for unchanged files even when another file had changed,
which is not correct for cross-file rules.

The options:
- (a) Keep the findings-only store (K, the owner's decision) and take K plus 5b' as the one-edit target: Django 475 ms
  against build 139's 2,313 ms.
- (b) Reopen K and keep carried blocks between runs (section 5's four lines). The store would grow again, by up to
  about 49 MB on fastapi against K's 0.84 MB.
- (c) Keep the bars and find another route through the cross-file phase.

**My pick: (a).** [changed: PROFILING 29 Nov: owner to decide; bar unchanged] The 177 ms figure was set by an incorrect replay. The store-size bar (no bigger than the old image's)
and K are both owner decisions. And L36 (narrower crossings) and L11 (spreading) can cut the cross-file rerun inside one
crate each without keeping rows.

**Everything else needs no decision.** Section 5's L7 seam is a listing addition for the sheets' author. It is move-only
and settled by the owner's "move, don't redesign" and rule 3 of PATTERN.md.
