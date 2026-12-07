# Levers: Technical Requirements

## 0. Beads

<table>
<tr><th>Bead</th><th>What it tracks</th><th>State</th></tr>
<tr><td>ryo-fmx3.1.13.23.4.167</td><td>the lever-to-crate map</td><td>open</td></tr>
<tr><td>ryo-wmbk</td><td>Recover the measured join CPU loss in the first implementation (D7).
Locate and price the remaining loss separately.</td><td>open</td></tr>
<tr>
<td>ryo-fmx3.1.16</td>
<td>stage 3 perf: pass the perf bars on every bench (children .1, .3, .4, .5, .6, .9, .10, .11, .12, .13)</td>
<td>open</td>
</tr>
<tr><td>ryo-fmx3.1.13.19</td><td>one admission (L1, L2)</td><td>open</td></tr>
<tr><td>ryo-fmx3.1.16.13</td><td>I001 on the general forms (L29)</td><td>open</td></tr>
</table>

## 1. Purpose

The rebuilt architecture should be modular enough to profile and swap approaches quickly. That holds only where a perf
lever's change stays inside one crate. This page lists every known future perf lever, the crates its change touches, and
whether it crosses a contract, tested against the drafted listings (`*/api.txt`).

## 2. Scope

<table>
<tr><th>In</th><th>Out</th></tr>
<tr>
<td>46 perf entries (L1 to L46), each with a verdict</td>
<td>An experiment convention for PATTERN.md (dropped by the owner: &quot;feels like process we dont actually want or
need when we're rapidly prototyping&quot;)</td>
</tr>
<tr>
<td>Proposed listing lines for each lever that crosses a contract</td>
<td>Editing sheets, listings or PATTERN.md (the proposals are for the sheets' author)</td>
</tr>
<tr><td>Changes that are not levers, and why</td><td>Running any lever</td></tr>
</table>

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

Use the active declaration in each layer-qualified listing. Removed declarations are historical.

## 4. Context

<table>
<tr><th>Imports (Ryo crates)</th><th>Outside crates</th><th>Called by</th><th>Crossed per</th></tr>
<tr>
<td>every crate's api.txt and sheet (Aim 3, sections 5b', 7, 11 of the cache sheet)</td>
<td>perf-gains.tsv; the plan's section 10.4; the stage 3 beads</td>
<td>the PM and builders picking perf work</td>
<td>lever</td>
</tr>
</table>

Sources: mechanisms.md (REVERT rows marked "later perf iteration"); gate-outcome.md (best figure ever against build 139,
the join loss, the rule-pack caveat); perf-gains.tsv (parked rows 13 and 53; lost rows 15, 26, 27, 34, 46-48; the "not
measured" rows); the beads of section 0.

## 5. Contract

### 5.1 Use cases (what the crate offers)

ScanWorkers::share(inputs) produces Shared<'p>: Sync. Before spread it partitions qualified bindings by target
(including unclaimed) and compatible load. Each homogeneous job calls open(&shared, share, job_rules) and receives
ScanScratch<'s, Self::Store, Self::Locate>. See ScanWorkers in application/execute/api.txt for the full bounds.
ScanUseCaseImpl names FrozenScan in application/execute/api.txt, BoundPrograms in
domain/programs/api.txt:129
and shared PreparedProgram records in domain/operators/api.txt:34,113–116.

### 5.2 Ports (what the crate needs or implements)

None.

### 5.3 Factories (how an edge builds it)

None.

### 5.4 Key types

L30 adds both OperatorCall and OperatorName variants, the typed argument shape, catalog name/word/lookup and
prepare/kernel points keyed by the new name (domain/operators/api.txt:199,214,261–268,656,665).
For L15, L20, L24, L28 and L39 the respective §8.1 row states the affected contract, owner and approval prerequisite.
The proposals remain parked until replacement declarations and their callers are agreed.

## 6. Requirements

<table>
<tr><th>ID</th><th>Requirement</th><th>Verified by</th></tr>
<tr>
<td>REQ-LEV-01</td>
<td>A ONE-CRATE lever MUST land with no api.txt line changed in any crate.</td>
<td>listing diff (<code>checks/listing-diff.py</code>) on the lever's change</td>
</tr>
<tr>
<td>REQ-LEV-02</td>
<td>A SPLITS lever MUST land as separate changes, one per crate, each measured on its own.</td>
<td>one gate run per part</td>
</tr>
<tr>
<td>REQ-LEV-03</td>
<td>A CROSSES-CONTRACT lever MUST have its listing lines proposed (§8.1) before any builder starts it.</td>
<td>this page, §8.1</td>
</tr>
<tr>
<td>REQ-LEV-04</td>
<td>A SPLIT FIRST lever MUST be split per crate (<code>PRICE_BY_CRATE=1</code>) before it gets a crate.</td>
<td><code>price-root-split.py</code> output</td>
</tr>
<tr>
<td>REQ-LEV-05</td>
<td>A lever MUST NOT special-case a benchmarked rule; the rule text changes first, then general levers.</td>
<td>review against perf work (owner: &quot;we dont want an engine built around rules we're benchmarking on&quot;)</td>
</tr>
</table>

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

The 46 distinct L1–L46 entries have these primary verdicts: 33 ONE-CRATE, 2 SPLITS, 7 CROSSES-CONTRACT, 3 SPLIT FIRST, 1
TRACKING.
L44 tracks the combined work. L29 names three separately owned routes. Only the adopted upgrades and explicit
in-build cache behaviour enter the first move.

Several past changes the sheets' Aim 3 paragraphs list as "still crossing" (perf rows 6, 7, 8, 18, 20, 37, the RUF100
room) are not crossing levers under the drafts: they cross only through calls already on the listings
(`Programs::cut`, `Tables::answers`, `FileBuffers::release`, `Lower::logical`, `Crossing.columns`).

### 8.1 The table

<table>
<tr>
<th>#</th>
<th>lever</th>
<th>source</th>
<th>what it changes</th>
<th>crates whose code it touches</th>
<th>api.txt line that must change</th>
<th>verdict</th>
</tr>
<tr>
<td>L1</td>
<td>one admission, lint half</td>
<td>M48; ryo-fmx3.1.13.19 (empty epoch 19 ms)</td>
<td>After kept/live reuse submit one ordered LoadGroups of missing compatible groups. Skip load on hits, scan on full
replay. Return Vec&lt;Result&lt;LintReport, LintError&gt;&gt; (inbound/lint/api.txt:32).</td>
<td>lint</td>
<td>See owning listing</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L2</td>
<td>one admission, programs half</td>
<td>M48; .13.19 (per-rule typing 103 ms)</td>
<td>Compute admission flags from lowering shapes, cut and slice. Full typed checks only diagnose lowering refusal; query
validate always checks.</td>
<td>programs</td>
<td>See owning listing</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L3</td>
<td>producers parsed once (RUF100)</td>
<td>M11; .13.19 (64 ms)</td>
<td>Lint resolves producer references. Programs parses rule text once per source with its injected parser.
Plan lowers observers and producers in one batch, retaining producer ordinals and outputs.</td>
<td>plan</td>
<td>See owning listing</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L4</td>
<td>one lowering per load</td>
<td>M9; perf rows 1, 8, 20</td>
<td>Lower once per load, logical/prepare per rule at load for Programs::plan. Before spread, merge actual bindings
and prepare one graph per call, compatible load and target using &amp;[WorkerRule] (domain/plan/api.txt:34).
Cross-catalog sharing stays parked.</td>
<td>programs and plan</td>
<td>See owning listing</td>
<td>SPLITS</td>
</tr>
<tr>
<td>L5</td>
<td>faster lowering</td>
<td>.13.19 (412 rules 95-98 ms)</td>
<td>lowering's own passes</td>
<td>plan</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L6</td>
<td>faster parse at start-up</td>
<td>ryoql sheet 8 (no parse bench yet)</td>
<td>the winnow adapter</td>
<td>ryoql</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L7</td>
<td>frozen prepared set shared by every worker</td>
<td>row 13 parked 89d13a19e; M8, M12, M14; ryo-wmbk</td>
<td>§5.1: owner merges selected bindings per call, compatible load and target before spread.
Share matcher-free select records/recipes, static
file tests and compiled literal patterns. Regex-select binding, constants and other first-ask records stay in private
worker buffers.</td>
<td>execute, programs, screen, operators</td>
<td>See §5 and this row</td>
<td>CROSSES-CONTRACT</td>
</tr>
<tr>
<td>L8</td>
<td>worker dictionary as a layer, not a copy</td>
<td>M12; domain/symbols/api.txt:48,54</td>
<td><code>Dictionary::seeded</code> copies the base; <code>FrozenDictionary::layer</code> does not</td>
<td>symbols for private costs, or execute for the switch between the two listed entries (ONE-CRATE in each case)</td>
<td>none: both <code>Dictionary::seeded(&amp;FrozenDictionary)</code> (domain/symbols/api.txt:54) and
<code>FrozenDictionary::layer(&amp;self)</code> (:48) are listed</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L9</td>
<td>language facts for each compatible load and target</td>
<td>M10</td>
<td>Lint builds LinkedLanguage and ScreenLanguage from connections and lends ScanLanguage to execute. Apply the language
at owner bind per compatible load and target (inbound/lint/moves.tsv:17).</td>
<td>lint</td>
<td>See owning listing</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L10</td>
<td>cross-file rules run as their inputs become ready</td>
<td>.16.6 (owner: &quot;you could use rayon for that&quot;)</td>
<td>Waves of ready closed work through SchedulerPort::run (outbound/scheduler/api.txt:46). Dynamic spawn is a separate
parked crossing (§11).</td>
<td>project</td>
<td>See owning listing</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L11</td>
<td>cross-file spreading threshold</td>
<td>M37 (≥128 works, &gt;1 group)</td>
<td>the cohort rule</td>
<td>project</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L12</td>
<td>select kernel</td>
<td>10.4 (select 64.8% of operator CPU)</td>
<td>select's <code>prepare</code> and kernel</td>
<td>operators</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L13</td>
<td>antijoin probe keys; union</td>
<td>M6 (REMOVED; spike K2 prices it); 10.4 (antijoin 13.0%, union 7.9%)</td>
<td>Use Tables::each_key on the probe column, sorted distinct even when other columns differ. One store-owned traversal
feeds the batched recursive probe (M6). S1 prices this path. A later gather/distinct experiment must deduplicate that
column alone.</td>
<td>operators</td>
<td>See owning listing</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L14</td>
<td>a cheaper semijoin or keyed read</td>
<td>operators sheet 7a caveat; rows 26, 36</td>
<td>a narrower keyed read inside a kernel</td>
<td>operators</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L15</td>
<td>release a step's table after its last reader</td>
<td>10.4 (rows kept past their last reader); .16.3 (peak)</td>
<td>Park until caller can supply all selected-rule consumers, including shared nodes, and prove no reader remains.
FileBuffers::release only recycles a dead table. Changing retention changes its public promise
(domain/operators/api.txt:156,179).</td>
<td>operators and caller</td>
<td>See §5 and this row</td>
<td>CROSSES-CONTRACT</td>
</tr>
<tr>
<td>L16</td>
<td>push tests into scans and joins</td>
<td>row 16</td>
<td>plan writes any condition into <code>SelectArguments.condition</code></td>
<td>plan</td>
<td>none: <code>RowCondition::Tested(ryo_operators::SharedExpression)</code> (domain/operators/api.txt:410) takes any
expression</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L17</td>
<td>prepared functions: answer per interned subject</td>
<td>rows 21, 22</td>
<td>a regex or glob test compiled once and answered once per <code>TextId</code></td>
<td>operators</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L18</td>
<td>phase clocks only when asked</td>
<td>M18 (SUPERSEDED)</td>
<td>Profile adapter cost. Diagnostic image passes on, profiler may select run_counters; SDK user may supply instruments
and session report. Product and gate pass Off. No engine reads a clock.</td>
<td>outbound/profile</td>
<td>See owning listing</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L19</td>
<td>fill order and granularity</td>
<td>row 12 (not measured); the reverted two-step fill</td>
<td>the per-file cache behind <code>PlanInputs</code> and <code>ScreenFile</code></td>
<td>execute</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L20</td>
<td>one screen call per file, fills on demand</td>
<td>M15</td>
<td>Park combined screen call. Keep contents, execute fill, checks. Before switching, specify replacement method for
execute, on-demand fill through ScreenFile and an atomic caller change after new entry exists
(application/screen/api.txt:37–38).</td>
<td>screen and execute</td>
<td>See §5 and this row</td>
<td>CROSSES-CONTRACT</td>
</tr>
<tr>
<td>L21</td>
<td>screen reads filled relations in place</td>
<td>M16</td>
<td>Keep execute-written normalized store table (M16). Before assignment, demonstrate stripping node numbers and
interning closed terms through ScreenFile::Reader: TableRead + Copy. Classify any screen interface change
separately.</td>
<td>execute and screen</td>
<td>See owning listing</td>
<td>SPLIT FIRST</td>
</tr>
<tr>
<td>L22</td>
<td>screening: more pairs decided, cost order, caches; <strong>the per-file filter is in this build: upgrades.md section
1</strong></td>
<td>10.4 (most gain); rows 11, 19, 28, 29, 35, 49</td>
<td>the witness algebra and the screens' own caches</td>
<td>screen</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L23</td>
<td>step-level early stops</td>
<td>rows 38, 41; operators sheet 7a</td>
<td><code>Gate</code> and <code>empty_when</code></td>
<td>operators</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L24</td>
<td>languages intern straight into the run's dictionary</td>
<td>M13; symbols' rejected decision 3 (M13)</td>
<td>Park. Change outbound/language/api.txt:6–11 only after specifying replacement for file-local numbering, clearing,
fixed names and suffix translation. Coordinate execute, symbols, store and provider fill contract.</td>
<td>outbound/language and consumers</td>
<td>See §5 and this row</td>
<td>CROSSES-CONTRACT</td>
</tr>
<tr>
<td>L25</td>
<td>cheaper word translation in the store</td>
<td>row 39 (Django 16.29 -&gt; 13.93)</td>
<td>The approved fill protocol opens write_filled(prepared,count), validates filled(filler), permits raw(validated)
before the first eligible bind, then bind_words and bound. Optimise the translated column cache privately after the
shared saturating hit threshold (M13).</td>
<td>store</td>
<td>See owning listing</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L26</td>
<td>parse and walk per language</td>
<td>10.4 (11-22%); rows 33, 44</td>
<td>the walker and tree writer</td>
<td>languages/&lt;one language&gt; (domain/tree for the layout)</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L27</td>
<td>fill per language</td>
<td>10.4 (13%); rows 24, 31</td>
<td>each <code>Fillers::&lt;relation&gt;</code></td>
<td>languages/&lt;one language&gt;</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L28</td>
<td>a new relation, so a rule stops re-deriving a language fact</td>
<td>10.4 cause 2; rows 31, 44, 56</td>
<td>Language-owned vocabulary uses named_declarations/named in the owning provider. D2 gates Python indent-region on
dagster and Rust mention in replay. The named-provider path is ONE-CRATE. Shared vocabulary (CROSSES-CONTRACT) changes
domain/relations catalog and outbound/language generated Fillers. Park new shared additions pending declarations.</td>
<td>owner language or shared catalog owners</td>
<td>See §5 and this row</td>
<td>CROSSES-CONTRACT</td>
</tr>
<tr>
<td>L29</td>
<td>I001 and the rule-pack slowdown</td>
<td>row 3; ryo-fmx3.1.16.13; gate-outcome.md (pack caveat); ryo-wmbk</td>
<td>(a) Benchmark query rewrite in this build, upgrades §7. (b) Later keyed join selection in plan. (c) Later prepared
regex in operators. Each route ONE-CRATE and separately priced.</td>
<td>benchmarks / plan / operators</td>
<td>See owning listing</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L30</td>
<td>a new general RyoQL operation</td>
<td>.16.13's fallback (&quot;a RyoQL operation .. general&quot;)</td>
<td>Park until §5.4 includes new word, call, OperatorName, argument shape, catalog wiring and typed prepare/kernel
points.</td>
<td>operators plus lowering and grammar consumers</td>
<td>See §5 and this row</td>
<td>CROSSES-CONTRACT</td>
</tr>
<tr>
<td>L31</td>
<td>answers as store tables</td>
<td>M1; draft execute decision 5</td>
<td><code>AnswerRows</code> laid out as a table</td>
<td>store</td>
<td>Tables::Answers implements StoredRead for sequential reads and is Send + Sync + 'static.
TableRead's column access and keyed postings stay worker-local (domain/table/api.txt:107–111).</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L32</td>
<td>answer words without the lock</td>
<td>M2</td>
<td>Execute owns AnswerWords beside S::Answers; lint decodes the words and store owns cells alone. Check the read/decode
contract before classifying a lock-free replacement.</td>
<td>execute; lint consumer</td>
<td>See owning listing</td>
<td>SPLIT FIRST</td>
</tr>
<tr>
<td>L33</td>
<td>hand-over read in place, not renumbered by copy</td>
<td>M3, M4 (the removed <code>lend</code>)</td>
<td><code>renumber</code> returns a mapped view instead of a copy</td>
<td>store</td>
<td>none: <code>Tables::renumber(&amp;mut self, Self::Packed, ryo_table::FileRenumbering&lt;'_&gt;,
ryo_table::WordRenumbering&lt;'_&gt;) -&gt; Self::Packed</code> (domain/table/api.txt:89)</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L34</td>
<td>pool the retained columns</td>
<td>M47</td>
<td><code>write_retained</code>'s columns from the worker's pool</td>
<td>store</td>
<td>none: <code>Tables::write_retained</code> (domain/table/api.txt:82)</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L35</td>
<td>pool sizes and budget</td>
<td>rows 37, 54; 10.4 (teardown and allocation about 12%)</td>
<td>size classes, room, per-worker budget</td>
<td>store</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L36</td>
<td>carry fewer columns and rows out of each file</td>
<td>10.4 (&quot;cross-file rules carry every row of their cut input&quot;); row 7 carry half</td>
<td>the cut moves filters before the crossing and narrows <code>Crossing.columns</code></td>
<td>plan</td>
<td>none: <code>Crossing { .., pub columns: ryo_operators::ColumnSet, .. }</code> (domain/plan/api.txt:80)</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L37</td>
<td>cache adapter internals</td>
<td>cache sheet 7 (fc1631d5b1, cdde3779e1, 1654f52371, 9d7c6fc751)</td>
<td>shards, short-key digest, append only the changed records</td>
<td>cache</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L38</td>
<td>warm-run cost around the cache</td>
<td>cache sheet 5c, decision 6</td>
<td>In this build cache compares latest encoded bytes under publication lock and skips identical publication. Lint
calls kept-run lookup/keep after linking a runnable batch. Price separate key/tree-walk changes at their owner.</td>
<td>cache and lint</td>
<td>See owning listing</td>
<td>SPLITS</td>
</tr>
<tr>
<td>L39</td>
<td>one edit re-runs only the changed file's cross-file part</td>
<td>the 177 ms bar; .16.5, .16.10, .16.11; cache sheet 7 (&quot;what the draft does not reach&quot;)</td>
<td>Park under findings-only K. Edits invalidate closed results; preserve binding-qualified frontiers if ever reopened.
See §11.</td>
<td>project and cache consumers</td>
<td>See §5 and this row</td>
<td>CROSSES-CONTRACT</td>
</tr>
<tr>
<td>L40</td>
<td>scoped Tastemaker requests touch only their files</td>
<td>.16.1 (half the 294 cases read one file; parses 6,856 -&gt; 9,072)</td>
<td>Limit scope pruning to proven file-local work. Preserve all closed contributors including inventory-only and
notes-only paths outside selected paths. Require equal replay receipts and the independent real Root hold.</td>
<td>lint</td>
<td>See owning listing</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L41</td>
<td>one Python file in many versions read once</td>
<td>.16.9</td>
<td>the project environment keyed by content, not by version</td>
<td>inbound/lint (its private <code>FileProject</code> implementation over corpus's memo)</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L42</td>
<td>session without a thread-local or the owner thread</td>
<td>M19</td>
<td>a lock in place of <code>on_owner</code></td>
<td>lint</td>
<td>none: <code>SchedulerPort::on_owner</code> (outbound/scheduler/api.txt:47) stays listed, unused</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L43</td>
<td>decoding answers</td>
<td>10.4 (2-3%)</td>
<td>lint's decode of <code>AnswerRows</code> (M44)</td>
<td>lint</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
<tr>
<td>L44</td>
<td>the three-driver join loss, its CPU half</td>
<td>PG 6; split on fastapi at one worker by <code>build/join-split/REPORT.md</code> (driver +6.097 billion Ir, pack
+2.279 billion)</td>
<td>Tracks upgrades §§1–5 and §7, including lint in §5. §6 measures index calls after §§1–2. Enforce replay receipts on
matched windows. Live Root must meet matched 139 Ir and the 35,393,101,848 Ir ceiling (7.3% below control).</td>
<td>owning crates in upgrades §0.4</td>
<td>See owning listing</td>
<td>TRACKING</td>
</tr>
<tr>
<td>L45</td>
<td><code>query run</code>, one large query</td>
<td>.16.12 (2.18 -&gt; 2.66 CPU-s, 87 -&gt; 115 MB)</td>
<td>unknown: in read, parse or evaluation of the function relation</td>
<td>candidates: execute, operators, languages/rust</td>
<td>unknown</td>
<td>SPLIT FIRST</td>
</tr>
<tr>
<td>L46</td>
<td>release any of the five between calls (six with the screens' requirement cache)</td>
<td>inbound/lint/spec.md:736–743,845; owner D4 part (3); mechanisms.md M19; perf rows 7 and 23 (peak memory), row 10
(hashing)</td>
<td>whether the lint session keeps answered pairs, populations, admissions, interned host tables, the selection memo and
glob filters, and each <code>Programs</code>' <code>ScreenRequirements</code> between calls, and the cost of file
content keys and records on keeping calls (<code>off()</code> makes no key): decided by a measurement on Ryo's own cells
after the move, not on Tastemaker's needs</td>
<td>lint</td>
<td>none</td>
<td>ONE-CRATE</td>
</tr>
</table>

### 8.2 Per-lever notes

Notes are given only where the table needs a reason.

- **L1–L4.** Use the distinct admission, batch lowering, per-rule preparation and merged bind units in §8.1.
  The per-rule split stays. A rule that lowers runs even if typed validation would reject it.
- **L7 (row 13).** In this build (upgrades.md section 4). Its own figure is the tip's `prep=` counter on fastapi, 1.637
  CPU-s at ten workers against 0.351 at one: about 1.29 CPU-s of re-binding (`build/join-split/GAINS-SCOPE.md`, gain
  1b). The 3.619 against 1.380 CPU-s headline mixes it with the one-worker driver gap and the pack.
- **L7.** Bind and prepare screens in a mutable dictionary per compatible load/target; freeze before spread.
  Workers use Dictionary::seeded (domain/symbols/api.txt:54). Only future L8 uses FrozenDictionary::layer (:48).
- **L13, L15, L20, L21, L24 and L28.** The build uses the baseline in each §8.1 row. Any future contract crossing
  requires its replacement listing and consumer before implementation.
- **L29.** The rule pack is a benchmark asset, not engine code. The owner: "we dont want an engine built around
  rules we're benchmarking on" (ryo-wmbk). So the rule text comes first. Then come general levers: a keyed join chosen
  by plan where a cross join filters on equality, and a prepared regex in operators. Both help every rule. Gate-outcome
  says no Python CPU cell can reach the c63 figures until this closes.
- **L30.** Only additive lines in operators. Ryoql reads operator words through `E::Operators`, and its operation
  shapes are private. Plan matches only the variants it needs, with every other variant meaning "every column" (plan
  decision 6(a)). Screen reads a step's meaning from operators' `StepSummary` (M39). Check plan's default handling
  before adding any specialized behavior.
- **L31, L33–L35.** Store owns table layout, renumber, retained writers and pools. L32 belongs to execute.
- **L44.** Selected source-file deltas on full fastapi, one worker: screen +1.00 B Ir, lowering +1.03 B, environment
  +0.90 B, evaluation +0.62 B and library +0.63 B. REPORT §3.2 also gives parsing +0.37 B, fills +0.50 B and
  answers +0.28 B. Separately, the zero-file workload adds 2.234 B Ir (REPORT §4).

### 8.3 Not levers, and why

- **In the build already, not future:**
  - K's findings-only store must replay every rule’s answer, including cross-file answers, on a full hit.
    Django warm CPU and wall have separate floors. Replay remains required at either timing verdict.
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

<table>
<tr><th>Level</th><th>Tool</th></tr>
<tr><td>Per crate</td><td>Use gate-nocopy §8.1's files-mode map, matched traces, tag and workload.</td></tr>
<tr>
<td>Per operator</td>
<td>The injected instruments' clock and counts at each operator's points (profiling.md; replaces the STEP-COSTS ledger,
M46).</td>
</tr>
<tr>
<td>Per kernel</td>
<td>main's operators <code>kernels</code>/<code>graphs</code> divan benches, restored by the operators work order, and
one language's <code>fillers</code> bench. Ryoql's bench is an empty divan main; nothing at the tip benches a kernel
today.</td>
</tr>
</table>

Verify ONE-CRATE in the product workspace with C pointing to contracts and BEFORE to its approved baseline.
For operators, B2 uses:

```bash
set -eu
listing=$(mktemp)
cargo public-api -p idiomatic-sh-ryo-operators -sss > "$listing"
python3 "$C/checks/listing-diff.py" ryo_operators "$listing"
cmp "$BEFORE/domain/operators/api.txt" "$C/domain/operators/api.txt"
```

Expect empty diffs and exit zero. G1 prices mapped exclusive Ir and total on all five gate projects.
L45 needs matched traces of its actual large query before attribution.

## 10. Decisions

<table>
<tr><th>#</th><th>Decision</th><th>Outcome</th><th>State</th><th>Why</th></tr>
<tr>
<td>1</td>
<td>L7</td>
<td>share_freezes_before_spread verifies one preparation per admitted load/target, stable IDs and once-only charges
across shards.</td>
<td>Settled</td>
<td>application/execute/tests.tsv:168</td>
</tr>
<tr>
<td>2</td>
<td>L24</td>
<td>Park the file-local numbering and translation changes of §8.1.</td>
<td>Made</td>
<td>M13</td>
</tr>
<tr><td>3</td><td>L28</td><td>Use D2's named route for language-owned relations.</td><td>Made</td><td>M51</td></tr>
<tr>
<td>4</td>
<td>L30</td>
<td>Add the full catalog and point surface of §5.4 before implementation.</td>
<td>Made</td>
<td>operators owns operation names</td>
</tr>
</table>

## 11. Open items and not checked

<table>
<tr><th>Item</th><th>Owner</th><th>Why it is open</th></tr>
<tr><td>L39 against the one-edit bar</td><td>owner</td><td>see below</td></tr>
<tr>
<td>L44, the join loss (peak half)</td>
<td>PM</td>
<td>the CPU half is split and in this build (upgrades.md sections 1, 2, 3, 5, 6); the peak half (Django 272 -&gt; 433
MiB) is not split (<code>build/join-split/REPORT.md</code> section 8)</td>
</tr>
<tr><td>L45, <code>query run</code> on one large query</td><td>PM</td><td>not split by crate</td></tr>
<tr>
<td>Dynamic spawn</td>
<td>project, scheduler</td>
<td>Parked. Measure ready waves on the same closed workload before proposing a scheduler contract.</td>
</tr>
</table>

L39 keeps findings only and invalidates cross-file replay on edit. The stage-3 Django edit bar stays 177 ms.
The independent Django gate orients at 2,313.2 ms wall, NF 6.05%; compare K's 0.4748 CPU-s and 0.4753 wall-s separately
(gate-outcome §8.6).
Project owns the remaining gap (outbound/cache/sheet.md decision 5).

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
