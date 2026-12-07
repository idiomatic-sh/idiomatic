# Measurement ownership

The [tooling ownership decision](../../tooling-ownership.md) assigns the interface and default Off implementation
to the standalone package. The [profiling contract](../../profiling.md) specifies how Ryo supplies its own
measurement units and binds the selected instrument to observing services. The [original domain
design](../../../snapshots/pre-tooling/domain/measure/spec.md) preserves the former proposal.

## QA checklist

- [ ] QA1–QA2 Trace callers, data ownership, operation inputs and injected capabilities.
- [ ] QA3–QA4 Check required inputs, meaningful absence, directory roles and public contracts.
- [ ] QA5–QA6 Prove isolated correctness, real replay, allocation costs and whole-program observation.
- [ ] QA7–QA8 Run this stage’s gates and record review feedback, regression evidence and disposition.

Apply the [accepted feedback rubric](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
Record this decision’s follow-up evidence in the [QA record](../../QA-DOCS.md#current-review-evidence).
