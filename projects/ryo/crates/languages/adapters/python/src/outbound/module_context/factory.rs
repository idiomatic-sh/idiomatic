//! Compose the module context filesystem boundary.
/// Package marker lookup with explicit repository isolation.
pub(crate) fn filesystem<I>(instruments: I) -> impl super::interface::ModuleContextPort
where
    I: ryo_language::Instruments,
{
    super::adapters::filesystem::adapter::ModuleContextFilesystemAdapter { instruments }
}
