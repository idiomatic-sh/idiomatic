//! Compose the module context filesystem boundary.
use crate::domain::module_context::{interface::ModuleContext as _, service::ModuleContextService};

/// Package marker lookup with explicit repository isolation.
pub(crate) fn filesystem<I>(instruments: I) -> impl super::interface::ModuleContextPort
where
    I: ryo_language::Instruments,
{
    super::adapters::filesystem::adapter::ModuleContextFilesystemAdapter {
        inventory: ModuleContextService.inventory(instruments.clone()),
        instruments,
    }
}
