# screen: one page
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.149; review.md; sheet 5r): the screen runs twice per file, told apart by `ScreenPass`; it is prepared per worker, from the worker's bound programs, interning its words into the worker's dictionary; decision 7 is decided (PICKS 29 Nov) [changed: RECHECK 29 Nov: J3: was "decision 7 is open"].
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132; dataflow.md D16-D19; sheet 5df): this crate calls relations' `Description` (`class_of` when the screens are prepared, as build 139's pair screen did); named on the listing's CALLS line.

**What it does.** Before a file's rules run, decides for each one whether it can find anything in that file: no
(skip it), maybe (run it), only through inputs carried from other files, or "exactly these nodes" (no run needed).

**Where that code is today.** 19 files of the executor (`pair_summary.rs` and its nine sub-modules, `pair_checks.rs`,
`pair_skip.rs`, `check_session/pairs.rs` and a few small ones): 6,882 lines without tests and 271 public items, driven
by a 23-parameter call that reaches into the driver's state, and prepared again on every worker. The new crate is
still prepared on every worker (as build 139 does; sharing one is a later perf step), with 39 public items [changed: REVIEW 29 Nov: J3: was "prepared once per language and shared, with 34 public items"].



**How it is measured.** Its services take the measuring kit through `new` (`PrepareScreensUseCaseImpl::new`, `ScreenUseCaseImpl::new`, `PriceService::new`, `ClausesService::new`, `WitnessRunService::new`) and call it at 14 named points (`screen.prepare_screens`, `screen.prepare.live`, `screen.prepare.proof`, `screen.prepare.rows_and_skips`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (3). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// What the crate offers: two use cases, one method each, named by their full paths (TM 28 Nov).
// `execute` prepares the screens when it opens a worker and calls `screen` twice on each file (REVIEW 29 Nov: was "Lint prepares").
pub trait PrepareScreensUseCase: Send + Sync {   // ryo_screen::inbound::use_cases::prepare_screens::interface
    /// Per worker: once per language it reads (`Claimed`), and once for files no language claims (`Unclaimed`).
    fn prepare_screens(&self, programs: &Programs, bound: &BoundPrograms, target: ScreenTarget<'_>,
                       words: &mut impl Intern) -> Screens;   // REVIEW 29 Nov: the worker's binding and dictionary
}
pub enum ScreenTarget<'a> { Claimed(&'a ScreenLanguage<'a>), Unclaimed }
pub trait ScreenUseCase: Send + Sync {           // ryo_screen::inbound::use_cases::screen::interface
    /// Twice per file: `Contents` before execute fills the file's facts, `Checks` after; one verdict per rule.
    fn screen<F: ScreenFile>(&self, screens: &Screens, pass: ScreenPass, rules: &[RuleOrdinal], file: &F,
                             scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);   // DI 28 Nov: no dictionary argument
}
pub enum ScreenPass { Contents, Checks }   // REVIEW 29 Nov: build 139's two screens, told apart
// What goes in, once per language.
pub struct ScreenLanguage<'a> { kinds: &'a [NameText], fields: &'a [NameText],
                                words: SourceWords, relations: &'a [RelationOffer] }
pub struct RelationOffer { relation: Relation, offered: Offered }
pub struct Offered { numbered: Numbering, expands: Expansions, available: Availability, absent: Presence }  // enums, no bool
// What comes out, per rule per file.
pub enum Verdict { Skip, Run, Absent, Answered }
// How execute acts on a verdict (public again, RECHECK 29 Nov: A4, A5: execute publishes `Answered` rows and hands `Absent` inputs up empty)
impl ScreenScratch { fn absent(&self, rule) -> &[Presence];                         // for Absent: which carried inputs
                     fn located(&self, screens, rule) -> impl Iterator<Item = LocatedNodes>; }  // for Answered: the nodes
pub struct LocatedNodes<'a> { columns: &'a [LocationColumn], nodes: NodeSet<'a> }    // NodeSet::iter yields each Position once
impl Screens { fn asked_first(&self) -> &[Relation]; fn requirement_programs(&self) -> Count; }   // RECHECK 29 Nov: + the counter build 139 printed
impl ScreenScratch { fn literal_positions(&self) -> Count; }   // RECHECK 29 Nov: build 139's `literal_positions`, read by execute per file   // REVIEW 29 Nov: `symbols` left the crate (decision 7)
```

### PORTS

```rust
// What it must be handed: the file being screened (implemented by `execute`; a value trait, not a port). Per file or relation.
pub trait ScreenFile {
    type Tree: TreeRead;
    fn tree(&self) -> &Self::Tree;  fn source(&self) -> ByteSlice<'_>;  fn path(&self) -> SourcePath<'_>;
    fn words(&self) -> PositionWords<'_>;          // the file's words, when a rule asked for them
    fn complete(&self) -> Completeness;            // which projections the language says are complete
    fn read_in_part(&self) -> &[Relation];         // relations only partly read; never fills
    fn rows_known(&self, relation: Relation) -> RowsKnown;                         // never fills
    type Reader<'r>: TableRead + Copy where Self: 'r;  // NOCOPY 28 Nov: the filled relation, lent in place
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>>;  // fills on first ask; was `column_into` (a copy)
    fn any_word(&self, relation: Relation, column: ColumnNumber,
                test: impl FnMut(TextId) -> WordMatch) -> WordScan;                     // never fills
}
// The three parts the use cases are handed through `new` (PROFILING 29 Nov), swappable; the crate's own services
// implement them. A test or an edge may hand its own. [changed: RECHECK 29 Nov: J3, A2]
pub trait Price: Send + Sync { fn arrange(&self, program: &mut WitnessProgram); }   // the cost order, per worker per language
pub trait Clauses: Send + Sync { fn contents<F: ScreenFile>(&self, screens: &Screens, rules: &[RuleOrdinal], file: &F,
                                 scratch: &mut ScreenScratch, verdicts: &mut [Verdict]); }   // the contents pass, per file
pub trait WitnessRun: Send + Sync { fn checks<F: ScreenFile>(&self, screens: &Screens, rules: &[RuleOrdinal], file: &F,
                                    scratch: &mut ScreenScratch, verdicts: &mut [Verdict]); }  // the checks pass, per file
pub struct WitnessProgram { .. }   // opaque: build 139's compiled witness program
// What the port answers.
pub enum PositionWords<'a> { Projected(&'a [TextId]), NotProjected }    pub enum Facts<R> { Rows(R), Unknown }
pub enum RowsKnown { Rows, NoRows, Unknown }    pub enum WordScan { Matched, NoneMatched, Unknown }
```

### FACTORIES (not a contract)

```rust
// how it is built (PROFILING 29 Nov): each takes its parts and the kit `I: Instruments`, generic [changed: RECHECK 29 Nov: J3: was "`new()`, nothing handed in"]
PrepareScreensUseCaseImpl::new(price: P, kit: I)        where P: Price
ScreenUseCaseImpl::new(contents: C, checks: W, kit: I)  where C: Clauses, W: WitnessRun
PriceService::new(kit: I)   ClausesService::new(kit: I)   WitnessRunService::new(kit: I)
```

Private now: the point type `ScreenPoint` (PROFILING 29 Nov) and the precursors that left earlier, each listed with its reason under NO LONGER PUBLIC in api.txt [changed: RECHECK 29 Nov: A4, A5: `LocatedNodes`, `NodeSet`, `Occupancy`, `LocationColumn`, `ScreenScratch::absent` and `located` are public again: execute needs them to act on `Answered` and `Absent`; was "13 lines leave the public surface, among them `LocatedNodes`, `ScreenScratch::absent`, `ScreenScratch::located`"]. [changed: REVIEW 29 Nov: A5, J3: was "9 items"; `Screens::symbols` and `ScreenLanguage.number` left the crate]

`F: ScreenFile` is a type parameter, not a `dyn`, so the per-file calls are fixed at build time.

## The contract: what it promises

1. **It never changes a finding.** A rule is `Skip` only when it provably finds nothing; anything it cannot read
   (`Unknown`, or a relation read in part) counts as "maybe", never as "nothing".
2. **Prepared per worker, as today.** `Screens` is built when a worker opens, once per language it reads, then read-only. [changed: REVIEW 29 Nov: J3 (M14): was "Prepared once, shared by every worker"]
3. **Two calls per file, as today.** `Contents` reads no fact and runs before execute's fill; `Checks` runs after it and never undoes a `Skip`. [changed: REVIEW 29 Nov: J3 (M15): was "One call per file"]
4. **It only reads.** It never runs a rule, writes a row, carries anything across files or decides whether a rule
   applies to a file; `Answered` hands back the nodes and `execute` writes the rows.
5. **No layout leaks.** Nodes leave as a `NodeSet`, never as a bit mask or table type.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `screen` may depend on exactly 9 crates (`table`, `tree`, `symbols`, `relations`, `operators`, `plan`, `programs`, `language`, `measure`) [changed: RECHECK 29 Nov: J3: + `measure`, PROFILING 29 Nov]; any other import fails to build. A compile-time assertion holds `Screens: Send + Sync` (lint's session keeps it). | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-screen` and `nu-hex-screen` (inside: `inbound` → `application` → `domain`/`outbound`, never back). | pre-commit and CI |
| Contract tests in the crate | 7 tests carried from today (4 content-screen tests, partial reads, reserved words, the empty word). To write, as none exist today: forcing every verdict to `Run` gives the same findings; `Answered` rows equal evaluated rows; the port's guards (`Unknown` and partial reads never give `Skip`; the three probes never fill); a clause word and a file word share one number; two workers each preparing their own `Screens` answer alike; the contents pass reads no fact and its skips stand; the crossing counters equal the cells read. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md); instructions in this crate no more than 0.2% worse. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Where does each operator's "can this produce rows" meaning live? **In the operators crate (`Gate` and the step
   summary); the screen keeps only its language-aware part**, so a new operator is screened from its own folder.
   Accepted 29 Nov (owner: accept all picks for now): each operator's "can this produce rows" lives in operators (`Gate`, the step summary); the screen keeps only its language-aware part.
