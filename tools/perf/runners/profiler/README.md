# Ryo profiler

At the composition root, bind the recorder supplied by `ryo_profiler::profile` when constructing each instrumented workload. Workers can share the constructed workload. The returned profile keeps
the application's original result and the recorder's per-thread inventory of completed spans, named counts and outcomes.
The monotonic wall interval includes joined workers. Thread CPU covers the caller of `profile`.

The first executable input is the captured instrumentation call from Django's table index build. Its application return
value is Rust unit. The profiler invokes the Off adapter and the recording adapter with the same decoded input, checks
the recorded point against the independent manifest, and prints one completed call with 1,043 rows in and 1,043 out.
Run from the repository root:

```sh
cargo run --locked --manifest-path crates/ryo/tmp/Cargo.toml -p idiomatic-sh-ryo-profiler -- \
    tools/perf/runners/replay/tests/fixtures/instruments/django-index-build
```

This fixture measures the instrumentation call. Table's own PR exercises the actual index construction. The linked
engine provides the full-program profiling gate. Heap, hardware events, syscalls and process-resource measurements
are unavailable in this fixture. Its wall and CPU readings are observations, with no latency budget attached.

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
