//! Compose the module context filesystem boundary.
use crate::domain::module_context::interface::ModuleContext;

/// Package marker lookup with explicit repository isolation.
pub(crate) fn filesystem<I, M>(
    context: M,
    instruments: I,
) -> impl super::interface::ModuleContextOutboundPort
where
    I: ryo_language::Instruments,
    M: ModuleContext + Send + Sync,
{
    super::adapters::filesystem::adapter::ModuleContextFilesystemAdapter {
        context,
        instruments,
    }
}
