//! Public client contracts for unified single-language and multi-language query compilation and execution.

use super::errors::Error;
use super::types::{Files, Report, Rule, Settings, StreamItem};

/// Static set of caller-selected language providers accepted by [`crate::factory::new`].
///
/// Implemented for single provider references `&P` or owned shared providers `Arc<P>`,
/// heterogeneous pairs built with `ryo::languages![&a, &b, ...]` or
/// `ryo::languages![Arc::new(a), Arc::new(b), ...]`, homogeneous slices `&[P]`,
/// `Vec<&P>`, and `Vec<Arc<P>>`.
pub trait LanguageSet: Send + Sync {
    /// Construct a compiled-query [`Client`] bound to `settings` and this language provider set.
    fn build_client<'a>(self, settings: Settings) -> impl Client + 'a
    where
        Self: 'a;
}

/// Compile typed query rules against the registered language providers.
pub trait Client: Send + Sync {
    /// Owned compiled query program produced by [`Self::compile`].
    type Program: Program + Send + Sync;

    /// Validate, lower, verify, and compile `rules` into an owned runnable [`Self::Program`].
    ///
    /// # Errors
    /// Returns [`Error::InvalidSpec`] or [`Error::Compile`] on empty/blank/duplicate rules or lowering/builder faults.
    fn compile(&self, rules: Vec<Rule>) -> Result<Self::Program, Error>;
}

/// Compiled executable query program ready to evaluate one or more file batches.
pub trait Program: Send + Sync {
    /// Validate `files`, evaluate against in-memory or lazily loaded disk files, and return the batch report.
    ///
    /// Results in [`Report::results`] are emitted in engine publication order with zero profiling overhead.
    ///
    /// # Errors
    /// Returns [`Error`] when the input batch is empty, any path is blank/invalid/duplicate, or evaluation fails.
    fn query(&self, files: Files) -> Result<Report, Error>;

    /// Open a pull stream yielding finalized [`StreamItem::Result`]s in engine publication order
    /// followed by one terminal [`StreamItem::Done`] carrying [`super::types::StreamReport`].
    ///
    /// Single-file queries execute and stream in bounded windows (each window holds up to 32 files
    /// and 16 MiB of estimated source bytes, or a single file when an individual file alone exceeds
    /// 16 MiB); cross-file Stage-2 queries stream Stage-1 hits in bounded windows and materialize
    /// Stage-2 relation tables and compare hits after Stage-1 completes. Dropping the returned
    /// iterator early cancels remaining windows cleanly without committing a partial cache.
    ///
    /// # Errors
    /// Returns [`Error`] when the input batch is empty, any path is blank/invalid/duplicate, or setup fails.
    fn query_stream(
        &self,
        files: Files,
    ) -> Result<impl Iterator<Item = Result<StreamItem, Error>> + '_, Error>;

    /// Evaluate `files` with Stage-1 execution profile counters enabled (`nodes_visited`, `anchor_dispatches`).
    ///
    /// # Errors
    /// Returns [`Error`] when the input batch is empty, any path is blank/invalid/duplicate, or evaluation fails.
    #[cfg(feature = "instrumentation")]
    fn query_profiled(&self, files: Files) -> Result<Report, Error>;

    /// Open a pull stream yielding finalized [`StreamItem::Result`]s with Stage-1 execution
    /// profile counters enabled (`nodes_visited`, `anchor_dispatches`), followed by one terminal
    /// [`StreamItem::Done`] carrying [`super::types::StreamReport`].
    ///
    /// Single-file queries execute and stream in bounded windows (each window holds up to 32 files
    /// and 16 MiB of estimated source bytes, or a single file when an individual file alone exceeds
    /// 16 MiB); cross-file Stage-2 queries stream Stage-1 hits in bounded windows and materialize
    /// Stage-2 relation tables and compare hits after Stage-1 completes. Dropping the returned
    /// iterator early cancels remaining windows cleanly without committing a partial cache.
    ///
    /// # Errors
    /// Returns [`Error`] when the input batch is empty, any path is blank/invalid/duplicate, or setup fails.
    #[cfg(feature = "instrumentation")]
    fn query_stream_profiled(
        &self,
        files: Files,
    ) -> Result<impl Iterator<Item = Result<StreamItem, Error>> + '_, Error>;
}
