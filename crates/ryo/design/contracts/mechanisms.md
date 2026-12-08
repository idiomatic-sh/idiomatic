# Mechanisms: Technical Requirements

## 0. Beads

<table>
<tr><th>Bead</th><th>What it tracks</th><th>State</th></tr>
<tr>
<td>ryo-fmx3.1.13.23.4.136</td>
<td>mechanism audit: every place the drafted contracts change how build 139 works</td>
<td>closed</td>
</tr>
<tr>
<td>ryo-fmx3.1.13.23.4.120</td>
<td>inventory of every unknown in the plan (found M46 and M47)</td>
<td>closed</td>
</tr>
<tr>
<td>ryo-fmx3.1.13.23.4.121</td>
<td>re-measure the table contract (variant C) with the repaired gate; prices M6's keyed read (K2 arm)</td>
<td>in progress</td>
</tr>
<tr><td>ryo-fmx3.1.13.19</td><td>one admission (M48), upgrades section 3</td><td>in this build</td></tr>
</table>

## 1. Purpose

Move the fastest measured mechanisms in upgrades.md §§1–7 from the start, including the per-file filter before pair
checks. Hold the comparable product check's 7.3% gain. Other mechanisms preserve build 139 unless a fate below
authorizes the change.

## 2. Scope

<table>
<tr><th>In</th><th>Out</th></tr>
<tr>
<td>51 mechanisms (M1 to M51): build 139's way, the draft's way, the fate, and what goes behind the contract</td>
<td>Additions with no build 139 mechanism behind them, and behaviour changes that are not mechanisms (section 10, not
counted)</td>
</tr>
<tr><td>Where each fate is applied</td><td>The later perf iterations themselves (section 11)</td></tr>
</table>

## 3. Definitions

<table>
<tr><th>Term</th><th>Meaning</th></tr>
<tr>
<td>Build 139</td>
<td>The frozen reference build, commit <code>2a207464c</code> (<code>/workspaces/idiomatic-public-benchmark</code>,
read-only).</td>
</tr>
<tr><td>Draft</td><td>The contract drafts in this folder (sheets, listings, summaries, work orders).</td></tr>
<tr>
<td>REVERT</td>
<td>The draft changed how build 139 works, and nothing measured the draft's way better with the owner asking for it.
Build 139's mechanism goes behind the contract, owned by the crate named.</td>
</tr>
<tr>
<td>RELOCATE</td>
<td>The same mechanism, only moved, renamed or re-typed (no Option, newtypes, enums for bools, DI).</td>
</tr>
<tr>
<td>REMOVED</td>
<td>Neither build 139's mechanism nor a new one: the contract's NOCOPY design, priced by a spike arm (owner:
&quot;unless we can capture this as a tm violation we need to stub it out right now&quot;).</td>
</tr>
<tr>
<td>SUPERSEDED</td>
<td>The mechanism is dropped as its own concept; another contract provides what it gave.</td>
</tr>
<tr>
<td>KEEP</td>
<td>Retain the specified measured upgrade or the owner's required preservation of existing behaviour.</td>
</tr>
<tr><td>MOVE</td><td>D2 moves language-owned catalog items to their owners through the existing named path.</td></tr>
<tr>
<td>NOCOPY</td>
<td>Hot data stays in the store (PATTERN.md §6.8; gate-nocopy.md). A packed-rows type owned by the store satisfies
it.</td>
</tr>
</table>

Path abbreviations (build 139 side):

| Prefix | Path |
|---|---|
| (none) | `crates/ryo/crates/executor/src/` |
| `X/` | the same prefix, written explicitly |
| `CS/` | `X/check_session/` |
| `F/` | `X/finish/` |
| `SDK/` | `crates/ryo/crates/sdk/src/resources/linter/lint/` |

Draft coordinates in the draft column identify the pre-correction contract, not current landing lines. Use the
current crate spec §10 decision number and active listing by symbol. checks/decisions.py reads entries from spec §10
and checks the numbers against sheet §10. CS/replay/ is executor replay; application/project's library is
ryo_cross_file.
L/ denotes crates/ryo/crates/language/src/.

## 4. Context

<table>
<tr><th>Imports (Ryo crates)</th><th>Outside crates</th><th>Called by</th><th>Crossed per</th></tr>
<tr>
<td>every crate's sheet section 10, listing, brief and moves.tsv</td>
<td>build 139 at 2a207464c (read-only)</td>
<td>contract reviewers, builders, <code>checks/decisions.py</code> (from spec §10, matched to the sheet numbers)</td>
<td>mechanism</td>
</tr>
</table>

## 5. Contract

### 5.1 Use cases (what the crate offers)

None.

### 5.2 Ports (what the crate needs or implements)

None.

### 5.3 Factories (how an edge builds it)

None.

### 5.4 Key types

The store calls that carry build 139's mechanisms (M1, M3, M4, M47):

```rust
/// Store one prepared block in its compact representation (M3).
pub fn ryo_table::PackTables::pack(&mut self, &Self::Table, ryo_table::CellWord,
        impl IntoIterator<Item = ryo_table::PackedColumn, IntoIter: ExactSizeIterator>) -> Result<Self::Packed, ryo_table::TableError>;
/// Re-numbers a packed block's files and words into the coordinator's numbering, once per block (M4: build 139's
/// `CarriedBlock::receive`).
pub fn ryo_table::table::interface::Tables::renumber(&mut self, Self::Packed, ryo_table::FileRenumbering<'_>,
        ryo_table::WordRenumbering<'_>) -> Self::Packed;
/// Opens a rule's packed answer rows, once per rule per file; execute writes each typed kept row once (M1: build 139's
/// packed answers, `typed` building `Row.words`).
pub fn ryo_table::table::interface::Tables::write_answers(&mut self, &Self::Prepared, ryo_table::RowCount) ->
        Self::AnswerWriter;
/// Opens the unpooled retained writer with the original caller's capacity, including zero before a selective reserve
/// or replacement with collected columns (M47).
pub fn ryo_store::Store::write_retained(&mut self, &ryo_store::PreparedShape, ryo_table::RowCount) ->
        ryo_store::WorkerWriter<P, I>;
```

## 6. Requirements

<table>
<tr><th>ID</th><th>Requirement</th><th>Verified by</th></tr>
<tr>
<td>REQ-MECH-01</td>
<td>Apply §§1–7 of upgrades.md first; otherwise preserve 139 except KEEP, MOVE, REMOVED or SUPERSEDED.</td>
<td>§8</td>
</tr>
<tr>
<td>REQ-MECH-02</td>
<td>Verify M9–11, M35 and M48 against D7 causes and pending upgrade targets, M25–27 against cited prices.</td>
<td>§8</td>
</tr>
<tr>
<td>REQ-MECH-03</td>
<td>Every REVERT MUST still satisfy the owner's other rules: no <code>Option</code>, no bare primitives, the USE CASES /
PORTS / FACTORIES surface, DI (PATTERN.md rule 3), and NOCOPY.</td>
<td>check-plain.py, check-types.py, check-di.py, dataflow.py</td>
</tr>
<tr>
<td>REQ-MECH-04</td>
<td>Implement D7 in the first move. Price other unapproved changes separately as later levers.</td>
<td>upgrades.md</td>
</tr>
</table>

