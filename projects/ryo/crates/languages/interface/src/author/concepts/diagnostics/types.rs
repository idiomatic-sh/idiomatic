//! Retained diagnostic columns and syntax-completeness classification.

use core::marker::PhantomData;
use instrumentation::{CountAmount, Instruments};
use ryo_table::table::types::Offset;
use ryo_tree::tree_read::types::{DiagnosticCode, DiagnosticPhase, TreeImpact};

/// Timing starts on the first diagnostic in the batch.
#[derive(Debug, Default)]
pub(super) enum BatchTiming<S> {
    /// No diagnostic seen.
    #[default]
    Idle,
    /// Start mark for this batch.
    Running(S),
}

/// Measures one non-empty diagnostic row batch on the thread that opened it.
#[derive(Debug)]
pub(super) struct DiagnosticBatch<'a, I: Instruments> {
    /// Observes this worker's nonempty batch.
    pub(super) instruments: &'a I,
    /// Filled by the first pull, then consumed on close.
    pub(super) start: BatchTiming<I::Start>,
    /// Rows already returned to the consumer.
    pub(super) emitted: CountAmount,
    /// Always close the span on its opening thread.
    pub(super) thread_bound: PhantomData<*const ()>,
}

/// Concatenated UTF-8 buffer storing retained diagnostic messages.
#[derive(Debug, Default)]
pub(crate) struct DiagnosticBuffer(pub String);

/// Columnar parser diagnostics retained across files in `Elements`.
#[derive(Debug, Default)]
pub(crate) struct Diagnostics {
    /// Concatenated UTF-8 diagnostic messages.
    pub text: DiagnosticBuffer,
    /// Starting byte offset of each message in `text`.
    pub from: Vec<Offset>,
    /// Exclusive ending byte offset of each message in `text`.
    pub to: Vec<Offset>,
    /// Starting source byte offset of each diagnostic.
    pub start: Vec<Offset>,
    /// Exclusive ending source byte offset of each diagnostic.
    pub end: Vec<Offset>,
    /// Stable provider code of each diagnostic.
    pub code: Vec<DiagnosticCode>,
    /// Producer stage of each diagnostic.
    pub phase: Vec<DiagnosticPhase>,
    /// Tree impact of each diagnostic.
    pub impact: Vec<TreeImpact>,
}
