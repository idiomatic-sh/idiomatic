# Adversarial review: application/project (bead ryo-fmx3.1.13.23.4.61, 28 Nov)
Reviewer wrote nothing here. Read: COMMON.md, sheet.md, api.txt, review.md, perf-gains.tsv, domain/table/spike.md, and
the table, execute, programs, symbols, relations, operators, language, scheduler, store, cache and lint listings/sheets.
Code read at TIP 2a207464c (`X` = crates/ryo/crates/executor/src) and MAIN f4ae3bd802, read-only.

## Blocking (contract viability)
**V1. `run` is per request; lint calls it once per call, and `Handovers` is consumed.** sheet 5b, 9 ("`run` once per
request") vs inbound/lint sheet.md:269 and :437 ("`run` once per call"). Lint scans each file version once for all
requests (lint sheet.md:259), so one worker's `Handover` holds the carried tables of every request; a per-request `run`
that takes `Handovers` by value serves only the first. `CrossFileRun` names no request files (the tip's `Work::Closed
{ files, inventory, .. }`) and `CrossFileAnswer` is keyed by `rule` alone. The tip groups closed work across requests by
rule (X/check_session/replay/batch.rs:781), answers an equal binding once (:800), releases a carried table after its last
reader across requests (:864), and keys one project population by (root, authority, inventory) shared by requests
(:332). Row 7's release and row 23's sharing both depend on seeing every request.
Fix (applied): `run` once per call over `CrossFileRun.requests: &[CrossFileRequest]` (population, rules, files, hosted);
`CrossFileAnswer.request: RequestNumber`; `project_population` once per project per call; `run` returns the answers.
**V2. No `Send`/`Sync` anywhere, so the multi-worker path does not compile.** api.txt:27-34. Lint fills one `Handover`
per worker inside `SchedulerPort::run`'s `Box<dyn FnMut(JobNumber) + Send>` jobs (scheduler api.txt:2) and hands it to
the coordinator; `run`'s jobs share the joined tables. That needs `S: Send`, `S::Table: Send + Sync`; `TablePort`
promises neither, and the tip's `Table` is `Rc` (X/check_session/frontier.rs:449-480 copies every block into a
`CarriedBlock` to cross). `ProjectTablesPort: Sync` (execute api.txt:169) cannot be implemented by a
`ProjectPopulation` holding `&dyn FileProject` (no `Sync`; language api.txt:171).
Fix (applied): the bounds are stated on `receive`, `run`, `Handover`; `observe` is `&(dyn FileProject + Sync)`. That the
store can meet them is decision 2 (R3a), now a precondition, not an option.
**V3. `receive` cannot write the translated table.** api.txt:27 has no store, but translating symbol and node cells
(the tip's `World::carry`, frontier.rs:304-405) writes a new table, and `TablePort::write` needs `&mut S`.
Fix (applied): `receive` takes the worker's `&mut S`. Lint cannot then pass `ScanScratch::store()` (`&mut self`) and
`ScanScratch::symbols()` (`&self`) at once: execute needs a split borrow (Needs other sheets).
**V4. execute's `ProjectTablesPort::file_tables` cannot be implemented here.** It is `Layout::read_file` then
`Layout::slice` (sheet 5b), and `read_file` asks the file's own language (`reader.file_entries`, `file_rows`,
X/check_session/project.rs:196-233, called with `parser, unknown, &mut run` at check_session.rs:1403) and interns every
project Symbol cell in the file's dictionary (`run.sym`, project.rs:172). The port passes neither the file's language
nor a dictionary. Needs execute (below).
**V5. The per-request route is dropped.** `project::layout` answers `Option<Layout>` (project.rs:58): `None` when the
project read has partials or refusals (:76), a relation has two File columns or Node/Span cells; then the rule takes the
closed path instead of reading its slice in the visit (batch.rs:288-302; test project_test.rs:158, which sheet 6 says
is "carried here"). `project_population` is infallible and always lends. Fix (applied):
`ProjectPopulation::per_file(&self, RuleOrdinal) -> bool`; lint routes on it (Needs other sheets).
**V6. Operators have no cross-file frame.** sheet 5b says `run` evaluates through `RunUseCase::run`; the tip evaluates
with `frame.after_last_file = true` (X/finish/session.rs:235), which changes kernels in finish.rs:1841, :1985, :2313,
filter_order.rs:44, known.rs:71, :103, walk.rs:19 and select_kernel.rs:918, the last being the key read through the
carried posting (row 23's path). operators api.txt:22 takes no mode; R7 asked only for empty roots and tree. Needs
operators.
**V7. Cross-file rows are never located.** The tip locates closed rows after evaluation from bytes kept from the visit
(`locate_closed`, X/check_session.rs:284-297, called at batch.rs:849). `CrossFileAnswer.answer` is execute's
`RuleAnswer::Rows`, "rows already located" (execute api.txt:194), but `run` holds no bytes. Fix (applied, owner to
confirm): `CrossFileRequest.files` carries each file's `FileVersion`; decision 8 asks who locates.

## Performance (live rows 4, 7, 23; also 18, 13 parked, 14/53 through decision 3)
**P1. Row 7 loses its no-payload columns.** The tip carries a column no closed reader observes as
`Words::Constant(NULL)` and an all-home File column as `Words::Constant(origin)` (frontier.rs:329, :333): no cells.
`TableWrite::column(&[CellWord])` (table api.txt:43) takes a full column; the carried table would hold one word per row
per unobserved ordinal. Needs table/store: a constant column with no payload (or the store detecting it).
**P2. Row 23's key read cannot be built in this crate.** The tip's joined input keeps its state across kernels and
requests: `materialized: OnceCell<Rc<Table>>` (X/finish/population.rs:381), offsets, and per-block postings
(`RefCell`, :164). A reader over many pieces implemented here either searches pieces per `ColumnRead::at` (a per-cell
cost, the spike's lesson) or holds a private column layout (forbidden in this crate), and it cannot materialize into
the store from `TableRead::column(&self)` (no `&mut S`). `matching` was crossed 0 times in the spike (spike.md
"never crossed"): unproven. Fix (applied to 5c R3b, api private line): the joined input is a store table made from the
pieces, its whole form and postings lazy inside the store, held for the run, never a reader built per kernel or cell.
**P3. Row 23's second half is not where the sheet says.** "project 29.306 -> 3.565" is 312e6c6d46, "Restrict closed
inputs by subject": `subject_scope::restrict` (session.rs:227) rewrites the executor's node memo by admitted file
subject using a plan walk compiled at run time (subject_scope.rs:104, :141-176). Under the draft that is operators'
node state and a plan fact. Fix (applied to section 7 and aim 3): row 23 crosses into plan (the subject column per cut
input, computed at load) and operators (restrict a node's rows).
**P4. `Reuse` would not land here alone.** The per-node memo seeds node results into the executor (`exec.run_memo[i] =
Some(table)`, session.rs:217); `FileBuffers` has no entry for it (operators api.txt:279-284). Only `readers::Evaluated`
(an equal rule over equal inputs answered once) lands inside `run`. Aim-3 list corrected.
**P5. Small cohorts stay serial.** The tip spreads cross-file work only with no kept store, more than one worker, at
least 128 works and more than one group (batch.rs:766); otherwise one thread, "without reconstructing a word table and
posting caches on each worker". Fix (applied, 5b): the threshold is private to `run`.
**P6 (no measured gain lost).** `receive` translates every carried symbol cell into a second per-worker layer, as the
tip's `carry` does; execute's scan layer already lives until `close` (execute sheet 5b), so a later change could number
the hand-over in that layer and translate once per worker at the join (as `receive_blocks` does). Recorded, not drafted.
Kept as drafted: rows 4 (lint and language decide per file; this crate builds no environment), 18 (one table per rule),
13 (`Handover::new` layers over the frozen dictionary), 14/53 (decision 3). Crossings: `receive` and `file_tables` once
per file, `run` once per call, `budget` once per rule (`dyn`, cold), `observe` once per entry looked up.

## Needs other sheets (not edited)
- application/execute: `ProjectTablesPort::file_tables` takes the file's `ScanLanguage` (or `None`) and the worker's
  `&mut ryo_symbols::Dictionary` (V4); a split borrow `ScanScratch` -> (`&mut S`, `&Dictionary`) (V3);
  `ScanFile.observe` and the port's population are `Sync` (V2); R1's two refusals; `RuleAnswer::Rows` "already
  located" holds for cross-file answers only under decision 8 (A).
- inbound/lint: one `CrossFileRequest` per request with cross-file rules, `project_population` once per (root,
  authority, inventory), a rule routed to its in-visit form only when `per_file` holds (V1, V5); the `Handover`s live
  across requests until `run`.
- domain/operators: a cross-file frame in `RunUseCase::run` (V6); either a seeded node result (`Reuse`, P4) and a node
  restricted by admitted file (P3), or the owner drops those two gains.
- domain/plan or programs: the file-subject column of each cut input, at load (P3); both forms of a rule whose project
  relations may be read in the visit (the tip's `Admission { layout, cut }`), since the route is per request (V5).
- domain/table and outbound/store: `Send + Sync` carried tables or a frozen sendable form (V2, decision 2); a table made
  from pieces with lazy postings and whole form (P2, R3b); a constant column with no payload (P1).
- outbound/language: `FileProject: Sync` (V2).

## Applied
api.txt: `run` signature, `CrossFileRun`, new `CrossFileRequest`, `RequestNumber`, `ProjectPopulation::per_file`,
`receive` with `&mut S`, bounds, `observe + Sync`, `CrossFileAnswer.request`; lines marked "ADV 28 Nov". sheet.md:
STATUS, 5a-5c, 5f, 7, 9 (IMPORTS gains corpus), decisions 2 and 8, 11.
