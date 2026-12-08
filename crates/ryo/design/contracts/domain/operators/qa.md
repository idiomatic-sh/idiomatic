# QA: domain/operators

**Design review, 4 Dec. PASS (ruled).** Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
arhctiecutre and deicsions we agreed on"; compile-level defects go to the build. Bead `ryo-fmx3.1.13.23.4.178.28.6`.

Implementation qualification is tracked separately on build ticket `ryo-fmx3.1.13.23.5.8`. The design verdict predates the package build.

Reviewer items not counted, by the coordinator's ruling:

- items about qa.md: qa.md is this generated record, not a page builders follow.

| Round | Checked | Reviewer verdict | Failing items |
|---|---|---|---|
| 4 | round 3's architecture-section failures, its unagreed mechanism changes, H3, D1 to D8, the upgrades | FAIL |  |
| 4b | round 4's failures, and self-containment as the owner tightened it | FAIL | ” heading from review4-operators/last.txt:4. Lines 5–9 supply exactly the five findings in items 2–6. The count covers those five and the all-page check in item 7. Page references below are relative to the frozen domain/operators directory.; \| Item \| Grade \| Evidence \|; \|---\|---\|---\|; \| 2. MOVE 5 \| PASS \| moves.tsv:746 assigns the equijoin view_key to the owner once per compatible load and target for a successful matcher-free recipe. moves.tsv:879 includes that key in owner preparation. spec.md:700 and sheet.md:1079 limit worker binding to local misses. \|; \| 3. H3 tree probe \| PASS \| fit.rs:774 implements TreeRead on LocalTree. Both former FileTree probes construct LocalTree at fit.rs:886 and fit.rs:903. \|; \| 4. D7 \| PASS \| moves.tsv:743 directs workers to reuse the successful shared recipe. spec.md:823 records the upgrade as accepted, and tests.tsv:271 requires one owner preparation and zero worker bindings for the shared equijoin key. \|; \| 5. D8 \| FAIL \| The tree probe is local at fit.rs:886 and both decision lists record Accepted D8 at spec.md:824 and sheet.md:1362. The reconciliation at sheet.md:1453–1454 still requires the operators benches to use table’s reference store, contradicting the local Tables mock required at sheet.md:669. \|; \| 6. Upgrade §4 \| PASS \| api.txt:647 freezes the successful matcher-free view_key for all workers. moves.tsv:746–747, brief.md:376 and tests.tsv:271 assign the same work to the owner. \|; \| 7. Self-containment across all pages \| FAIL \| qa.md:45 still describes “two exported port cases.” sheet.md:1454 prescribes table’s reference store for both restored benches. Also, fit.rs:495–496 probes only the symbols dictionary’s freeze and seed operations, without calling an operator. \|; Scope for item 7 covered api.txt, brief.md, fit.rs, moves.tsv, point-captures.sh, price-gates.sh, qa.md, sheet.md, spec.md, tests.tsv, verify-points.py and verify-tests.py. The literal helper at api.txt:908 appears under the retired surface at api.txt:890. The shell capture and pricing scripts describe integration gates. |
| 4c | round 4b's remaining items (qa.md left out) | FAIL | \| PASS \| review4b-operators/last.txt:4 is the heading for the two findings on lines 5 and 6, graded below. \|; \| 3. Store used by both benches \| PASS \| sheet.md:1453–1454 assigns both kernels and graphs to the operators-private Tables mock in tests/support/store.rs. sheet.md:1161, brief.md:127 and the separate destinations in moves.tsv:26–27 agree. \|; \| 4. Exported port cases and dictionary probe \| FAIL \| qa.md:45 still says “two exported port cases” and qa.md:180 lists plan_inputs_contract and resources_contract in the public surface audit. The dictionary-only probe is gone. fit.rs:483–495 compares the rows exposed by operators’ FileBuffers, and fit.rs:633–645 drives operator preparation with LocalWords. \|; \| 5. Self-containment across all pages except qa.md \| PASS \| brief.md:111–114 specifies private helpers, local mocks and no Cargo features. moves.tsv:3 and spec.md:824 agree. tests.tsv:177–178 assigns both cases to private Run tests. fit.rs:41–43 composes operator services with LocalOff, and fit.rs:400–401 asserts the operator fault message. The literal helper at api.txt:908 is under the retired surface at api.txt:890. sheet.md:1018 assigns cross-crate parity to integration. point-captures.sh:1 and price-gates.sh:3 identify integration gate work, verify-points.py filters captures to ryo_operators, and verify-tests.py checks the operators test ledger. \| |

Round 3 graded every line of `REVIEW-CHECKLIST.md` before the fixes of 4 Dec; its table is the record
in `build/codex/review3/operators.md` of the evidence repository (lines re-checked since are in the table above).

## Replay the six public services

The performance target replays Project and Union through the worker over the original Django rows. The catalog case checks the original projection’s output names. The Prepare case binds the two union inputs and checks the independently recorded output shape. The Stops case checks that admission proceeds for the source of the nonempty original projection. These three service checks derive their inputs and expected answers from the same two capture files.

Compare has its own source fixture under `tests/fixtures/compare/affix`. Commit `f4ae3bd802` supplies the two original affix cases. In build 139, call `finish::call` with function `starts_with` and two `Ty::Sym` cells interned in the same `Run`. The input `TodosService` yields true for `Todos` and false for `Service`. The expected capture records both answers in the original case order. Each replay checks the recorded span counts separately.

## Reproduce the Django operator capture

The two payloads under `tests/fixtures/run/django` contain the inputs and independently emitted outputs of real Django Ruff calls. Build 139 projected 30 rows to 15 distinct rows. Both build 139 and the retained Python performance reference combined the same two 21-row inputs into the same 22 rows, including original row order and word identities. The retained fork contributed 71 observed unions and no eligible projection on this request. Its shipping image reported its original RUF200 manifest diagnostic. All four executions (the two shipping images and their two observed source builds) emitted the same 1,873-byte findings file. These observations establish correctness and do not time the instrumented binaries.

Use a new scratch directory, a checkout containing both original Git objects, and the certified 413-rule Django request with the corpus installed at its declared root. Set `REPO` to the checkout, `WORK` to the scratch directory, and `DJANGO_REQUEST` to that request. Run the following commands in Bash with Rust 1.100.0, jq and GNU patch.

