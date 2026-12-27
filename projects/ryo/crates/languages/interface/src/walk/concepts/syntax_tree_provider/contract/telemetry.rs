//! Safe telemetry probe types and static observer wiring for the provider contract harness.

/// Number of consecutive `large -> tiny` reuse cycles executed on the same `Storage`.
pub(super) const STORAGE_REUSE_CYCLES: usize = 3_usize;

/// Snapshot of observable lazy-pass counters and retained storage capacity for one provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StorageTelemetry {
    /// Retained heap bytes (or capacity units) currently held inside `P::Storage`.
    pub retained_bytes: usize,
    /// Cumulative count of lazy secondary pass executions (tokens, comments, facts, scopes).
    pub lazy_pass_calls: usize,
}

/// Safe read-only observer verifying structural laziness and bounded `Storage` retention.
pub trait ProviderTelemetryProbe<Storage> {
    /// Sample current retained storage capacity and cumulative lazy-pass executions.
    fn sample(&self, storage: &Storage) -> StorageTelemetry;

    /// Upper bound on retained storage capacity after completing a tiny file post-large reuse.
    fn max_retained_after_tiny(&self) -> usize;
}

/// Internal static observer unifying probed and non-probed contract execution without mode flags.
pub(super) trait TelemetryObserver<Storage> {
    /// Snapshot token carried between phases.
    type Mark: Copy;

    /// Capture the current observation mark before a phase runs.
    fn mark(&self, storage: &Storage) -> Self::Mark;

    /// Assert no lazy secondary passes ran since `before` during `phase`.
    fn assert_dormant(&self, identity: &str, phase: &str, before: Self::Mark, storage: &Storage);

    /// Assert at least one lazy secondary pass executed on demand since `before`.
    fn assert_materialized(&self, identity: &str, before: Self::Mark, storage: &Storage);

    /// Observe retained capacity after completing a tiny walk in cycle `cycle`.
    fn sample_tiny_retained(&self, identity: &str, cycle: usize, storage: &Storage) -> usize;

    /// Assert retained capacity across all `STORAGE_REUSE_CYCLES` did not grow monotonically.
    fn assert_retained_non_monotonic(
        &self,
        identity: &str,
        retained: [usize; STORAGE_REUSE_CYCLES],
    );
}

/// Zero-sized observer used by [`super::check_provider_invariants`] when no external probe is supplied.
pub(super) struct StructuralOnly;

impl<Storage> TelemetryObserver<Storage> for StructuralOnly {
    type Mark = ();

    fn mark(&self, _: &Storage) {}

    fn assert_dormant(&self, _: &str, _: &str, (): (), _: &Storage) {}

    fn assert_materialized(&self, _: &str, (): (), _: &Storage) {}

    fn sample_tiny_retained(&self, _: &str, _: usize, _: &Storage) -> usize {
        0_usize
    }

    fn assert_retained_non_monotonic(&self, _: &str, _: [usize; STORAGE_REUSE_CYCLES]) {}
}

/// Active observer enforcing exact lazy-pass dormancy and retained-capacity bounds via `T`.
pub(super) struct ProbedObserver<'a, T>(pub(super) &'a T);

impl<Storage, T: ProviderTelemetryProbe<Storage>> TelemetryObserver<Storage>
    for ProbedObserver<'_, T>
{
    type Mark = StorageTelemetry;

    fn mark(&self, storage: &Storage) -> StorageTelemetry {
        self.0.sample(storage)
    }

    fn assert_dormant(
        &self,
        identity: &str,
        phase: &str,
        before: StorageTelemetry,
        storage: &Storage,
    ) {
        let after = self.0.sample(storage);
        assert_eq!(
            after.lazy_pass_calls, before.lazy_pass_calls,
            "provider {identity} eagerly triggered lazy passes during {phase} \
             (before={}, after={})",
            before.lazy_pass_calls, after.lazy_pass_calls
        );
    }

    fn assert_materialized(&self, identity: &str, before: StorageTelemetry, storage: &Storage) {
        let after = self.0.sample(storage);
        assert!(
            after.lazy_pass_calls > before.lazy_pass_calls,
            "provider {identity} reported zero lazy pass executions during full on-demand walk \
             (before={}, after={})",
            before.lazy_pass_calls,
            after.lazy_pass_calls
        );
    }

    fn sample_tiny_retained(&self, identity: &str, cycle: usize, storage: &Storage) -> usize {
        let retained = self.0.sample(storage).retained_bytes;
        let limit = self.0.max_retained_after_tiny();
        assert!(
            retained <= limit,
            "provider {identity} retained {retained} bytes after large->tiny cycle {cycle}, \
             exceeding cap {limit}"
        );
        retained
    }

    fn assert_retained_non_monotonic(
        &self,
        identity: &str,
        retained: [usize; STORAGE_REUSE_CYCLES],
    ) {
        let [r0, r1, r2] = retained;
        let monotonic_growth = r0 < r1 && r1 < r2;
        assert!(
            !monotonic_growth && r2 <= r0.max(r1),
            "provider {identity} retained storage grew across large->tiny cycles: {retained:?}"
        );
    }
}