M19 preserves D4 session reuse. D7 supersedes M8 for the shared subset.

## 7. Behaviour

```gherkin
Feature: Fate of a mechanism

  Scenario: The draft redesigns a mechanism without measurement and request
    Given build 139 does something one way and the draft another
    And no measurement shows the draft's way better with the owner asking for it
    And no accepted upgrade or owner decision covers the difference
    When the mechanism is assessed
    Then its fate is REVERT
    And build 139's mechanism goes behind the contract of the named crate

  Scenario: The draft only moves or re-types a mechanism
    When the mechanism keeps its behaviour and only its place, name or types change
    Then its fate is RELOCATE

  Scenario: The draft's mechanism was measured better and asked for
    Given a measurement and an owner request are both cited
    Then its fate is KEEP
```

## 8. Performance

Source citations establish what moves. Experiment arms measure particular alternatives. Acceptance remains pending
where a row names a landing check. C2 missed per-crate and peak bars, fastapi was invalid, and S1 remains open
(domain/table/spec.md §8).

| Fate | Rows |
|---|---|
| REVERT | 12 |
| RELOCATE | 24 |
| KEEP | 9 |
| REMOVED | 1 |
| SUPERSEDED | 4 |
| MOVE | 1 |
| **Total** | **51** |

<table>
<tr>
<th>#</th>
<th>crate</th>
<th>mechanism</th>
<th>build 139 (2a207464c)</th>
<th>draft</th>
<th>fate</th>
<th>what goes behind the contract</th>
</tr>
<tr>
<td>M1</td>
<td>execute, table, store, lint</td>
<td>a rule's answer in one file</td>
<td>packed answer rows: <code>Reported { rows: Box&lt;[Row]&gt;, issues }</code> per (request, file) slot
(<code>F/answer/report.rs:5-9</code>); <code>Row { layout: Arc&lt;Layout&gt;, words: Box&lt;[u64]&gt;, place: (u32, u32)
}</code>, the layout shared per emit (<code>F/answer.rs:24-30</code>, <code>:60-75</code>, <code>:100-105</code>); each
kept row typed once by <code>typed</code> (<code>F/answer.rs:293-340</code>) and placed by <code>Row::locate</code>
while the tree is lent (<code>:199-230</code>)</td>
<td>one store table per rule per file, <code>RuleAnswer::Rows { table: S::Table }</code> with two Number columns for
line and column (execute/api.txt:67; execute decision 5, execute/sheet.md:823); lint packs it with
<code>Tables::pack</code> (historical execute/api.txt:140)</td>
<td>REVERT</td>
<td>the store owns build 139's packed answer rows: <code>Tables::Answers</code> (the store's <code>AnswerRows</code>),
written once per kept row per rule per file through <code>Tables::write_answers</code>; execute types each kept row and
writes it there (<code>typed</code>, <code>Layout</code>, answer.rs:24-58, :293-340), as it reads the run's paths and
texts the store may not import (store decision 9); lint decodes the rows (answer.rs:107-198, :232-260); execute's
<code>RuleAnswer::Rows { rows, words, partial }</code>; perf row 18 (329 -&gt; 58 MB retained) is these rows. Measuring
answers-as-tables is a later perf iteration</td>
</tr>
<tr>
<td>M2</td>
<td>symbols, execute, lint</td>
<td>the words a kept answer names</td>
<td><code>answer::Words</code> (<code>F/answer.rs:16-22</code>), shared behind
<code>Arc&lt;RwLock&lt;Words&gt;&gt;</code> per worker run (<code>run.answer_words</code>,
<code>F/answer.rs:51-54</code>), filled by <code>typed</code> from <code>run.text</code> (<code>:268-277</code>,
<code>:326-329</code>) and read by <code>Row::decode</code> (<code>:142-164</code>)</td>
<td>a small frozen dictionary of only the texts kept findings name, no lock (symbols decision 5,
symbols/sheet.md:500)</td>
<td>REVERT</td>
<td>the answer words travel with M1's rows: <code>Words</code> behind its lock, filled by execute's <code>typed</code>
and handed beside each <code>S::Answers</code>, read by lint's decoding; the store's <code>AnswerRows</code> holds cells
only (it may not import the run's texts; store decision 9); symbols keeps no answer dictionary of its own</td>
</tr>
<tr>
<td>M3</td>
<td>execute, cross_file, table, store</td>
<td>how a file's carried table leaves the worker</td>
<td><code>World::carry</code> in the worker, per file per crossing (<code>CS/frontier.rs:304-405</code>): unobserved
columns <code>Words::Constant(NULL)</code>, an all-home File column constant, fixed columns <code>Words::pack</code> by
width, File/Node/Symbol cells re-numbered into the worker world's run; held as <code>Rc&lt;Block&gt;</code> in
<code>FileFrontier</code> (<code>:186-199</code>)</td>
<td>Prior proposal: <code>CrossFileSink::rows</code> keeps the file's table unpacked in the worker's store until <code>receive</code>
packs it using the former <code>Tables::pack</code> (historical project/api.txt:58-59, :52; table/api.txt:68)</td>
<td>REVERT</td>
<td>Pack once per file and distinct registered block; CrossFileSink::carry lends one stream per source. One WorkerTransfer binds its mapper and store and translates each yielded block. Publish before advancing; a refusal preserves earlier blocks and leaves the tail unpolled. After its blocks publish one frontier per enabled cut rule and request/binding. Share
only equivalent projections (application/execute/brief.md §5). Keep constant and unobserved column compression.</td>
</tr>
<tr>
<td>M4</td>
<td>cross_file, table, store</td>
<td>how a worker's hand-over reaches the coordinator</td>
<td><code>World::transfer</code> makes one <code>Transfer</code> per worker: blocks de-duplicated by pointer,
<code>Block::carry</code> into <code>CarriedBlock</code>, schemas interned, the worker's new words past
<code>prefix</code> (<code>CS/frontier.rs:437-493</code>); the coordinator re-numbers files and words in path order
(<code>World::receive</code>, <code>:498-529</code>) and renumbers each distinct block once: skip non-reference columns,
remap constants in place, repack nonconstant File/Node/Symbol columns and move remaining storage
(F/population.rs:629–668)</td>
<td><code>Tables::lend</code> makes the receiving worker's owned handle on a packed table (table/api.txt:69); project
decision 2: &quot;a finished table frozen read-only, read by any worker with no copy&quot; (project/sheet.md:730)</td>
<td>REVERT</td>
<td>no <code>lend</code>; the store has <code>Tables::renumber(Packed, files, words) -&gt; Packed</code>, build 139's
<code>CarriedBlock::receive</code>, called once per block by cross_file's join (the tip's <code>World::receive</code>,
private to cross_file). Packed pieces share carried schemas interned by content; receipt interns their worker-local
schemas.</td>
</tr>
<tr>
<td>M5</td>
<td>cross_file, store</td>
<td>how cross-file kernels read the joined hand-over</td>
<td><code>Population</code> over pieces in file order (<code>F/population.rs:341-560</code>):
<code>find</code>/<code>each_match</code> probe each piece, <code>full()</code> made whole only when an operator needs
it (<code>:415-428</code>); closed workers read <code>SharedBlock</code>/<code>WorkerBlock</code>
(<code>Arc&lt;[Words]&gt;</code>) with no copy (<code>:169-196</code>; <code>CS/frontier.rs:214-264</code>)</td>
<td>&quot;a store table over the pieces, its postings and whole form lazy inside the store and kept across kernels and
requests&quot; (project/api.txt:105-109)</td>
<td>RELOCATE</td>
<td>frontier/hosted/supplied/observation return HeldRows&lt;S::Table&gt;; facts returns FactRows&lt;S::Table&gt;. The
buffers' store reads the handle through pieces/reach and materializes full only when required (domain/operators/api.txt,
PlanInputs).</td>
</tr>
<tr>
<td>M6</td>
<td>table, store, operators</td>
<td>the keyed antijoin's probe keys</td>
<td>Build 139 clones the left probe column, sorts and deduplicates it, then makes one batched Exec::probe
(F/antijoin_kernel.rs:130–133). Table spike C measured 119,471 calls and 2,007,200 copied cells on dagster.</td>
<td>Tables::each_key returns an owned sorted-distinct iterator. Operators passes it to the recursive probe.</td>
<td>REMOVED</td>
<td>The store lends one owned traversal of sorted distinct keys to one batched probe; operator scratch retains no key
list.
Require repeated-key coverage and the paired S1 bars; cost remains pending.
No key-copy exception.</td>
</tr>
<tr>
<td>M7</td>
<td>operators</td>
<td>where a kernel's producers are made</td>
<td>inside the kernel, on demand: <code>self.eval</code>, the keyed pull <code>Exec::probe</code>
(<code>X/finish.rs:1785-1796</code>), <code>Exec::lazy</code> (operators/sheet.md:367 cites <code>:1957</code>): a keyed
read pulls only the right side's rows holding the left's keys</td>
<td>&quot;inputs are made before the kernel&quot;; &quot;a keyed read is an index over a made input&quot;
(operators/sheet.md:364-376)</td>
<td>REVERT</td>
<td><code>Run::run</code> evaluates as <code>Exec::eval</code> does: a kernel may pull a producer, and the keyed
antijoin probes the right side by M6's keys. A reader borrows the table and a table is a shared handle, so node pulls
inside a kernel are allowed; a relation fill inside a kernel goes through <code>PlanInputs::fill</code> with the
per-file cache's interior mutability (the tip's <code>Lazy</code> in a <code>RefCell</code>,
<code>X/reader_run/packet.rs:35-46</code>)</td>
</tr>
<tr>
<td>M8</td>
<td>programs, execute, operators, relations</td>
<td>when rules are bound and the reader plan merged</td>
<td>per worker, per visit: <code>visit</code> binds every needed program (<code>bind</code>, <code>registry</code>,
<code>run.sym</code> for clause words, <code>layout.declare</code>) and merges a <code>ReaderPlan</code>
(<code>X/check_session.rs:951-991</code>, <code>CS/shared.rs</code>), each shard again
(<code>CS/worker.rs:137-167</code>); a prepared program's caches are <code>Rc</code> and lazy (<code>ksel_prep</code>,
<code>union_preps</code>, <code>antijoin_preps</code>, operators/sheet.md:357-362); a relation resolved by name and
cached per run (<code>X/finish.rs</code> <code>Run::catalog</code>)</td>
<td>bound once at load, frozen, read by every worker; <code>open</code> binds nothing (programs decision 2,
programs/sheet.md:560; execute decision 2, execute/sheet.md:791; operators/sheet.md:357-362; relations decision 3)</td>
<td>SUPERSEDED</td>
<td>D7 supersedes worker binding for the named shared subset. Owner binds per target and compatible load before spread,
prepares screens then freezes. Workers seed private dictionaries. D1 keeps regex-select binding, constants and remaining
first-ask records worker-local across files.</td>
</tr>
<tr>
<td>M9</td>
<td>programs, plan</td>
<td>how many plans, and when they are merged</td>
<td>lowered per module catalog (<code>Schedule::prepare_many</code>), split into renumbered per-query plans
(<code>X/lower.rs:194-203</code>), merged back per visit (<code>CS/shared.rs:42-54</code>)</td>
<td>one lowering per compatible load with split rule graphs</td>
<td>KEEP</td>
<td>Keep the split graphs for individual rules. On the owner, merge and prepare once per compatible load and selected
language for the call; workers share the merged plan (upgrades.md §§2, 4).</td>
</tr>
<tr>
<td>M10</td>
<td>programs, language</td>
<td>the language facts a load needs</td>
<td>asked of the reader per visit (<code>declarations</code>, <code>expands</code>, <code>available</code>;
programs/sheet.md:578)</td>
<td>linked language declarations, supplies and kind vocabulary</td>
<td>KEEP</td>
<td>Apply the selected language at that owner bind, once per compatible load and language before workers start
(upgrades.md §§2, 4).</td>
</tr>
<tr>
<td>M11</td>
<td>programs, ryoql, plan</td>
<td>an observing rule's producers</td>
<td>each producer's text pushed and parsed again (<code>X/lower.rs:101</code>; 64 ms of Python start-up)</td>
<td>producer ordinals and outputs from the same lowering</td>
<td>KEEP</td>
<td>Lower the observing rule with its batch. Read each producer output by ordinal from that lowering (upgrades.md
§2).</td>
</tr>
<tr>
<td>M12</td>
<td>symbols, execute, cross_file</td>
<td>the worker's dictionary</td>
<td>each worker's run is its own, seeded with the empty word, the links and the public words
(<code>reader::public_words</code>) at the visit (<code>X/check_session.rs:883-893</code>) and for its world
(<code>World::declare_words</code>, <code>CS/project.rs:291-298</code>; <code>CS/worker.rs:139-142</code>); the
coordinator re-interns each worker's words past <code>prefix</code> in path order
(<code>CS/frontier.rs:498-529</code>)</td>
<td>one frozen dictionary read by every worker plus a layer per worker (symbols decision 2, symbols/sheet.md:474;
<code>ScanScratch::symbols</code>, execute/api.txt:61; <code>Handover::new</code>, project/api.txt:56)</td>
<td>REVERT</td>
<td>Each worker copies the call dictionary frozen after binding and screen preparation with Dictionary::seeded. Preserve
ordinary membership, reserved ids and the independent transfer world. The layered dictionary remains unmeasured
(upgrades.md §4).</td>
</tr>
<tr>
<td>M13</td>
<td>symbols, language, languages, store</td>
<td>a language's words and the run's</td>
<td>each file's words in the language's <code>FileWords</code> (<code>X/reader_run/packet.rs:28-30</code>); a lent
Symbol column passes when inside the file's dictionary and interns closed terms otherwise (<code>:376-392</code>); cold
symbol reads translate on demand using a shared saturating access count (perf row 39; <code>F/fact_view.rs</code>)</td>
<td>one dictionary: the language interns straight into the worker's layer; the store drops the translation (symbols
decision 3, symbols/sheet.md:481; store decision 5, store/sheet.md:563)</td>
<td>REVERT</td>
<td>NumberedFile.fact_words lends the file-local words. The store's lent-column read translates through the word
cache as <code>fact_view</code> does. Increment one shared saturating counter per lent Node or Symbol column on each
cell or column ask. Translate only the cells requested until asked.saturating_mul(8) &gt;= rows for a cell ask or
asked.saturating_mul(4) &gt;= rows for a column ask. Install once and reuse across views. Numeric columns stay lent.
R4 and U2 select static relation columns in declaration order. Catalog::columns and RelationsItem::columns remove
the erased catalog vector and the item vector per lookup (domain/relations/api.txt).
Perf row 39 (django 16.29 -&gt; 13.93 CPU-s) is this cache</td>
</tr>
<tr>
<td>M14</td>
<td>screen</td>
<td>when the screen is prepared</td>
<td>per worker: <code>Retained</code> in each shard's <code>ReaderState</code>
(<code>X/check_session.rs:843-847</code>), <code>state.screens.merged(..)</code> per visit (<code>:904</code>;
<code>CS/pairs.rs:427-436</code>), clause words bound by <code>run.sym</code> per worker</td>
<td>prepared once per language and shared by every worker, words in a frozen layer (screen decision 3,
screen/sheet.md:631)</td>
<td>SUPERSEDED</td>
<td>The shared screens are prepared on the owner; requirement synchronization is per program, and workers retain a
bounded tagged text memo. Prepare once per compatible load and language before dictionary freeze (upgrades §4); count
only first insertions. Compile grouped patterns outside the memo map lock.</td>
</tr>
<tr>
<td>M15</td>
<td>screen, execute</td>
<td>the screen's two passes and the fill between</td>
<td>two screens with the fill between: <code>FileSummary::excludes</code> (<code>X/check_session.rs:1175</code>),
<code>packet.fill_numbered</code> (<code>:1223</code>), <code>Checks::exclude</code> (<code>:1286</code>)</td>
<td>one <code>screen</code> call per file, fills on demand (screen decision 4, screen/sheet.md:639)</td>
<td>REVERT</td>
<td>Call contents, fill every demand for incomplete source, otherwise fill asked-first, absent coverage and node tables,
then checks. Keep remaining fills lazy (checks/dataflow_paths.py:1108,1117).</td>
</tr>
<tr>
<td>M16</td>
<td>screen, execute</td>
<td>how the screen reads a filled relation</td>
<td>copied into the screen's own buffer: <code>packet.columns(.., out)</code> into <code>WitnessTables</code>, node
cells stripped of the file number, closed terms interned (<code>CS/pairs.rs:281-297</code>;
<code>X/reader_run/packet.rs:355-392</code>)</td>
<td><code>ScreenFile::facts</code> lends a <code>Copy</code> reader; &quot;no column is copied out of the store&quot;
(screen/sheet.md:497-511; screen/api.txt:77)</td>
<td>REVERT</td>
<td>the screen's columns are copied, written by execute's per-file view into a store table with
<code>TableWrite::column</code> (the cells end in the store, so NOCOPY holds) and lent to the screen as
<code>Facts&lt;Reader&gt;</code></td>
</tr>
<tr>
<td>M17</td>
<td>cross_file, operators</td>
<td>a node result seeded across requests</td>
<td><code>exec.run_memo[i] = Some(table)</code> from the reuse memo (<code>F/session.rs:205-221</code>,
<code>F/session/reuse.rs</code>)</td>
<td>not carried (project decision 9, project/sheet.md:784)</td>
<td>REVERT</td>
<td>carried: operators' <code>FileBuffers::seed(PlanNodeId, S::Table)</code> beside <code>rows</code>; cross_file's
private memo calls it as <code>session.rs</code> does</td>
</tr>
<tr>
<td>M18</td>
<td>execute</td>
<td>the per-file phase clocks</td>
<td>always taken: <code>thread_cpu()</code> around prepare, read and parse, screen and evaluate
(<code>X/check_session.rs:897</code>, <code>:911</code>, <code>:1001-1007</code>)</td>
<td>&quot;filled only under the <code>bench-hooks</code> feature, zero otherwise&quot; (execute/api.txt:80)</td>
<td>SUPERSEDED</td>
<td>The private scan fields include read_parse, screen, evaluate and bound_proofs. Preserve counts in lint's live
report. Publish prep, read_parse, first, second, project, assembly, admission, bound_proofs and additional worker_cpu in
separate CHECK_SESSION clocks through the injected adapter. Product and gate use Off.</td>
</tr>
<tr>
<td>M19</td>
<td>lint, scheduler, cache</td>
<td>what one call keeps for the next, and where</td>
<td>a <code>Live</code> session per linter in a thread-local map (<code>SDK/session/entry.rs:3-5</code>), keyed by
<code>NEXT_SESSION</code> (<code>SDK/executor.rs:19-20</code>) and released when the linter drops
(<code>SDK/entry.rs:82-88</code>), the call run on the pool's owner thread to reach it (<code>on_owner</code>); between
calls it reuses answered (file version, binding) pairs (<code>X/check_session.rs:265-275</code>, <code>:518</code>;
<code>CS/replay/batch.rs:486</code>), built project populations (<code>CS/replay/batch.rs:494-498</code>,
<code>:700-707</code>), admissions per program and host schema (<code>:266-273</code>), interned host tables
(<code>SDK/session/call_cache.rs:116-131</code>), the selection memo with the glob filters
(<code>call_cache.rs:168</code>; <code>SDK/session/entry.rs:302-311</code>) and each program's screen requirements
(<code>X/check_session.rs:63-65</code>, <code>:134-142</code>)</td>
<td>Lint skips cache access when no request can run. After linking a runnable subset, open the snapshot and use
KeptRunPort::lookup and keep on the single injected path. An open refusal returns before keep. Use the supplied adapter
(<code>off()</code>, <code>cached(memory)</code>, <code>cached(file)</code>; inbound/lint spec.md decision 4); each of
the six kept things
moves as it is: (1) completed open (source version, binding) answers live in the session across requests; findings-only
request snapshots live behind the injected cache; (2) live closed populations with authority, inventory, selected
relations and dependency evidence, (3) the <code>LoadedRules</code> of each host-declaration set, (4) interned host
tables, (5) the selection memo and glob filters, (6) one <code>ScreenRequirements</code> beside each loaded
<code>Programs</code> (ledger L85) in the lint session on the owner thread, keyed by the <code>LintUseCaseImpl</code>'s
session number and released by its <code>Drop</code> through <code>on_owner</code>; no <code>Screens</code></td>
<td>KEEP</td>
<td>the code's way, one path and no branch on the adapter; owner decision D4: &quot;4. you should do what is best for
ryo's perf profile and tm will figure it out after&quot; / &quot;why no cache&quot; / &quot;cache was one of our crates
and concepts&quot; / &quot;wgy wouldw e have a switch&quot; / &quot;we've worked hard to avoid ... many paths and just
hve a single one&quot;; whether releasing any of the six between calls is better for Ryo's cells is a lever measured
after the move (levers.md); the scheduler keeps <code>on_owner</code></td>
</tr>
<tr>
<td>M20</td>
<td>execute, store</td>
<td>answers that answer nothing</td>
<td><code>Ok(Reported::default())</code> and the <code>EMPTY</code> slot marker (<code>CS/report_slots.rs:7</code>)</td>
<td><code>RuleAnswer::Empty</code>, no table made (execute/api.txt:65)</td>
<td>RELOCATE</td>
<td>Preserve partial evidence even on RuleAnswer::Empty { partial }. No answer table is allocated.</td>
</tr>
<tr>
<td>M21</td>
<td>execute</td>
<td>the per-file fill, shared by the screen and the steps</td>
<td>one <code>Packet</code> per file, filled on first use through <code>Lazy</code>
(<code>X/reader_run/packet.rs:31-46</code>; perf row 12)</td>
<td>&quot;two ports, one cache behind them&quot; (execute decision 4, execute/sheet.md:813)</td>
<td>RELOCATE</td>
<td>Share one packet across screen and evaluation. M15 owns the up-front fills; remaining demanded fills are lazy.</td>
</tr>
<tr>
<td>M22</td>
<td>execute, store</td>
<td>the worker's memory</td>
<td>thread-local pools per worker (<code>F/recycle.rs</code>), sized by
<code>PoolBudget::for_workers(shards.len())</code> per shard (<code>CS/worker.rs:194</code>)</td>
<td>one pool per worker, thread-local inside the store, opened from the injected
<code>StoreFactory::worker(WorkerShare)</code> (execute decision 8; store decisions 3 and 4, store/sheet.md:515, :531;
table/api.txt:90-93)</td>
<td>RELOCATE</td>
<td>the same pools and the same budget; the factory only decides who opens them (DI)</td>
</tr>
<tr>
<td>M23</td>
<td>execute, cross_file</td>
<td>a file's share of the project relations</td>
<td><code>Layout::read_file</code> then <code>Layout::slice</code>, called from <code>visit</code>
(<code>X/check_session.rs:1392-1428</code>)</td>
<td><code>ProjectTables::file_tables</code>, once per file (execute decision 3)</td>
<td>RELOCATE</td>
<td>the same reads behind the port</td>
</tr>
<tr>
<td>M24</td>
<td>execute</td>
<td>the file's tree across files</td>
<td>one <code>HeldFile</code> scratch per visit, its <code>NodeTable</code> reused for every file
(<code>X/check_session.rs:850-855</code>, <code>:925</code>)</td>
<td>one <code>FileTree</code> in the worker's scratch, reused for every file (execute/api.txt:63)</td>
<td>RELOCATE</td>
<td>the same reuse</td>
</tr>
<tr>
<td>M25</td>
<td>execute, operators, table</td>
<td>readers, cursors, shapes and set calls on the hot path</td>
<td><code>Rc&lt;Table&gt;</code> with public <code>cols</code>, <code>fact_view::Fact</code>/<code>Column</code> read in
place, <code>ksel_one</code>'s inline sort</td>
<td>variant C: <code>Reader&lt;'t&gt;: TableRead + Copy</code> over the table, <code>ColumnRead: Copy</code>,
<code>prepare</code> once per step, <code>write(&amp;Prepared, RowCount)</code>, <code>distinct</code> in the store,
<code>Run&lt;S&gt;</code> generic (table/api.txt:58-66; operators decision 1)</td>
<td>KEEP</td>
<td>measured: variant C −0.294% Ir on dagster against build 139, findings equal; fastapi's -0.068% is INVALID by its own
noise rule until S1 re-measures (domain/table/spec.md section 8); asked: the table contract (table decision 1,
&quot;logical words only&quot;)</td>
</tr>
<tr>
<td>M26</td>
<td>cache, lint</td>
<td>what the kept cache holds</td>
<td>the whole session (<code>CS/replay/stored.rs</code>, 1,665 lines; perf row 2, live: Django 290 MB, fastapi 53 MB of
which 48.9 MB frontier blocks)</td>
<td>findings only, no carried row kept (cache decisions 1 and 5, cache/sheet.md:519, :551; project decision 3)</td>
<td>KEEP</td>
<td>measured: the findings-only store is 261 KB against 53 MB on fastapi; cold with the cache 1.39 s / 177 MiB against
4.26 s / 499 MiB (bead ryo-fmx3.1.11.14); D4 keeps findings-only durable records. One-call edges pass off(), reusable
nondurable callers cached(memory), durable callers cached(file); discard is the test null store. Same lookup/keep path
for runnable batches
(inbound/lint/spec.md decision 4).</td>
</tr>
<tr>
<td>M27</td>
<td>lint</td>
<td>the whole-call memo</td>
<td><code>completed_calls</code>, up to 128 reports per pool, keyed by a blake3 <code>CallKey</code>
(<code>SDK/session/entry.rs:66-74</code>, <code>:103</code>, <code>:529-556</code>;
<code>X/check_session/query.rs:24-54</code>)</td>
<td>dropped (lint decision 3, lint/sheet.md:617)</td>
<td>KEEP</td>
<td>measured: perf row 10, +600 M instructions of hashing for 205 reused calls of 46,831 (&quot;unjustified&quot;);
asked: the owner's &quot;make it now&quot;: dropped</td>
</tr>
<tr>
<td>M28</td>
<td>cache</td>
<td>an unchanged rerun</td>
<td>the whole-session store answers a full hit before preparation (perf row 14, live: Django 62.0 -&gt; 32.1 ms;
<code>CS/replay/stored/request_answers.rs</code>)</td>
<td>an unchanged rerun replays every rule's last answers, the cross-file ones too (cache decision 3,
cache/sheet.md:537)</td>
<td>RELOCATE</td>
<td>the same full-hit replay, on M26's findings-only store</td>
</tr>
<tr>
<td>M29</td>
<td>cache</td>
<td>the build identity</td>
<td><code>blake3::hash(id)</code>, else of the executable's bytes (<code>CS/replay/stored.rs:452-454</code>)</td>
<td>Hash the build ID when present, otherwise hash executable bytes (outbound/cache/spec.md).</td>
<td>RELOCATE</td>
<td>The edge computes binary identity once. Include provider identities separately in the compatibility key
(inbound/lint/spec.md).</td>
</tr>
<tr>
<td>M30</td>
<td>corpus</td>
<td>content hashing</td>
<td>only the kept store hashes what it keeps (<code>CS/replay/stored.rs:1321-1335</code>)</td>
<td>a read computes no content hash (corpus decision 3, corpus/sheet.md:554)</td>
<td>RELOCATE</td>
<td>the same: no hash per read</td>
</tr>
<tr>
<td>M31</td>
<td>corpus</td>
<td>stat calls per read</td>
<td><code>std::fs::read</code> (one <code>fstat</code> on the open file, <code>X/check_session.rs:744</code>); a listed
file's absence known from that read (perf row 51)</td>
<td>one <code>fstat</code> per read (corpus decision 5, corpus/sheet.md:567)</td>
<td>RELOCATE</td>
<td>the same one stat; main's before-and-after pair is not carried</td>
</tr>
<tr>
<td>M32</td>
<td>inbound/lint</td>
<td>path selection</td>
<td>the SDK's <code>PathFilter</code> (literal lists probed, prefix ranges, then globset;
<code>SDK/session/call_cache.rs:12-40</code>)</td>
<td>Lint owns path selection over the inventory supplied by corpus (outbound/corpus/spec.md, decision 2).</td>
<td>RELOCATE</td>
<td>Move the SDK matcher behind lint’s selector. Corpus owns inventory and physical reads.</td>
</tr>
<tr>
<td>M33</td>
<td>scheduler</td>
<td>running jobs</td>
<td>Generic ordered Rayon jobs::run&lt;F&gt; with off-owner CPU accounting (CS/jobs.rs:5–10).</td>
<td><code>spread</code>, <code>workers_to_start</code>, boxed closures (scheduler decisions 2-4,
scheduler/sheet.md:369-389)</td>
<td>RELOCATE</td>
<td>SchedulerPort::run takes boxed worker slots at the destination. Lint uses its injected spread.</td>
</tr>
<tr>
<td>M34</td>
<td>cross_file</td>
<td>where a cross-file finding is located</td>
<td><code>locate_closed</code> after the run, from the bytes each visit verified (<code>X/check_session.rs:284</code>;
<code>CS/replay/batch.rs:849</code>)</td>
<td><code>cross_file</code> locates from <code>RequestFile::Read</code>'s bytes (project decision 8)</td>
<td>RELOCATE</td>
<td>the same locate, one place: execute keeps one <code>Locate</code> per worker, <code>next_file</code> per file;
project keeps one clone of its injected <code>Locate</code> per file id across a batch (<code>HashMap&lt;usize,
FindingCoordinates&gt;</code>, <code>CS/replay/batch.rs:849</code>)</td>
</tr>
<tr>
<td>M35</td>
<td>corpus, lint</td>
<td>the project's disk memo</td>
<td><code>Environment</code> built by the SDK (<code>SDK/session/entry.rs:432</code>), <code>Authority::observe</code>
(<code>CS/project.rs:327</code>)</td>
<td>the memo kept in corpus (corpus sheet 5b, decision 1); the <code>impl FileProject</code> bridge over it is
inbound/lint's, privately (lint holds the corpus value and builds every <code>observe</code>), since language may not
import corpus</td>
<td>KEEP</td>
<td>D7 and corpus decision 13 require the native-path hash map from the first implementation. Sort borrowed paths
only for receipt enumeration. Lint's walk checks the overlay first. Collection reads the physical corpus directly.</td>
</tr>
<tr>
<td>M36</td>
<td>cross_file</td>
<td>release and repeat answers</td>
<td>last-reader release (<code>CS/replay/readers.rs</code> <code>Closed::release</code>) and whole answers reused across
requests (<code>readers::Evaluated</code>)</td>
<td>the same, private (project/api.txt:112-117)</td>
<td>RELOCATE</td>
<td>the same</td>
</tr>
<tr>
<td>M37</td>
<td>cross_file, scheduler</td>
<td>when cross-file work is spread</td>
<td>on workers only for a large cohort: no kept store, more than one worker, at least 128 works, more than one rule
group (<code>CS/replay/batch.rs:766</code>)</td>
<td>durable capacity one, memory/off configured capacity; spread with capacity &gt; 1, work &gt;= 128 and multiple
nonempty groups; serial uses accepted_files, shards use job.files</td>
<td>RELOCATE</td>
<td>the same</td>
</tr>
<tr>
<td>M38</td>
<td>plan</td>
<td>where the file/cross-file cut is decided</td>
<td><code>cut_of</code> partitions computed per program before dispatch (<code>F/partition.rs</code>;
<code>CS/frontier.rs:22-60</code>)</td>
<td>the plan decides at load which steps run per file and what crosses (plan decision 1, plan/sheet.md:623)</td>
<td>RELOCATE</td>
<td>the same cut, owned by plan; perf row 7's memory gain rests on it</td>
</tr>
<tr>
<td>M39</td>
<td>screen, operators</td>
<td>each operator's screening meaning</td>
<td><code>Builder::step</code> switches over every step (<code>X/pair_summary.rs:1335-1622</code>)</td>
<td>operators' <code>Gate</code> and <code>StepSummary</code> carry the operator's part; the screen keeps its witness
algebra (screen decision 1, screen/sheet.md:607)</td>
<td>RELOCATE</td>
<td>Union combines branch variables, common origins and parent edges. Antijoin uses rejected_filter; Axis checks the
native child base. Translate slots with bound.node(binding,step), apply the projection Needed test. Cross-check
remaining 139 arms before settling the move.</td>
</tr>
<tr>
<td>M40</td>
<td>screen, execute</td>
<td>the screen answering a rule itself</td>
<td><code>exact_locations</code> feeds <code>publish_locations</code> (<code>CS/pairs.rs:371</code>;
<code>X/check_session.rs:1305</code>)</td>
<td>kept (screen decision 2, screen/sheet.md:623)</td>
<td>RELOCATE</td>
<td>the same</td>
</tr>
<tr>
<td>M41</td>
<td>execute, screen</td>
<td>rule applicability on a rejected file</td>
<td>skipped in the driver (<code>X/check_session.rs:1161-1171</code>)</td>
<td>stays in execute (screen decision 5)</td>
<td>RELOCATE</td>
<td>the same</td>
</tr>
<tr>
<td>M42</td>
<td>language, languages</td>
<td>the per-file walk</td>
<td><code>NumberedReader</code> opened lazily once per worker/reader, visited once per file through one <code>dyn</code>
(<code>X/check_session.rs:944,1618–1621</code>); go builds its walk in <code>ParseContract</code> and again for
<code>link!</code> (languages/sheet.md:465)</td>
<td>one contract, <code>open</code> then <code>visit</code>, one <code>dyn</code> per file and per relation fill
(language decisions 5, 6, 9; languages decision 1, languages/sheet.md:464)</td>
<td>RELOCATE</td>
<td>the numbered visit every language runs on the hot path, moved; go's second copy belongs to the contract that goes
(owner: one language contract, never two)</td>
</tr>
<tr>
<td>M43</td>
<td>tree, language</td>
<td>the tree's home</td>
<td><code>l::NodeTable</code> in the language crate, reused per worker (<code>X/check_session.rs:850-851</code>)</td>
<td><code>ryo_tree::FileTree</code> in domain/tree, one layout, no pool (tree decision 2; language decision 2)</td>
<td>RELOCATE</td>
<td>the same layout, moved</td>
</tr>
<tr>
<td>M44</td>
<td>lint, sdk</td>
<td>report types across the edge</td>
<td>the SDK maps the executor's report into its own copies (about 700 lines; sdk/sheet.md:440)</td>
<td>the SDK re-exports lint's types (sdk decision 1)</td>
<td>RELOCATE</td>
<td>one mapping, lint's decode of M1's rows, as the SDK's today</td>
</tr>
<tr>
<td>M45</td>
<td>benchmarks</td>
<td>the Tastemaker image's replay</td>
<td>through the executor's own driver (<code>crates/tastemaker/benchmarks/project/live/capture.rs:3-4, 23</code>;
benchmarks/sheet.md:478)</td>
<td>One SDK batch per manifest over distinct successfully registered inputs; registration refusals and SDK answers
occupy their original slots; compute the canonical digest before receipt fan-out, byte-equal receipts on build 139 first
(benchmarks decision 1)</td>
<td>RELOCATE</td>
<td>Pending before executor deletion: implement replay_probe and SDK replay in a 139-based checkout. Run
benchmarks/brief.md:766's replay_probe, retain both canonical receipts, unknowns and refusals, require equality before
timing.</td>
</tr>
<tr>
<td>M46</td>
<td>operators, execute, cross_file</td>
<td>the per-step CPU ledger (STEP-COSTS)</td>
<td><code>ryo_values::profile</code>: <code>configure</code> opens the ledger file;
<code>enter</code>/<code>leave</code> take a <code>ThreadTime</code> per step only once it is open
(<code>crates/ryo/crates/values/src/profile.rs:83-135</code>), keyed per program and phase and by the operator's or
stage's text name, with self CPU (profile.rs:56, :120-125); execute and cross_file time their stages through it too
(<code>check_session/hosted.rs:163-166</code>, <code>check_session/project.rs:423-497</code>,
<code>CS/replay/batch.rs</code>). Dormant at build 139: <code>configure</code> is called nowhere since d93a15aab4, so
every <code>enter</code> returns at profile.rs:84</td>
<td>main's <code>NodeCounters</code> keyed by <code>OperatorName</code>, switched on by a listening subscriber
(<code>count_nodes</code>, execution_runtime/.../file_pass/service.rs:234-236) and read through
<code>FileBuffers::take_counters</code></td>
<td>SUPERSEDED</td>
<td>Use injected points for runs, CPU, self CPU, input and output rows. Drop per-program splitting, cached-read
exclusion and same-node nesting. METER producers are metered images, the dedicated profiler and the instrumented SDK
with its report. The 46 sites comprise 23 enters and 23 leaves. With Off require each step within +0.2% Ir on fastapi
and dagster and the release symbol gate.</td>
</tr>
<tr>
<td>M47</td>
<td>table, store</td>
<td>the columns of a table kept past its step</td>
<td><code>Table::retained(names, tys, rows)</code>: columns of exactly <code>rows</code> room, not from the worker's
pool (<code>finish.rs:218-221</code>), at seven sites: the frontier carry (<code>check_session/frontier.rs:129</code>),
<code>Population::full</code> and <code>probe</code> (<code>finish/population.rs:418</code>, <code>:561</code>),
contribution's gather (<code>finish/session/contribution.rs:368</code>), demand's edges
(<code>finish/session/demand.rs:527</code>), subject scope (<code>finish/subject_scope.rs:170</code>) and the packet's
transposed fill (<code>reader_run/packet.rs:572</code>)</td>
<td>one <code>write(&amp;PreparedShape, RowCount)</code> taking pooled columns for every table, the five sites outside
the store pooled (store/sheet.md:258, :594, &quot;not measured&quot;)</td>
<td>REVERT</td>
<td>Use write_retained outside the pool at all seven sites with each caller's capacity. Contribution requests zero then
reserves gathered columns; packet requests zero then replaces columns with translations.</td>
</tr>
<tr>
<td>M48</td>
<td>lint, programs</td>
<td>how a lint call's requests are admitted</td>
<td>twice: the SDK session's <code>admit</code> re-shapes each request into the executor's <code>RoundRequest</code>
(<code>SDK/session/entry.rs:477-520</code>), per round in <code>epoch</code> (<code>:374-394</code>, the observation
epoch counted even when the round is empty), and the executor's <code>Batch</code> admits it again
(<code>Admission</code>, <code>CS/replay/batch.rs:88</code>; <code>prepare_rules</code>/<code>prepared_rule</code>,
<code>:205-238</code>); bead ryo-fmx3.1.13.19: 16.6% of the check's call wall, the empty epoch 19 ms of Python start-up
(perf row 6; trial-1/summary.txt:3)</td>
<td>Admit once per call. Reuse before load (inbound/lint/moves.tsv:12).</td>
<td>KEEP</td>
<td>On full replay or all-resident hits skip load. Otherwise submit one ordered envelope of missing groups and call
domain Load once per group. Count nonempty epochs only (D7, upgrades §3).</td>
</tr>
<tr>
<td>M49</td>
<td>language, languages, execute, benchmarks</td>
<td>what one fill writes</td>
<td>every column of every row: the engine asks <code>Wanted::Whole</code> (<code>X/reader_run/packet.rs:210</code>,
<code>:251</code>), refuses unequal column lengths (<code>:237-239</code>), and the columns writer pushes every column
of each row (<code>L/domain/fillers/types.rs:283-288</code>); a key body (<code>fill_key</code>) runs only when the
conformance kit's growth harness asks a declared key</td>
<td>the plan's <code>Demand</code> reached every fill body and the writer handed an undemanded column empty and stopped
after one row under <code>Exists</code> (language REQ-LANGUAGE-4 as first drafted)</td>
<td>REVERT</td>
<td>Keep whole fills and Demand at Fillers and filled. Narrowing is a future lever. Rewrite the benchmark query now over
general relations: 587 byte-equal findings, 413 M Ir and 0.22 s targets (upgrades §7).</td>
</tr>
<tr>
<td>M50</td>
<td>tree, execute, operators, store</td>
<td>the start and end probes and the embedded children and self-parented roots of a file</td>
<td>the executor's <code>FileVersion</code> lazies, built on the first ask per file: <code>by_start</code>/<code>by_end:
RefCell&lt;Option&lt;Index&gt;&gt;</code> (<code>F/file_version.rs:20-21</code>, built at
<code>X/finish.rs:1059-1068</code> by <code>Index::build</code>, its buffers in the thread-locals
<code>IX_SCRATCH</code>/<code>IX_KEPT</code>, <code>X/finish.rs:3794-3797</code>), <code>roots</code>/<code>attached:
OnceCell</code> read by <code>extra_roots</code> and <code>child_rows</code> (<code>F/file_version.rs:71-93</code>)</td>
<td><code>ryo_tree::FileTree</code> holds them: <code>TreeRead::starting_at</code>/<code>ending_at</code> over
<code>OnceLock&lt;ryo_table::ColumnIndex&gt;</code>, <code>child_rows</code>/<code>attached_roots</code> over
<code>OnceLock&lt;Vec&lt;..&gt;&gt;</code>, the index buffers in the tree's <code>Mutex&lt;IndexSpare&gt;</code>, taken
back by <code>writer</code> (tree decisions 11, 12)</td>
<td>RELOCATE</td>
<td>indexes of the completed file built once per requested index; provisional reads expire on callback exit and writer
mutation, moved from executor FileVersion into ryo_tree FileTree; check G3 (allocator calls)</td>
</tr>
<tr>
<td>M51</td>
<td>relations, language, languages, execute</td>
<td>indent-region, mention: catalog fill -&gt; named relation of the owning language</td>
<td>both are catalog items (<code>crates/ryo/crates/relations/src/domain/catalog/service.rs:27</code>, <code>:69</code>,
<code>baseline</code>), filled through the typed per-file fill; python alone fills <code>indent_region</code> and rust
alone <code>mention</code>, every other language answers a <code>Not*</code> absence</td>
<td>python and rust each declare its relation as a named relation (<code>WalkUseCase::named_declarations()</code>,
<code>Fillers::named</code>); the engine reads it on build 139's named path (<code>supplier.named(schemas, ..)</code>,
read for the surviving programs only, partials kept apart, <code>X/check_session.rs:1320-1350</code>), no new mechanism
(relations decision 8, outbound/language decision 1)</td>
<td>MOVE</td>
<td>owner (D2): '2. no fix it right now'. The catalog keeps 78 relations; the cells that measure the move are
gate-outcome.md section 8.4's Ruff suppression on dagster (<code>noqa-ranges</code>, perf row 56) and the Tastemaker
rules that read <code>mention</code>, idiomatic-arch-digest-not-stamp-alone and idiomatic-arch-no-env-reads.
Match each rule’s receipt to its input and 139 oracle. Price each rule separately against matched 139 (§8.4).</td>
</tr>
</table>