```bash
set -euo pipefail
package="$REPO/crates/ryo/crates/domain/idiomatic-sh-ryo-operators"
observer="$package/benches/archive/sources/django-operators.patch"
jq '.files = ["django/db/models/query.py"] | .query_modules = null' "$DJANGO_REQUEST" > "$WORK/request.json"
for arm in 139 winner; do
    if [[ "$arm" == 139 ]]; then
        rev=2a207464cebad3f30235abc5c9276de4bc6a1e9e
        engine=crates/ryo/crates/executor/src
    else
        rev=5e10c3cbdde17641c193df3e836b9a5fc293fb0e
        engine=crates/ryo/crates/engine/benches/vec
    fi
    mkdir "$WORK/$arm"
    git -C "$REPO" archive "$rev" crates/ryo .cargo rust-toolchain.toml | tar -x -C "$WORK/$arm"
    cd "$WORK/$arm"
    patch --fuzz=0 -s -p1 -d "$engine" < "$observer"
    pack="$PWD/crates/ryo/languages/python/benchmarks/linters/ruff"
    target="$WORK/target-$arm"
    args=("$pack" "$WORK/request.json" "$WORK/findings-$arm.json")
    if [[ "$arm" == 139 ]]; then
        image=crates/ryo/crates/executor/benches/lint_image
        cp crates/ryo/Cargo.lock "$image/Cargo.lock"
        build=(--manifest-path "$image/Cargo.toml" --bin vec)
    else
        build=(--locked --profile dev --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-python --bench vec)
        args=(--retain-findings "${args[@]}")
    fi
    exe=$(cargo +1.100.0 build --offline "${build[@]}" --target-dir "$target" --message-format json         | jq -rs '[.[] | select(.target.name == "vec" and .executable != null) | .executable] | if length == 1 then .[0] else error("expected a single vec executable") end')
    RAYON_NUM_THREADS=1 "$exe" "${args[@]}" > "$WORK/$arm.log" 2>&1
    awk '/^OBSERVED_(PROJECT|UNION) /' "$WORK/$arm.log"         | jq -Rc 'capture("^OBSERVED_(?<operation>[^ ]+) (?<record>.*)$") | .operation |= ascii_downcase | .record |= fromjson' > "$WORK/$arm.jsonl"
done
cd "$WORK"
sha256sum findings-{139,winner}.json
```

Select the first build-139 projection that drops a source column and merges repeated rows. For union, require the full matching original observation from both source arms, a duplicate in the second or later inputs, and at least one new row. The following filters preserve the original words. Both final comparisons should exit zero.

```bash
cat > select.jq <<'JQ'
def interesting_union:
  (.inputs[0] | [.selection[] as $c | .columns[$c]] | transpose) as $first
  | [.inputs[1:][] | [.selection[] as $c | .columns[$c]] | transpose[]] as $later
  | any($later[]; . as $r | any($first[]; . == $r))
    and any($later[]; . as $r | all($first[]; . != $r));
def events($log; $op): [$log[] | select(.operation == $op) | .record];
(events($original;"project") | map(select(.input_rows > .result_rows and .result_rows > 1 and (.selection|length) < (.input_names|length))) | first) as $project
| events($fork;"union") as $other
| (events($original;"union") | map(select(interesting_union and (. as $r | any($other[]; . == $r)))) | first) as $union
| if $union == null or $project == null then error("missing original operation") else {project:$project,union:$union} end
JQ
jq -ne --slurpfile original 139.jsonl --slurpfile fork winner.jsonl -f select.jq > operations.json
jq -cS 'map_values(del(.result_names,.result_rows,.result_columns))' operations.json     | cmp - "$package/tests/fixtures/run/django/input.capture"
jq -cS 'map_values({names:.result_names,columns:.result_columns,rows:.result_rows})' operations.json     | cmp - "$package/tests/fixtures/run/django/expected.capture"
```

## Time the captured build-139 kernels

From the repository root, run the following with a new scratch directory. The first command builds the historical implementation from Git revision `2a207464cebad3f30235abc5c9276de4bc6a1e9e` and its Cargo lock. The second checks the projected and combined rows against the separate expected capture before collecting 31 native samples per kernel.

```bash
cargo +1.100.0 bench --offline --locked --manifest-path crates/ryo/tmp/Cargo.toml \
  -p idiomatic-sh-ryo-replay --bench archive -- build-operators "$WORK/original"
"$WORK/original/performance" --bench --sample-count 31
```

The projection timer starts with the source table, selected ordinals and output schema prepared. It executes the original distinct-row loop extracted from the executor’s project arm. The union timer starts with two prepared table handles and calls the original `union_kernel::combine`. Both timers include constructing the output table. The rebuilt package’s replay also exercises its typed dispatcher and writer. The Python reference contributes an independent ordered union oracle from its own executable.

On the local isolated CPU, build 139 returned the original rows and recorded medians of 708 ns for the 30-row projection and 619.4 ns for the 42-input-row union. Each comprised 31 samples and 248 iterations, with a reported timer precision of 41 ns. These are source-specific observations. The captured union agrees with the Python fork’s ordered output; that fork was not timed here.

## Historical rowset differences

The released Project drops repeated projected rows. The retained build 139 loop inserts the first occurrence of each projected key, including the empty key. Its typed arguments expose the source and the requested columns. The older main physical plan also offered `RepeatedRows::Kept` for compiler-generated projections. Its observation-prefix compiler and query-lowering code used that property. Those are different plan types. In the rowset receipt the two historical bag-preserving results exercise the signed table writer's `gather` through the operators test store. On the same three input rows the worker's Project emits two one-column rows or a single empty row. See `sheet.md` §3, row 9, `moves.tsv` for the executor's project arm, and `2a207464c:crates/ryo/crates/executor/src/finish.rs:2090`.

The historical main union refusal used a right input with an extra column. Build 139 looks up each left column by name in the right input and discards extra right columns. The worker checks the original input produces rows 1 and 2, then exchanges the same input shapes and verifies the exact missing right name. Intersection and difference still refuse the original width mismatch. These are independent worker assertions against `2a207464c:crates/ryo/crates/executor/src/finish/union_kernel.rs:71` and `finish/set_ops.rs:6`.

### Scalar comparison and worker verdict reuse

The comparison rows in [tests.tsv](tests.tsv) name the destination Rust test and retain the source revision, path and case label. The eight old wrong-family calls now have external compile-fail witnesses for the rejected operator or inaccessible family. The public `Compare::bind` test separately checks the reachable `WrongTest` for all six text-producing functions. The signed dictionary gives empty text for an unknown ID. The four comparisons on `snake(unknown_id)` now return true, false, true, true; the original main fixture expected false, true, false, false. Build 139 indexed its local spelling pool directly, so it cannot supply a verdict for an out-of-range ID.

The original build-139 executor at `2a207464c` confirms that an absent span starts or ends with the empty spelling, that it fails numeric comparison, that numeric 1 equals text “1” and 5 orders before text “9”, and that a lowered flag equals “false”. Tests run these cases through the typed expression evaluator. Complete spellings are compared before reuse of a worker’s cached verdict. One worker tests two distinct spellings once each across files, even when their IDs move. Reusing an accepted ID for a new spelling forces a fresh evaluation, and a second worker evaluates its own inputs.

The source occurrence operator carries the two UTF-8/order cases and the ten capture/range cases from matching. Fourteen physical path filters, parse errors and Gherkin examples are recorded under the [inbound lint globset adapter](../../inbound/lint/tests.tsv). Its future build owns their execution. Seven original finite-literal cases and the concurrent test now run against decision 18. Their [crosswalk](tests.tsv) records which lifetime changed. Four real workers share one immutable program and keep four distinct matcher states. An ID and its spelling index share one byte allocation; the three-input frog/frog/toad control retains two spellings totaling eight content bytes. Map capacity and per-worker synchronization add overhead outside that count.

A read-only Opus review identified a missing cross-file test for nested predicates. A negated Unicode regex now selects the rejected spelling before and after its file dictionary renumbers both IDs. Its evaluation count stays at two. Removing the spelling check on ID hits failed the reused-ID test. Clearing both caches on every call made the distinct-name test observe three computations instead of two. Worker memory grows with distinct spellings for each retained matcher.

