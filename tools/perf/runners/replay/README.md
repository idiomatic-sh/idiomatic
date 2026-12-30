# Ryo benchmark runner

A package benchmark implements `ReplayCase<I: Instruments>` and registers each case with `Suite`. The runner verifies
the pinned manifest and payloads, restores fresh state before every sample, times the production operation, and checks
its independent answer and point counts. Its report contains monotonic wall time and current-thread CPU time.
Production packages use this tool through a development dependency.

For a factory that returns an opaque service, implement `ReplayCase<RecordingKit, S>` on the case with
`S` bounded by the service port. Register it once with `suite.run_corpus_matrix_with::<Case, _>(&dir, factory::new)`
or `suite.run_with::<Case, _>(&manifest, factory::new)`. A closure can bind additional dependencies.
Return an owned service and use the supplied recorder. The runner calls the factory before each sample
and again for the wrong-answer audit. Only the operation contributes to the measured interval.
A disconnected service fails when the runner checks its required points. Cases that take the recorder
directly keep their existing registration.

To time one private component through its public workflow, inject `kit.at_point("reader.read")`.
For a batch, inject `kit.at_batch_point("reader.read")` at the same edge and declare the selected
point for the operation in the capture. The batch must have at least two calls.

```toml
[operations]
"reader.batch" = 8

[components]
"reader.batch" = "src/reader/service.rs"

[batch_clocks]
"reader.batch" = "reader.read"

[[points]]
operation = "reader.batch"
point = "reader.read"
calls = 8
counts = {}
```

Keep the input digests and independent output checks in the same manifest. The runner adds the
inclusive wall and thread CPU times of the eight disjoint calls. Work outside them is excluded.
The suite rejects missing, extra and overlapping calls, the wrong source or a different point.
CI requires both clock and count receipts and checks both reported durations against the point.
One kit selects one point for its lifetime. Create a new kit to measure a different component.

The tool owns the Django span used to verify the Ryo adapter. Table and symbols own their own production workload
fixtures. During preparation, the case binds the suite’s recorder to an `IndexSpan` and verifies the audit against the captured point. The timed workload binds `Off` at construction. Each dispatch takes only the captured input.
Run the span verification from the repository root:

```sh
cargo bench --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-replay \
    --bench instrumentation -- --samples 3
```

The SHA-256 of the original Django span payload is
`61561006f7a55c4cb9b9f901f5724e610a036012f5c1b59eb4dbf415aa6764ea`. The point came from a candidate table replay
at engine revision `9ef7ff37`. Its row counts are independently cross-checked against the frozen row-key workload from
the earlier reference image, identified in the manifest by `table_capture_sha256`. The timed Off operation can be optimized
away, so its reported interval includes the sampler's own cost. Table's crate-local workload measures the index construction.
A manifest's point may declare `outcomes = { name = count }`; an omitted outcome map expects none.

## Verify provider wiring

Create a `ryo_replay::PointProbe` with the full worker point name. Inject `probe.worker()` into the worker and
`probe.storage()` into its backing store. Wrap each operation in `probe.verify_once(|| ...)` and check its returned
output separately. Each invocation clears both recordings and requires one call to that point on the worker and
none on storage. Other points may run as long as all spans finish.

For a keyed read, keep the probe on the reader’s `.fill` point. Pass `KeySlot::new(ordinal, count)?` to
`probe.verify_keyed_once(slot, || ...)`, using the one-based position in the reader’s declared keys and their
total count. Only the worker may emit the paired `.fill_key` point, exactly once with both counters.
A whole fill on either recorder fails the check.

## Challenge the verifier

Run `cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-replay --bin ryo-replay -- audit` from the repository root. Use
`--package idiomatic-sh-ryo-ryoql --case ryoql.pattern` for a focused run.

Each operation and capture must first pass every declared comparison and point check.
The runner then restores the inputs, runs production code again and changes one decoded
reference value outside the timed path. The verifier must repeat the same checks and
reject the change in at least one of them. Changing a row can leave its count intact.
A passing audit demonstrates one rejected wrong answer per capture. It cannot establish
the provenance of the reference or sensitivity to every wrong field.

## Read a result

Each `CHECK` line contains five tab-separated fields. Read the status, operation, requirement and details after `CHECK`. A named oracle compares one property of the result with an independent expectation. The sample number identifies the replay to reproduce. For example, the symbols replay reports two distinct checks:

```text
CHECK	PASS	symbols.intern	oracle.assigned-ids	sample=1 matched
CHECK	PASS	symbols.intern	oracle.spelling-roundtrip	sample=1 matched
```

If the IDs differ, the suite still checks the spellings, runs later selected cases and returns a failing exit status. Existing timing, operation and point records remain available in the same stream. Use `--case <operation> --samples 1` for a focused replay.

The ordinary N/4N growth run reports whether it collected each size. Paired qualification compares each subject with the reference at N and 4N, checks the growth ratio when 4N is also slower, and checks the candidate’s absolute scaling target. A confirmed miss or inconclusive absolute target blocks qualification. The detail field distinguishes those outcomes. Table and symbols select a 2% inclusive limit on the candidate’s time per element at 4N versus N. Each operation must meet it in all 14 comparisons. Other callers of the default comparator retain the 0% limit.

The locked Linux comparison records the original reference input batch at each size, then keeps that many prepared inputs resident on both arms. One stock Divan process per source and pair runs 31 groups, alternating the order of N and 4N. Repetitions within each group run sequentially. A seven-sample pilot on both arms sets the same repetition count for both sizes, aiming for 100 µs of timed work with an estimated 16 ms cap per group. The comparator uses the median of the 31 group means. Each group runs the original registration, including its ordinary preparation and page faults.

Both arms use the same randomly selected stack position immediately above the Divan invocation for each pair. The worker checks the physical marker and records it in the output. Native raw tables, input schedules, worker diagnostics and both source revisions are retained. The ordinary package run still prints the ungrouped collected costs.

### Byte-exact literal files

When a literal source or expected answer needs a `.capture` storage suffix, declare its original name in the same
`[[files]]` entry. For example, an entry with `path = "src/input.ts.capture"` can declare
`literal_path = "src/input.ts"`. Replay opens the stored path and verifies the raw manifest digest. CI compares
the logical path, file roles, SHA-256, format and operation count. A native capture keeps its complete filename
unless the manifest explicitly identifies it as a stored literal. A mismatched suffix or duplicate logical path
fails inventory before measurement.
