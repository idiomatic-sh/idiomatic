# Ryo benchmark runner

A package benchmark implements `ReplayCase<I: Instruments>` and registers each case with `Suite`. The runner verifies
the pinned manifest and payloads, restores fresh state before every sample, times the production operation, and checks
its independent answer and point counts. Its report contains monotonic wall time and current-thread CPU time.
Production packages use this tool through a development dependency.

The tool owns the Django span used to verify the Ryo adapter. Table and symbols own their own production workload
fixtures. During preparation, the case binds the suite’s recorder to an `IndexSpan` and verifies the audit against the captured point. The timed workload binds `Off` at construction. Each dispatch takes only the captured input.
Run the span verification from the repository root:

```sh
cargo bench --locked --manifest-path crates/ryo/tmp/Cargo.toml -p idiomatic-sh-ryo-replay \
    --bench instrumentation -- --samples 3
```

The SHA-256 of the original Django span payload is
`61561006f7a55c4cb9b9f901f5724e610a036012f5c1b59eb4dbf415aa6764ea`. The point came from a candidate table replay
at engine revision `9ef7ff37`. Its row counts are independently cross-checked against the frozen row-key workload from
the earlier reference image, identified in the manifest by `table_capture_sha256`. The timed Off operation can be optimized
away, so its reported interval includes the sampler's own cost. Table's crate-local workload measures the index construction.
A manifest's point may declare `outcomes = { name = count }`; an omitted outcome map expects none.

## Read a result

Each `CHECK` line contains five tab-separated fields. Read the status, operation, requirement and details after `CHECK`. A named oracle compares one property of the result with an independent expectation. The sample number identifies the replay to reproduce. For example, the symbols replay reports two distinct checks:

```text
CHECK	PASS	symbols.intern	oracle.assigned-ids	sample=1 matched
CHECK	PASS	symbols.intern	oracle.spelling-roundtrip	sample=1 matched
```

If the IDs differ, the suite still checks the spellings, runs later selected cases and returns a failing exit status. Existing timing, operation and point records remain available in the same stream. Use `--case <operation> --samples 1` for a focused replay.

The ordinary N/4N growth run reports whether it collected each size. Paired qualification compares each subject with the reference at N and 4N, checks the growth ratio when 4N is also slower, and checks the candidate’s absolute scaling target. A confirmed miss or inconclusive absolute target blocks qualification. The detail field distinguishes those outcomes. Table and symbols select a 2% inclusive limit on the candidate’s time per element at 4N versus N. Each operation must meet it in all 14 comparisons. Other callers of the default comparator retain the 0% limit. See the [package qualification rules](../../../../crates/ryo/design/contracts/profiling.md#92-where-the-numbers-come-out).

The locked Linux comparison records the original reference input batch at each size, then keeps that many prepared inputs resident on both arms. One stock Divan process per source and pair runs 31 groups, alternating the order of N and 4N. Repetitions within each group run sequentially. A seven-sample pilot on both arms sets the same repetition count for both sizes, aiming for 100 µs of timed work with an estimated 16 ms cap per group. The comparator uses the median of the 31 group means. Each group runs the original registration, including its ordinary preparation and page faults.

Both arms use the same randomly selected stack position immediately above the Divan invocation for each pair. The worker checks the physical marker and records it in the output. Native raw tables, input schedules, worker diagnostics and both source revisions are retained. The ordinary package run still prints the ungrouped collected costs.

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../../../crates/ryo/design/contracts/PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Tastemaker placements](../../../../crates/ryo/design/contracts/tm-entries.md#55-package-placements)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../../../crates/ryo/design/contracts/profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../../../crates/ryo/design/contracts/BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../../../crates/ryo/design/contracts/BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](../../../../crates/ryo/design/contracts/QA-DOCS.md#current-review-evidence)

[How to record this review](../../../../crates/ryo/design/contracts/REVIEW-CHECKLIST.md#accepted-feedback-review).