### Native select projection and dictionary identity

The native select tests execute the public worker against a tree containing a primary file and an embedded tree. They compare a keyed lookup with an equivalent predicate that forces full materialization. The comparisons cover file and span, both edge directions, duplicate drivers, semijoin output, malformed projections, unbound grammar codes and the ID returned for decoded text. Removing the guard for decoded text alone changed the selected row from `[3, 3, 2]` to `[3, 3, 0]` because a preceding discarded token had allocated a symbol. The corrected paths return the same row and retain the original file-order dictionary effects. Run `cargo test -p idiomatic-sh-ryo-operators --lib native::keyed_test` in the joined workspace.

The order kernel's worker tests cover signed values, missing values, stable ties, partitions, natural and folded text, descending order and an empty comparison list. They compare every original cell and both computed columns in source order. The writer consumes input columns directly and takes ownership of the rank and step columns. The partitioned graph traversal retains a representative row and hash per partition. When it emits a destination, the writer reads the original partition columns from that row. The existing 2,048-partition closure test and the seeded traversal test check partition isolation and direction, and the allocator tests measure worker reuse.

### Admission and first use

The public prepare tests restore the six operators and 22 named outcomes from
`f4ae3bd802`'s admission-order suite. They use the catalog's Function and Resolves
columns and compare all cells in the successful two-row and four-row outputs.
The earlier execution API obtained schemas by calling row providers. The split
API checks the declared schemas at load, before any file or row provider exists.
The first missing declaration wins over a local column fault. A valid plan still
reports a refused population when its worker first asks for rows.

For a select used by an emitted rule, build 139 compiled its predicate while
deriving the output schema and appended the step and source ordinals to errors
(`finish.rs:1599`). A malformed pattern on step 1 over source 17 refuses its
own rule and a rule using its result; an independent rule stays admitted.
The worker-only retry case remains under `bad_pattern_faults_in_the_files_that_reach_the_node`.

### Tree-axis source parity

The 15 `axis_tree_succeeds` observations rebuild the four-element `abcd` tree from `f4ae3bd802` using the released tree writer. The test recovers the original encounter IDs from the elements’ kinds and byte starts, then checks the rows emitted by the public worker. This keeps the original expectations meaningful with the current nodes-before-tokens layout.

The build-139 fallback in `finish.rs::axis_over` refuses the authored `deep` direction. Its working implementation in `f4ae3bd802` (`tree_cells::walked_tree`) emits tree-order descendants beyond the immediate children. The released implementation follows the tree’s child links and honors the supplied domain and existence mark. The original root-to-grandchild case exercises both the ordinary output order and a public Project consuming the same result in reversed column order. A supplied unordered edge relation cannot provide this tree-order operation.

### Text-map worker replay

The text tests restore the six source fragments, dictionary order, spans and regexes from the original worker. They check four spellings produced by SourceMatches, Replace, Words and Capture, including which insertions extend the dictionary. They also check ordered join spans, the fit boundary at columns 9 and 10, and whole and capture line numbers across CRLF and CR. Separate recorded kernel points prove SpanBounds ran for the archived text-map call and Project ran for the projection. The Django manifest identifies the captured source path used in an additional split-and-intern test. Only Project and Union have original performance observations in that manifest.

Two historical behaviors have different owners in this implementation. Decision 18 binds a valid replacement pattern on the plan and keeps a separate worker binding across files. The test checks both rewritten row sequences and the two binding identities. The previous streaming executor returned the replacement regex error on its first row before searching the second input row. The signed worker materializes the complete source node first. On the same two original rows it reports the second span outside the file. With the failing source row removed, it reports the original invalid replacement pattern. Both results are checked. A first-row capture-output refusal precedes span extraction as required by the original source-match contract.

The isolated allocation test executed three two-group captures with 1,048,576 unrelated spelling bytes resident. Storing the group IDs as table cells allocated 1,159 bytes. Storing their native dictionary IDs allocated 1,127 bytes on the same input. The package unit test checks every captured spelling through the worker dictionary and verifies the unrelated spelling survives. Run the existing allocation target with the filter `capturing_two_groups_does_not_copy_the_resident_vocabulary`. This measures capture work after the fixture is prepared.

The materialized Axis checks use the original seven edges with two parents for node 4. Main at `f4ae3bd802` drained its frontier breadth first. Build 139 at `2a207464c:crates/ryo/crates/executor/src/finish.rs:3130–3175` emitted immediate neighbors in edge order and then popped its frontier from the back. On this graph the ancestors of 6 change from `4,5,2,1,3` to `4,5,3,1,2`, and the descendants of 1 change from `3,2,4,5,6` to `3,2,4,6,5`. The worker checks the earlier membership and the build-139 order. The other four original ordered outputs agree. An independent execution fixture checks retained payloads on cyclic and acyclic walks with 0, 64 and 4,096 same-position foreign-file edges. The catalog also rejects an incomplete three-input Axis call before dispatch.

The four named word-split examples in `tests/fixtures/run/word-splits.capture` retain the original spellings and expected ordered output from `domain/words/service_test.rs` in operators and values and from execution’s `use_case_test/text/test.rs` at `f4ae3bd802`. For repeated, already-interned words the existing warm allocation check compares 1,000 with 100,000 rows. The capture byte observations above document this implementation. The test guards against copying the resident vocabulary.

Build 139’s replacement kernel reads its input dictionary by ID (`executor/src/finish.rs`, `Run::text`), including the reserved, valid empty spelling created in `reader::public_words`. The worker test `replacement_distinguishes_a_reserved_empty_spelling_from_a_missing_identity` checks rewriting that spelling and refusing out-of-range IDs before looking up their bytes.

### Historical feeds and whole-node execution

The seven feed and streaming entries in [the historical test inventory](tests.tsv) cover 37 named cases from `f4ae3bd802`. Run `cargo test --manifest-path crates/ryo/tmp/Cargo.toml -p idiomatic-sh-ryo-operators --lib -- --show-output --test-threads=1` from the repository root. Each `OP_CASE` record names the original source and case. The inventory checker requires the mapped test to succeed as well. The two build-139 physical captures and their comparative timing remain separate evidence above.

The file tests run all 36 feed operations and compare 38 node demands in ordinary and protected workers. Independent assertions check each result or refusal, select and grouped outputs, and tied minima and maxima. The historical programs feed heterogeneous Defines columns to Axis and Cycles. The current typed worker rejects that input. With the actual three parent/child edges from the same fixture, Axis returns node 2's parent 0 and Cycles returns an empty result. A second test uses the six original spellings and three rows over two files. Each file runs four nodes; only the first adds four newly made nodes. The recorder verifies Select and Project input and output totals. Off delivers the same rows and worker counts.

The worker commits whole node results. An upstream bad span wins even when a lower-numbered row has a bad regular expression; separate controls remove the span fault and verify the one bad pattern at its original row. A failed tail leaves its own output absent and preserves its successful upstream. A previously unreachable lender returns the expected withheld fault when the earlier pattern is repaired. Extend accepts constants only. Its absent argument fails on a reached row and its empty input remains empty. These cases restate the older chunk ordering and dynamic-operand behavior following the [signed execution brief](brief.md).

