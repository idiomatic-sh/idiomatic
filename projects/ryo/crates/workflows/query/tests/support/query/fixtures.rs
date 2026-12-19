//! Select the graph for a captured inbound query before starting the sample clock.
use ryo_replay::ReplayError;

/// Each scenario owns exactly the callers it needs.
pub(crate) enum QueryScenario<Pass, Pair> {
    /// Reuse the on-disk cache with an independent caller.
    WarmCache(Pair),
    /// Re-query after changing a source file.
    EditInvalidation(Pair),
    /// Observe both rejected slots in one batch.
    Refusal(Pass),
    /// Apply path globs to the cross-file query.
    CrossFileGlobs(Pass),
}

impl<Pass, Pair> QueryScenario<Pass, Pair> {
    /// Refuse unrecognized input before invoking either constructor.
    pub(crate) fn prepare(
        mode: &str,
        pass: impl FnOnce(&'static str) -> Pass,
        pair: impl FnOnce(&'static str) -> Pair,
    ) -> Result<Self, ReplayError> {
        match mode {
            "warm_cache" => Ok(Self::WarmCache(pair("replay-warm"))),
            "edit_invalidation" => Ok(Self::EditInvalidation(pair("replay-edit"))),
            "refusal" => Ok(Self::Refusal(pass("replay-refusal"))),
            "cross_file_globs" => Ok(Self::CrossFileGlobs(pass("replay-cross"))),
            _ => Err(ReplayError::new(format!(
                "unknown query replay mode {mode:?}"
            ))),
        }
    }
}
