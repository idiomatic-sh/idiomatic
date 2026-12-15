//! Bind package assembly and path rules for the project.
use super::interface::{CombineDeclarationsServicePort, PackagesServicePort};
use super::service::PackagesService;
use ryo_language::Instruments;

/// Share the project's recorder and its declaration policy.
pub(crate) fn new<I, D>(
    instruments: I,
    declarations: D,
) -> impl PackagesServicePort<Instruments = I, Declarations = D>
where
    I: Instruments,
    D: CombineDeclarationsServicePort,
{
    PackagesService::new(instruments, declarations)
}