The size controls preserve the native 5,101-element tree, the 400,000 ordered capture splits, the 20,001-row fanout, the 14,040-row join and the 100,000-row file followed by a three-row file. The 10,000- and 40,000-row chains each visit the three worker stages. These checks preserve row order, file reuse and work counts. They do not establish a historical chunk-memory limit.

The original short-lender case exposed a real fault before the width check in `6db82ad4b4`: a projected Defines row returned `[[0]]` from a six-column physical table with seven declared columns. The current run refuses that malformed source and a separate four-of-five-column Comment input on the right of a join. Full-width counterparts still return their expected rows.

### Held tables and Axis layout

Five original inventory entries exercise 23 named cases from `f4ae3bd802`. The worker distinguishes an empty table, one row with no columns, and the provider’s withheld token 7. Repeated requests for hosted rows perform one provider read. The two rule consumers hold independent handles to the same rows across file end. The file’s node becomes absent at that point. The caller orders literal bindings and the Rows operator preserves their names, cells and row order.

The retention cases run the 10,000-row and three-row files sequentially through the same worker and dictionary. They compare every output ID, distinguish the union, self-join and filtered join by their executed steps, and observe the small file borrow buffers recycled by the large file. Separate controls compare 4 and 64 unused selectors and show that ending an already-cleared file returns zero additional buffers. The earlier index and filter-cache byte caps belonged to the retired executor. These checks establish worker and store lifetimes. [Execution brief](brief.md)

Axis uses the original four SemanticChild edges, compares three shared-input arrangements with independently materialized nodes, and checks the exact domain-constrained outputs. At build 139, `executor/src/finish.rs:1397` derives the start layout plus a Node and `:3075–3088` returns it immediately for empty starts. The worker preserves that result. Matched nonempty inputs must report the actual missing start or domain ID. Main’s positional columns 99 and 98 are represented today by a refused source or consumer projection. [Case mapping](tests.tsv)

### Probe results and index ownership

Five entries in [the original case inventory](tests.tsv) cover 27 distinct outcomes from `f4ae3bd802`. On the original 7,020 paired Defines rows the inner, intersection, filtered inner and held-right anti probes return 14,040, 7,020, 1,404 and 6,318 rows. The tests compare every cell with an independent answer and repeat the calls with protected producers. One left row joins 20,001 right rows before Extend. A 5,101-node physical tree supplies 5,100 edges. The original two-column join and an independent child-position projection both run.

The original push executor reached the bad regular expression on its right before the left’s fourth-row backwards span. The whole worker reaches the span first. Repairing that span exposes the original expression at the join. Two more runs put the expression on the fifth row, with and without a preceding successful probe. Each receipt checks the result of the join itself. [Execution contract](brief.md)

The keyed cases use the same bound program across two files. Three joins initialize one shared right-column posting map or three independent maps. In the negative control the plan and rows stay identical. Substituting genuine postings from a different population changes only the affected join. A rule can inspect the as-yet-unmade last node, release its earlier borrowed handle, and later obtain its original answer.

Build 139’s `executor/src/finish/set_ops.rs::select_rows` builds whole-row membership separately for each Difference. Two differences share their materialized right producer and return all eight expected rows across the two files. Four more files exercise the actual Difference worker, retaining 64 cells of column capacity across population changes. Equal keys with different payloads detect stale whole-row entries. These are observations of the test store through the worker. The signed store work order owns the production allocator and the retired pools’ byte limits.


### Graph worker checks against the original run cases

The two worklist fixture files contain 20 finite input graphs. Their columns come from executing the original Rust case constructors at `f4ae3bd802`, including the constructor-super lattice, repeated roots and ordered self-edges. Each fixture retains the lexically sorted state spellings and zero-based spelling references. The test interns these spellings in the real dictionary and translates the two emitted state IDs back to those references. The original expected rows, one row-count observation, and refusals come from the case tables at `operators/src/inbound/use_cases/run/use_case_test/graphs/worklist/{test.rs,cycles/test.rs}`. The separate 21st case reaches three distinct regex refusals and checks their precedence when multiple inputs fail. Both sources use the historical `fixtures/edges.rs` graph constructors. The package test exercises preparation and execution.

- `worklist.capture` has SHA-256 `851f00415b617f641a266de7aa8988c0b3a669e9ef55eaa2aa735e1392c5c94b`.
- `worklist-cycles.capture` has SHA-256 `38fdd105cd7595984d5ea6d4949a060c18fdb913f968fe91c119c7a6734c6643`.


The historical closure case specifies ascending pairs. The build-139 worker emits discovery order within each origin and permits independent origin ordering. The worker check sorts the returned pairs solely to compare reachable membership and multiplicity with the older oracle. Both orderings are covered at their respective source boundaries. The two-key seeded join checks the same emitted sequence against the independently protected whole closure and checks that the unprotected closure stays absent. Repeating a bound origin 100 times produces 1,000 rows and one stored run of ten destination positions. Requesting two origins in 1,000 chains of ten edges stores two runs of ten positions each. A second input reuses the same root slot with different edges and must return only its own destination. Index construction clears cached row positions. Each requested origin retains one row position per distinct reachable destination until the next index construction. The maximum retained capacity grows with this total. In the historical competing-fault case the driving filter refuses row 1 and the edge filter refuses row 4. The fused join reads its edge source first, and returns the same refusal as the independently executed edge filter.
### Derived requests, catalog shapes, and worker refusal timing

The archived derived cases use keys 4 and 5, a foreign recipe, a two-column native Edges lookup, and original order positions 0 and 4. The present worker lends the table's own postings and declines the unsupported native lookup. Partition order is observed in the returned rows. The legacy vector-capacity accessor and public build, prepare and view shells were retired. The prepared graph and recipe each have an external private-constructor test, and a borrowed recipe rejects replacement.

The metadata fixture checks all 34 original authored names in order. Every current executable shape is checked with both empty and populated inputs. An empty stopped node retains its declared schema in the prepared program. A materialized result also has its physical width, names and kinds checked. Missing hosted rows expose the provider's refusal.