### 8.1 Where the fates are applied

Each REVERT is stated in every place that carries the mechanism:

1. Match spec and sheet decision numbers. Regenerate DECISIONS.md from the spec entries.
2. The listing lines that carry it: table, store, execute, project, operators, programs, plan, screen, scheduler, lint
   and
   language.
3. The work order: the briefs of those crates plus plan and relations, and the moves.tsv rows of execute, project,
   programs, plan and symbols.
4. PATTERN.md §6.8, START.md, and `checks/dataflow_paths.py` (the probe reads `RuleAnswer::Rows { rows, words, .. }`;
  the
   renumber step is internal to `cross_file`).
5. gate-outcome.md section 8.9, S1 ends with the narrowed spike (move, don't redesign).

M8 and M14 prepare on the owner before spread. M12 seeds the worker copy at open. Host rows cross through
HostTables. Execute reports each distinct crossing to the sink. Cross_file translates and packs it in the worker and receives the handover once per shard.

Use a writable contracts copy C, the pinned 139 Cargo.lock and an empty output and cold target directory. In the builder
checkout
follow BUILD.md Step 3’s STUB_LOCK generation and per-package offline loop, including the composition probe,
all targets and features under -D warnings. Expect zero errors and warnings. With C set to that copy run
`python3 "$C/checks/dataflow.py" "$C"`; expect exit zero and “0 failures”. Graphs are written in the copy.

## 9. Dependency injection and measurement

Inject Instruments into measured services and CrossFileEnv::Budget through new into project. Product passes Off.

## 10. Decisions

Rows 1 and 2 change what a check answers, not how build 139 runs; rows 3 to 9 are designed contracts that build 139 does
not exercise (contracts are not dead code). None of them is counted as a mechanism.

<table>
<tr><th>#</th><th>Decision</th><th>Outcome</th><th>State</th><th>Why</th></tr>
<tr>
<td>1</td>
<td>Plan decisions 7 and 9</td>
<td>Computed-column typing continues validation, changing up to 694 mutant oracle rows from accepted to refused.
Lint admits successful lowering even with a typed fault and runs validation for the diagnostic on a lowering
refusal.</td>
<td>Decision 7: Accepted. Decision 9: Made.</td>
<td>The owner accepted computed-column typing. Lower-only lint admission preserves the code’s behavior under D3.</td>
</tr>
<tr>
<td>2</td>
<td>validate decisions 5 and 6: refusal shape</td>
<td>all 29 refusals match kind, message, query-sized span and origin; both accepted reports match ordered relations,
operator words and step count</td>
<td>Accepted</td>
<td>ruled by the owner</td>
</tr>
<tr>
<td>3</td>
<td>project decision 5: cross_file's per-rule budget guard</td>
<td>inject CrossFileEnv::Budget through new; check RuleBudget per rule and emit FileRefusal::OverBudget (main
ordinary/service.rs:34)</td>
<td>Accepted</td>
<td>a designed contract</td>
</tr>
<tr>
<td>4</td>
<td>ryoql decision 4</td>
<td><code>check_parsed</code> kept, no caller in this build (M11)</td>
<td>Accepted</td>
<td>a designed contract</td>
</tr>
<tr>
<td>5</td>
<td>relations decision 4</td>
<td><code>capability_relation</code>, <code>is_declaring</code> kept</td>
<td>Accepted</td>
<td>a designed contract</td>
</tr>
<tr>
<td>6</td>
<td>corpus decision 4</td>
<td>Keep the product memory adapter. Corpus tests own their private doubles. Lint tests own the selector mock.</td>
<td>Accepted</td>
<td>a designed contract</td>
</tr>
<tr>
<td>7</td>
<td>benchmarks decision 4</td>
<td><code>ProfileUseCase</code>, <code>ProfileToolsPort</code> kept</td>
<td>Accepted</td>
<td>a designed contract</td>
</tr>
<tr>
<td>8</td>
<td>lint decision 2</td>
<td><code>rows</code> call for <code>query run</code> kept</td>
<td>Accepted</td>
<td>a designed contract</td>
</tr>
<tr>
<td>9</td>
<td>validate decision 2</td>
<td><code>Uncompilable</code> kept</td>
<td>Accepted</td>
<td>a designed contract</td>
</tr>
</table>

## 11. Open items and not checked

<table>
<tr><th>Item</th><th>Owner</th><th>Why it is open</th></tr>
<tr>
<td>Answers as store tables (M1)</td>
<td>execute, store</td>
<td>a later perf iteration, measured on its own</td>
</tr>
<tr>
<td>Frozen-set measurements (M8, M12, M14)</td>
<td>programs, execute, screen</td>
<td>Shared preparation follows upgrades.md §§2 and 4. Workers seed private dictionaries from the frozen dictionary of
that compatible load/target.
Section 4.6 names the outstanding measurements.</td>
</tr>
<tr><td>One node for equal steps across catalogs (M9)</td><td>plan</td><td>a later perf iteration</td></tr>
<tr>
<td>One lowering per load (M9, M11)</td>
<td>programs</td>
<td>In this build. Lower each compatible load once and reuse producer outputs (upgrades.md §2).</td>
</tr>
<tr><td>Pooling the seven retained-table sites (M47)</td><td>store</td><td>a later perf iteration</td></tr>
<tr>
<td>One admission (M48)</td>
<td>lint, programs</td>
<td>In this build. Lint admits the call once; load handles each missing compatible group once (upgrades.md §3).</td>
</tr>
<tr>
<td>A fill narrowed by the plan's <code>Demand</code> (M49)</td>
<td>language, languages, execute</td>
<td>a later perf iteration (perf row 3, bead ryo-fmx3.1.16.13)</td>
</tr>
<tr>
<td>M39 transfer coverage</td>
<td>screen</td>
<td>Verify every remaining 139 arm against the transfer rules in M39.</td>
</tr>
</table>

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Tastemaker placements](tm-entries.md#55-package-placements)
- [ ] Can I replay a real fixture with just this package? [Replay contract](profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](QA-DOCS.md#current-review-evidence)

[How to record this review](REVIEW-CHECKLIST.md#accepted-feedback-review).