2. May the screen answer a rule itself ("exactly these nodes") rather than only filter? Made 28 Nov (owner: make it now): **yes, keep it**,
   with the missing test that its rows equal the evaluated rows written in the same landing.
3. Prepare once per language and share it across workers, rather than once per worker? **Yes.**
   Accepted 29 Nov (owner: accept all picks for now): prepare once per language and share it across workers.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M14): prepared per worker at execute's `open`, its clause words bound into the worker's dictionary, as build 139's `Retained` per `ReaderState` (`check_session.rs:843-847`, `:904`; `pairs.rs:427-436`); one shared `Screens` is a later perf iteration. The pick above is withdrawn.]
4. One `screen` call per file with fills on demand, rather than two calls with a fill in between? **One call.**
   Accepted 29 Nov (owner: accept all picks for now): one `screen` call per file, fills on demand.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M15): two calls with execute's fill between them, as today: the contents screen (`check_session.rs:1175`), the fill (`:1223`), the checks screen (`:1286`); one call with fills on demand is a later perf iteration. The pick above is withdrawn.]
5. "Does this rule apply to this file at all" (rejected syntax): **stays in `execute`**, not here.
   Accepted 29 Nov (owner: accept all picks for now): "does this rule apply to this file at all" stays in `execute`.
6. May crates in the same layer import each other when there's no loop (`execute` calls `screen`)? **Yes**, written
   into the plan's import rules.
   Accepted 29 Nov (owner: accept all picks for now): same-layer imports are allowed when there is no loop (`execute` calls `screen`), written into the plan's import rules.