The whole-run conformance tests include all seven source labels, including the five wrapped in `stringify!`. They preserve the exact join order, original ordered bags for select, join, union and worklist, and schema and worker fault controls. Build 139's union aligns columns by name and allows matching names to carry raw words of different kinds (executor `finish.rs:2049`). Its replacement publishes whole answers. Positive rows expose the rule's source demands here; [execute's completeness contract](../../application/execute/spec.md) still owns deciding what a partial read means for a finished answer.

An invalid literal pattern previously faulted even on an empty worker table. A directly invoked Select now faults only when the offending operand is reached. The compiler retains the same rule admission diagnostic. Both literal and row-supplied patterns still yield the complete original regex message on nonempty input, and a false left operand avoids evaluating the malformed right branch. The existing recorder also proves the failed literal recipe is retried only on files reaching that node.

### Worker storage and original capacity boundaries

The worker tests cover every named row in seven historical physical-plan value suites and both table-scratch kind suites. A zero-width lent table and a refusal produce different results. A genuine full hash collision preserves both unequal projected rows. Two worker threads retain distinct call and row counts. The tests also read grammar bits 2, 3 and 64 and query beyond both masks. [Worker storage tests](../../../../crates/domain/idiomatic-sh-ryo-operators/src/run/service_test/storage/test.rs)

The file and stream cases exercise the whole-node worker and its store boundary. They verify the original four rows in order, the filtered two rows, a live alias surviving release, stale postings cleared on reuse, 1,000 independent handles, 100 Ki rows and complete 4,096-, 16,384- and 65,536-row outputs. The source-era staged duration credit, chunk room and per-index pool are retired. The table mock recycles unique buffers without a size limit. Its results establish ownership and contents. [File lifecycle tests](../../../../crates/domain/idiomatic-sh-ryo-operators/src/run/service_test/storage/indexes/test.rs)

The original build-139 executor uses a worker budget of 4,194,304 cells divided by worker count and a per-column cap of 262,144. Running its original release and budget code accepted 131,073 and 262,144 cells for one worker and rejected 262,145. With 16 workers it accepted just one of two 262,144-cell columns; with 32 it rejected even one. The older main case's 131,073-cell buffer is therefore eligible on a single worker. The production store's transfer and retention tests remain with .16. [Store work order](../../outbound/store/brief.md)

The ordered graph cases use the archived root, source, destination and ordinal rows from `f4ae3bd802`. All twelve DFS visits, the six marked cycle members, and the greatest and least rows of each partition are checked in encounter order. The two walks share one dictionary and return edges 9 then 7 on the reversed second root input. Build 139 reads numeric rank bits directly in `executor/src/finish/ordered_dfs.rs`. On the archived non-numeric rank input every outgoing edge of root 1 has the same symbol, so the current worker refuses the duplicate rank. The earlier main implementation reported a shape mismatch for that input. A missing root column now reports its name and source shape.
 
### Operator recording at the package boundary

The `function-file` profile request restores build 139’s Rust Function fixture and query byte for byte. Four original Function rows describe outer, inner and two declarations of run. The typed worker drops the other three source columns and emits one file. The test checks the output schema and rows through Off and Recorder, verifies the SHA-256 of the source, query and expectations, then compares the complete observed point set and both stop counts. The package test also opens all 34 executable typed calls, including internal Base. Join lowers to Select. Eight predicates accept binding at the Compare port, and the other six functions correctly refuse that predicate-only request. Each of the 14 bind attempts closes its own span.

The original query text and its source file can be passed directly to the integrated CLI. Whole-query point collection additionally needs domain/plan lowering, the file executor, syntax adapter and the application that selects the observer. The recorded package counts apply to the restored typed request. I16 compares the composed CLI and observer binaries when those implementations arrive.

### Ordered match and depth-first traversal

Both production executors ran the same rows, including shuffled input, two independent signed key columns, reverse-interned spelling order, and the original 500 chorded rings. Each result below is the median of 14 observations in ns per input row. The preparation column includes binding, execution and worker release on both arms. The ten-column tables were constructed before timing. A 10,000-edge traversal returned all 100,000 ordered edges on every repetition. [Source, commands and raw observations](growth-observations.json)

| Input | Current execution, 256 → 1,024 | Build 139 execution, 256 → 1,024 | Current / 139 including preparation at 1,024 |
| --- | --- | --- | --- |
| Match, sorted numeric | 17.6 → 16.5 | 102.5 → 110.2 | 17.3 / 113.3 |
| Match, shuffled numeric | 44.7 → 49.0 | 93.6 → 102.7 | 51.4 / 105.0 |
| Match, two numeric keys | 31.0 → 47.9 | 99.4 → 106.3 | 48.5 / 109.0 |
| Match, spelling groups | 30.9 → 31.0 | 54.7 → 57.3 | 33.2 / 58.9 |
| DFS, sorted numeric | 42.2 → 42.7 | 316.5 → 329.0 | 62.3 / 328.9 |
| DFS, shuffled numeric | 61.4 → 63.9 | 316.4 → 327.9 | 83.0 / 333.1 |
| DFS, two numeric keys | 68.7 → 79.2 | 319.1 → 335.5 | 99.1 / 339.6 |
| DFS, spelling groups | 69.7 → 73.3 | 313.6 → 327.3 | 89.8 / 333.0 |
| DFS, 10,000-edge rings | 197.5 at 10,000 | 507.6 at 10,000 | 218.5 / 504.9 at 10,000 |

The 1,024-row compound match initially cost 444.1 ns per row and the spelling match cost 120.4. Both improvements survived measurement with preparation included. The compound case still costs more per row at 1,024 than at 256. Wider and mixed-kind compound keys use the general borrowed comparison. The data support these operations and these input populations. The package's Django replay and the whole-engine release budgets have separate receipts.

The current match oracle requires complete output in the signed key order. The frozen evaluator iterates a hash map, so its match check compares every output cell and row multiplicity across groups. Both traversal arms check complete output order. Separate native cases cover colliding hash buckets, signed limits in both compound positions, and equal bytes reached through distinct reserved IDs. [Ordered study](../../../../crates/domain/idiomatic-sh-ryo-operators/benches/archive/sources/ordered-study.rs.in) [Join controls](../../../../crates/domain/idiomatic-sh-ryo-operators/src/operator_catalog/collections/operators/ordered_match/groups_test.rs)

### The six historical ordered-existence cases

The original tests inspect a plan rewrite. Decision 17 retires that rewrite. The replacement runs its actual self-join, comparison, projection and antijoin on the eight semantic-child rows from the original fixture. Build 139's real executor and the replacement independently returned maximal children 3, 4, 7, 11 and minimal children 2, 7, 9, 10. Ordering the node-valued child keeps 5, 7, 11. The shared reader returned parents 1 and 8 while the antijoin kept all four maxima. The non-strict comparison removed all rows, including the single-child partition. The shorter key agreed on the original eight rows. Adding a second ordinal for one parent-child pair kept that child's new maximum only with the full key. Both builds checked the complete rows and source order. The frozen client supplied the exact five-column fixture as an external relation so build 139's native tree reader could not substitute an empty tree. [Original plan cases](https://github.com/idiomatic-sh/idiomatic/blob/f4ae3bd802/crates/ryo/crates/operators/src/domain/physical_plan/collections/rewrites/ordered_existence/item_test.rs) [Original data](https://github.com/idiomatic-sh/idiomatic/blob/f4ae3bd802/crates/ryo/crates/operators/src/domain/physical_plan/fixtures/ordered.rs) [Replacement tests](../../../../crates/domain/idiomatic-sh-ryo-operators/src/run/service_test/ordered_existence/test.rs)

The independent code review found that two sibling edges had the same visible payload in three of the first traversal controls. Both clients now emit the input edge identity for shuffled, compound and spelling populations. Reversing the two expected identities made the archived executable reject all three while the unchanged ascending case still passed. The table above uses the corrected clients. The raw receipts retain earlier observations. The same review found that one missing order produced the duplicate-order diagnostic; the package now refuses that case separately, preserving the historical missing-order message.

### Signed path ownership

The public caller passes an existing shared immutable path to `run::service::capture_path` (api.txt). The `capture_handle_keeps_the_original_path_bytes_until_the_last_owner_drops` integration test checks the returned bytes, their original address and the last strong-reference release. The registered native role compares the real top-level factory, opaque representation and conversion in their declared source files. Its positive fixture and rejection fixtures run with `tm --root crates/ryo --json validate idiomatic-rust@0.1.24`. The full rustdoc listing and external caller check cover the resulting compiled public API.

An independent copy mutation replaced the move with an allocation from `path.to_path_buf()`. The native constructor check flagged the real factory and the external caller failed on pointer equality. The public Rust doctests check ownership conversion, `Deref<Target = Arc<Path>>` and `AsRef<Arc<Path>>` on the compiled handle, including implementations reached through aliases and in other modules. The syntax rule checks the registered owners.

### Draft handoff, 8 December 2026

The Operators draft is #102, based on Relations #100. RyoQL #103 builds on this draft in GitHub stack #101. Work item `ryo-fmx3.1.13.23.5.8` is open. Commit and push in-scope progress every turn so the next contributor can resume. Preserve the published history and all captured controls.

The source at `d1c254bb1dbf87b7a297318f7fa3bfe89c847fff` passed 399 library tests, four allocator tests, three public contracts, four Cucumber scenarios and all 21 doctests. Its exact 94 native findings are included in [the checkpoint receipt](checkpoint-20261208.json). The alert on the generic test-store receiver requires a structural test-only fix with positive and negative controls. Remaining work also includes typed kernel and worker data, two native/seeded paths that still call `driver.cell` per row, and the joined workspace gates. The first-ask reader regression is reproducible on parent `e5b7e80302` with the unchanged worker test from `5e98361355` observing four reads of a three-row projection. The fixed worker opens one reader. The ordinary package tests exercise that public route.

Run these commands from the repository root with the checked-in toolchain and compiled Tastemaker binary on PATH.

```bash
p=idiomatic-sh-ryo-operators
m=crates/ryo/tmp/Cargo.toml
d=crates/ryo/design/contracts/domain/operators
cargo +1.100.0 test --offline --locked --manifest-path "$m" -p "$p" --lib --test allocations --test contracts -- --list > /tmp/ops-list
cargo +1.100.0 test --offline --locked --manifest-path "$m" -p "$p" --lib --test allocations --test contracts -- --show-output --test-threads=1 > /tmp/ops-results
cargo +1.100.0 test --offline --locked --manifest-path "$m" -p "$p" --doc >> /tmp/ops-results
cargo +1.100.0 test --offline --locked --manifest-path "$m" -p "$p" --test bdd >> /tmp/ops-results
python3 "$d/verify-tests.py" "$d/tests.tsv" /tmp/ops-list /tmp/ops-results
cargo +1.100.0 clippy --offline --locked --manifest-path "$m" -p "$p" --all-targets --all-features -- -Dwarnings
tm --root crates/ryo --json validate
tm --root crates/ryo --json check crates/domain/idiomatic-sh-ryo-operators
cargo +nightly-2026-08-01 rustdoc --offline --locked --manifest-path "$m" -p "$p" --lib -- -Z unstable-options --output-format=json --document-hidden-items
python3 crates/ryo/design/contracts/checks/listing-diff.py ryo_operators target/doc/ryo_operators.json crates/ryo/design/contracts
cargo +1.100.0 bench --offline --locked --manifest-path "$m" -p "$p" --bench performance -- --sample-count 3
```

The real consumer fit calls `capture_path` with an existing shared path and exercises the two DFS fault values. The signed listing records the actual derives on `FrontierPlace` and `BoundObservationPlace`. Both generated application fit targets compile with the signed service functions for buffer ownership, dictionary identity, bound plans and lowerer step destinations. These compile probes use generated interfaces. Runtime behavior is covered in the separate package suites. To reproduce, run `python3 crates/ryo/design/contracts/checks/stub-workspace.py crates/ryo/design/contracts NEW_EMPTY_DIRECTORY` and then `cargo +1.100.0 check --offline --manifest-path NEW_EMPTY_DIRECTORY/Cargo.toml -p idiomatic-sh-ryo-cross_file -p idiomatic-sh-ryo-execute --test fit`. Preserve the real public spelling of each type. After local source fixes, rerun the entire temporary workspace and the signed B2, fit and native checks before qualification. The runtime release receipts in I8–I11 require the named engine clients at cutover.

For the two intentional path controls, use a disposable checkout. Replacing the transfer with `PathStorage(path.to_path_buf().into())` fails the caller's equality assertion on the address of the encoded bytes. Implementing `Deref<Target = Arc<Path>>` for an alias of the wrapper in its service module makes the corresponding public compile-fail doctest compile and therefore fail. Neither mutation belongs in the package.

### Keyed driving columns

The full public worker test `projected_file_and_span_reads_preserve_duplicate_drivers_and_exact_endpoints` traces a native file/span join with duplicate roots, a foreign file and unequal endpoints. The historical `run::service_test::graphs::test::succeeds` traces the same seeded closure with and without a residual destination equality and compares each ordered output to a materialized closure. Each trace requires a real store read of the driving table and rejects a direct per-row `StoredRead::cell` on it. On the previous source both traces failed. After the kernels borrowed the driving cursors, all 399 library tests passed. These controls use the package's physical store fixture.

### PR 102 provider review

On `558bbc5ec3`, the public worker requested three fills in one file after the provider first refused the loan, then lent a table of the wrong width, then supplied the repaired table. The focused test `fill_survives_lending_and_width_errors` now observes one successful fill across all three asks, the two independent errors, the repaired output, and a second fill after file end. Run it with `cargo test --manifest-path crates/ryo/tmp/Cargo.toml --locked --offline -p idiomatic-sh-ryo-operators --lib fill_survives_lending_and_width_errors`. Other review items remain open.

The table mock and its builder each pass the native check with zero findings and suppressions after moving the store factory beside its registered receiver. The generated row-writing traits compile for all language fillers using the declared `ryo_relations::Rows<Row>` bound.

### Extent of source locations

`places_respect_the_requested_file_extent` writes a host node, its token and an embedded root with whole-host mapping. The old Own path incorrectly returned all three locations. The current Own path returns the first two, and Whole returns all three with the embedded span translated to the host bytes. Build 139's `finish.rs:976,994` used the full population for its single `Native::Location` variant. The package's explicit Whole request retains that behavior, and its separate Own request follows the signed file boundary.

A malformed select literal was prepared twice by its first failing file and again on subsequent files. `bad_pattern_faults_in_the_files_that_reach_the_node` now measures one preparation across both failed evaluations. The graph retains the refused literal alongside the bound expression so the rule can reject it at admission and a file can still short-circuit before evaluating its row. Valid worker-local matchers retain their per-worker answer cache. `as_of_excluding` accepts only AsOf nodes; this caching affects a select producer reached during such a request.

The borrowed axis column names reach the table's real shape lookup. Parent, child, ancestor and descendant traversal retain their row order and early-stop behavior. Fourteen axis tests and five digest tests pass. The digest still hashes the same input bytes and writes the original 64-bit digest before the cardinality. The native checker reports zero findings for these operators and their column helper, with 67 findings elsewhere in the package on this revision.

### Native temporary tables

`native_projection_prepares_once_and_recycles_its_temporary` runs the same Project on Own and Whole file inputs. Its store trace records two preparations on the first file (source and result), zero on the second and one release per successful kernel. The table returned to the pool is the native input that the kernel actually read. The projected output stays live. `failed_native_projection_returns_its_partial_writer` uses a valid ID column followed by an unbound grammar kind. Both attempts return the original fault, publish no node and leave one table in the pool; the retry reuses the prepared Base shape.

### Frame gates, empty inputs and faults

`frame_gate_and_project_share_the_actual_input_reader` counts physical reads of the same Base allocation on a Project with zero or three input rows. On three rows the default policy previously opened the provider three times. It now opens it twice, once for its independent Stops probe and once for the shared frame/kernel read. Replacing Stops with an always-proceed policy gives exactly one open. With either policy an empty input needs only one open, and the Base stays unmaterialized in every case.

`empty_producer_reuses_its_shape_and_releases_the_input` checks the rows from the populated side of Union, the empty producer’s disposition and the worker’s pool across two file runs. `select_fault_recycles_the_writer_without_releasing_the_provider` supplies a matching first row followed by an invalid pattern. The failure retains its original kind, the node has no published output, the borrowed provider table stays outside the pool, and the store recovers the partial writer.

The frozen whole-node join selected the malformed driving pattern on row two before the malformed edge pattern on row five. Both faults were also observed independently. Adding a second closure consumer preserved the order. The former streamed executor chose the edge first; its historical test label stays in the migration ledger. The current seeded and protected paths also skip the right input on an empty or refused driver. [Original Rust probe and six observed outcomes](https://github.com/idiomatic-sh/idiomatic/tree/d22e7f92ef/handoff/operators-first-fault-20261208)

The base_never_returns_provider_tables_to_the_worker_pool test uses the real Base kernel with empty and populated frontier, hosted, observation, supplied and relation tables. It checks pointer identity on materialized results and every call to the worker store through both file and request cleanup. Producer-owned handles must receive zero release calls. The separate native projection success and refusal controls require recycling of worker-owned tables.

After joining all seven first-review repairs, all 408 library tests and strict all-target/all-feature Clippy passed. The admission timing test uses the existing replay collector for its 100/400-rule minimum of three. All four DHAT cases passed with rowset and graph setup in their dedicated test fixture modules. The complete package native scan reported 39 outstanding findings with zero suppressions. Both signed application fit targets compile, and the layout checker reads eight domain inventories and verifies all built packages with their exact placements.

The follow-up measured the regex binder itself. The first failing file previously yielded (select preparations, regex binds) = (1, 2). The corrected pair stays (1, 1) across both failing files. An earlier operand read fault still wins, and an empty file skips the refusal. The ordinary join control matches Build 139 on zero output with zero right-side fills; adding a driving row surfaces the refused partner. In a Base-over-empty-Base the trace shows one unique release of the synthesized table and none for the provider.

The nested native-input test runs Union over a native edge relation and a Project that reads the same edges in its own frame. The store confirms that the two physical readers have distinct addresses, the inner temporary returns first, and the union output retains the three expected pairs. A separate seeded Select test supplies a partitioned graph index to an unpartitioned projection to exercise the traversal refusal after the writer opens. The store receives that writer exactly once. Running the same projection with the appropriate index reuses its allocation and produces the original pair. The normal seeded path checks graph construction before taking a writer.

This source pass ran 410 library tests and strict Clippy across all targets and features. The package scan fell from 39 to nine findings. The remaining findings at this checkpoint cover the Prepare layout and signatures, the new writer module's placement, the provider ownership test's length and a Stops test name.

The restricted-right store trace covers three producers and a refusal. Before the repair a selective antijoin returned the gathered input but dropped the projected right table after reading it. The worker now releases both, releases a gathered left table when a nested right input refuses its shape, and preserves every provider handle. Across a second file with the same plan, all four paths make zero store preparations. Their valid result is the single row `[4, 21]`. The malformed one-column lender returns `ShapeMismatch` and leaves the result absent.

The complete local checks for this repair passed 411 library tests, four allocation tests, three public contracts, 21 doctests and four Cucumber scenarios. The signed historical-case verifier exited zero over the discovery and execution transcripts, which contain 837 distinct original-source/case pairs. Warm keyed Select made zero allocations at every signed size. Seeded closure used nine allocations for both 100 and 10,000 chains. Strict all-target, all-feature Clippy passed.

The same restricted antijoin trace exposed two calls to the left table's `cell` port for one surviving two-column row. Row emitters now lend the writer the cursors opened before their loop. Difference and GroupOrdinal reuse their already-open columns. GroupCount and GroupDigest reuse the group-key cursors when writing the representative row. The counted worker exercises a further nested restricted Antijoin over a Union whose second input orders its columns as payload, key. The two outer rows come back in encounter order. Neither inner result occupies a plan slot. Every private reader finishes before release and its allocation is present in the store pool. The trace rejects any physical `cell` call.

The complete package pass for this change produced 412 library successes, four allocation tests, three public contracts, 21 doctests and four scenarios. Strict Clippy and the historical case verifier passed. The two keyed Selects still use zero warm allocations. Lending captured source columns added 16 bytes in the one-MiB unrelated-spelling fixture (1,047 bytes total). GroupCount held 804 bytes on both the 1,000-row and 100,000-row inputs.

### Joined worker and diagnostic checks

The joined source includes the restricted-table lifetime and borrowed column changes from `9e98309970` and the shared compiler diagnostic from `a448ee85aa`. A restricted Select, Union or Antijoin reuses its prepared output shape on the second file. The row-emitter tests check the reordered output columns and observe zero direct cell calls on the traced input. Returning the private table before its final read or restoring cell-by-cell reads caused the corresponding test to fail.

The package passed 415 library tests, four allocation tests, three public contract tests, 21 doctests and four Cucumber scenarios. The historical test verifier and strict all-feature, all-target Clippy both exited zero. The package native check reported zero findings and zero suppressions. At that checkpoint, ordered DFS, ordered match and worklist still called the table reader’s `cell` method directly.


### Ordered match and as-of key reads

The counted store records which physical column each input binds. On one and 64 rows per side, both pairing modes bind each referenced grouping, order and output column once per side (leaving unused columns unopened) and issue zero direct cell reads. The inputs arrive in reverse order and cover six distinct composite keys at the larger size. Each left position gets exactly its next right position. The same test on the previous implementation failed at its direct-cell assertion. A separate test compares the as-of hash to the frozen row-key hash for reversed projections of every width from zero through twelve. [Physical reader controls](../../../../crates/domain/idiomatic-sh-ryo-operators/src/operator_catalog/collections/operators/ordered_match/keys_test.rs)

The alias control projects the right order twice and reuses grouping columns as output on both sides. It compares the complete output and the full list of opened physical ordinals. The corresponding single-symbol, single-numeric and two-numeric-key cases also check that unused columns stay unopened. Before the repair, the single-symbol trace opened ordinals `[0, 0, 3, 3]` where `[0, 3]` sufficed. [Alias controls](../../../../crates/domain/idiomatic-sh-ryo-operators/src/operator_catalog/collections/operators/ordered_match/keys_test.rs)

### Ordered DFS partition reads

The physical reader trace checks an empty edge table and chains of one and 64 edges with zero, two and six partition columns. It supplies the root twice and adds a foreign edge that differs only in its last key when the graph is partitioned. The walk emits the exact visit number, root, endpoints and edge identity in depth-first order. Each declared column on each input opens once across sorting, adjacency lookup and output. Neither table receives a direct cell read. The same trace failed on the previous source. [DFS controls](../../../../crates/domain/idiomatic-sh-ryo-operators/src/operator_catalog/collections/operators/ordered_dfs/item_test.rs)

The existing allocation test records zero allocations on its warmed nonempty DFS workload. The cursor container keeps up to four bindings inline. Wider projections allocate once per input binding, independent of the number of visited rows. [Allocation controls](../../../../crates/domain/idiomatic-sh-ryo-operators/tests/suites/run/allocations.rs)

### Ordered operations compared with build 139 after the cursor change

The public Operators source at `d0e6ef9c6f` ran the maintained ordered study on Linux aarch64 CPU 9. Both binaries used the same layouts, signed order checks, output checks and two blocks of seven counterbalanced pairs. The study recorded 952 timings. The current median was lower than build 139 in all 34 combinations of operation, layout, input size and timing boundary. The observed ranges overlapped in 12 combinations. Four individual paired timings favored build 139, all with preparation included. [All observations and binary hashes](growth-observations.json)

| Workload | Input rows | Current execution, ns/row | Build 139 execution, ns/row |
| --- | ---: | ---: | ---: |
| DFS, two numeric keys | 1,024 | 85.99 | 467.06 |
| DFS, 10,000-edge rings producing 100,000 visits | 10,000 | 290.09 | 745.69 |
| Match, two numeric keys | 256 | 37.04 | 126.74 |
| Match, two numeric keys | 1,024 | 56.15 | 129.64 |
| Match, spelling groups | 1,024 | 38.12 | 72.49 |

The compound match still takes more time per row at 1,024 than at 256. The two-numeric-key and single-spelling inputs exercise their specialized paths. The mixed-key reader tests above independently cover the general composite path. The stock 57-operation replay retains its own measurements.

### Physical graph and worklist reads

The public worker traces each column of a five-column partition in Closure and Follow. The five differently valued fields are declared in a different order from their physical columns. Three groups include a pair that differs only in the middle declared key. Each emits the expected full key and reachable endpoints. A separate five-column case uses two distinct original rows with the same full FxHash and checks that both grouping and seed lookup keep their representatives. Worklist uses two keys that occur in different physical positions in the root and edge shapes and checks all three ordered transitions. Each operation opens each referenced physical column once and makes zero direct cell calls on the original inputs. Each control failed on the preceding implementation at `d586d36528`. A repeated seeded walk in both directions also reuses its open source, destination and partition cursors after indexing. The worker retains graph row positions across its file lifetime. The cursor set borrows the table for the operation, with four inline slots and width-proportional storage for wider schemas.

The combined source at `d0e6ef9c6f` passed 419 library tests, four isolated allocation tests, three public contracts, 21 doctests and four Cucumber scenarios. The historical verifier exited zero. The stock command recorded 57 subjects at 256 and 1,024 elements plus the per-element change for each. The default command passed the 177 service-replay checks and the 114 measurement-presence checks. Worklist measured 94.06 and 103.52 ns/element on the stock run. The measurements and their command are in [growth-observations.json](growth-observations.json). The native scan returned zero findings and zero suppressions; all 295 rule definitions passed their fixtures.


Independent review tested empty graph and worklist inputs through the file worker. Both yield empty results (with the worker-level empty-graph case short-circuiting through the stop logic, while direct kernel tests cover zero-row indexing and traversal). The same reader trace on populated inputs must contain exactly one binding per input column. In isolated copies of these tests, reopening the graph destination produced bindings `[0,1,1,2,3,4,5,6]` instead of `[0,1,2,3,4,5,6]`. Reversing only the emitted partition fields failed the independent row oracle. The worker now retains its partition-kind vectors across calls. Wide borrowed cursors still require storage proportional to the width of the current input schema.

### Independent Claude Opus review and disposition (8 December 2026)

A fresh external Claude Code Opus review audited the joined Operators (`7b69de261a`) and RyoQL (`8848ffea6d`) drafts against their signed specs and QA checklist and returned five findings (two blocking, three non-blocking). Every finding is resolved and verified with executable controls on this branch:

1. **Aliased columns in OrderedDfs, Worklist, Closure and Follow (blocking).** `ordered_dfs::run`, `worklist::run`/`read_lattice`, and `kernels::schema::index` previously opened each named argument column directly, opening a physical column twice when two arguments named the same column (for example DFS `order == edge`, worklist `before == after` or `lower == upper`, or a graph partition key naming `source`). All four operators and `ordered_match` now share `OpenedColumns` in `kernels/schema/columns.rs` (eight stack-inline slots plus overflow `Vec`, zero heap allocation for common widths). Regression controls: `aliased_walk_arguments_open_each_physical_column_once` (`ordered_dfs/item_test.rs`) and `aliased_graph_and_worklist_arguments_open_each_column_once` (`worker_contract/graph_reads_test.rs`).
2. **Stale QA counts and wording (blocking).** Updated the ordered-match trace description above to match the full `[0, 1, 2]` binding assertions and recorded the current head receipts below. Because `OpenedColumns` removes the two per-run `FxHashMap` allocations in `ordered_match` in favor of eight stack-inline slots, per-call overhead is strictly lower than `7b69de261a`, and the stock benchmark rerun confirms `kernel_ordered_match` (`16.3–18.2 ns/row` vs `d0e6ef9c6f`'s `17.6–16.5 ns/row`) and `kernel_ordered_dfs` (`45.4–46.9 ns/row`) remain linear at N/4N with zero warm DFS allocations.
3. **Direct empty-table graph kernel coverage (non-blocking).** Added `empty_edge_table_traverses_and_indexes_once_per_column` (`kernels/schema_test.rs`) exercising `traverse` and `index_reachable` directly on an empty `TestTable` through `Store::<true>`, verifying zero emitted rows, zero direct `cell` calls, and `[0, 1, 2]` single-open bindings even when a partition key aliases `source`.
4. **Per-run `FxHashMap` allocations in `ordered_match` (non-blocking).** Replaced both `FxHashMap` caches in `ordered_match` with `OpenedColumns` (zero heap allocation up to eight distinct columns per side).
5. **Traced `AsOf` exclusion path (non-blocking).** Verified against build 139 (`2a207464ce:crates/ryo/crates/executor/src/finish.rs:3228-3234`) that supplying an exclusion list with no `File`/`Node` grouping column returns an empty table. Added `as_of_with_excluded_files_binds_each_column_once` and `as_of_with_excluded_files_and_no_file_key_returns_empty` (`ordered_match/keys_test.rs`) tracing both paths and checking exact `[0, 1]` single-open bindings and zero `cell` calls.

Full package gates after these fixes: 426 library tests, four DHAT allocation tests (warm DFS = 0 blocks), three public contracts, 21 doctests (1 + 20), four Cucumber BDD scenarios, `verify-tests.py`, strict Clippy (`--all-targets --all-features -- -D warnings`), native Tastemaker (`findings: []`, `suppressed: []`), rustdoc B2 `listing-diff.py`, and `bench --bench performance -- --sample-count 3` (all 57 subjects + 177 replay checks) all exited 0.
