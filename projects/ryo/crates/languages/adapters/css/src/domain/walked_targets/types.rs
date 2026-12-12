//! CSS target row writer bound to the requesting worker.

/// File-wide target operations share one borrowed kit.
#[derive(Debug)]
pub(crate) struct TargetWriter<'i, I> {
    /// Instruments selected when linking the provider.
    pub(crate) instruments: &'i I,
}
