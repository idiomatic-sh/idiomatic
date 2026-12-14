//! Bind package assembly and path rules for the project.

use super::interface::{CombineDeclarationsServicePort, PackagesServicePort};

/// Share the project's recorder and its declaration policy.
pub(crate) fn new<I, D>(
    instruments: I,
    declarations: D,
) -> impl PackagesServicePort<Instruments = I, Declarations = D>
where
    I: ryo_language::Instruments,
    D: CombineDeclarationsServicePort,
{
    super::service::PackagesService::new(instruments, declarations)
}
