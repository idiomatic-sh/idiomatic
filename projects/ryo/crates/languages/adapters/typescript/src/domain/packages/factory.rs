//! Bind package assembly and path rules for the project.

use super::interface::{
    CombineDeclarationsServicePort, ManifestPathsServicePort, PackagesServicePort,
};

/// Share the project's recorder and its declaration policy.
pub(crate) fn new<I>(
    instruments: I,
    declarations: impl CombineDeclarationsServicePort,
) -> impl PackagesServicePort<Instruments = I> + ManifestPathsServicePort
where
    I: ryo_language::Instruments,
{
    super::service::PackagesService::new(instruments, declarations)
}