7. How do the screen's own words reach a worker's dictionary? **`prepare_screens` writes them into the worker's dictionary
   it is lent**, as build 139 does and as programs' binding and operators' preparation now do. The other way, a frozen
   word list that execute builds the dictionary from, no longer fits, because the binding needs the dictionary first.
   It means one owner-approved exception to "no call takes a dictionary", for the per-worker preparations.
   REVIEW 29 Nov: the listing was drafted to the pick.
   Accepted 29 Nov (owner: "sure whatever those look fine"): `prepare_screens` writes the screen's own words into the worker's dictionary it is lent, as build 139 does; the lend is PATTERN.md section 7's "lent within one call, never kept" (pick 1), no further exception.

## Callers to update

REVIEW 29 Nov (review.md, needs other crates): execute's `open` prepares the screens per worker (its `ScanEnv` names `PrepareScreensUseCase`; `ScanInputs` carries the languages' `ScreenLanguage`, not prepared `Screens`), calls `screen` twice per file with `ScreenPass`, and lends `prepare_screens` the worker's `BoundPrograms` and dictionary for each language (decision 7); lint stops preparing screens per run; the probe's paths follow; gate-outcome.md drops screen from row 13.

Applied 28 Nov (DI, bead .114): execute's per-file view, which implements `ScreenFile` over the worker's scratch, holds the worker's dictionary layer; `screen` and `column_into` no longer take it (PATTERN.md rule 3: per-worker state lives in the worker's scratch).

Applied 28 Nov (reconcile). programs: `reads`/`reads_unclaimed`, `input`/`input_unclaimed` (already; `FileLanguage` stays execute's, not moved to programs); language: `source_words -> SourceWords` (already); lint step 4: `prepare_unclaimed` for unclaimed files, L6 `coverage`; execute: `ScanInputs.unclaimed` from `prepare_unclaimed`, the port answering `PositionWords`/`RowsKnown`/`WordScan`.

Applied 28 Nov (domain reconcile): `Tables`, `Lookup`, `Intern::reserve`; `src/domain/screening/` is a concept with interface `Screening` (nu-hex 0.4.0).

**Full detail for a builder:** `sheet.md` (about 780 lines) and `api.txt` (about 180 lines). You don't need them to decide.
