//! Bind the project recorder to the Go manifest assembler.
use super::interface::ModulesServicePort;
use super::service::ModulesService;
use ryo_language::Instruments;
/// Build the project-wide module assembler.
pub(crate) fn new(instruments: impl Instruments) -> impl ModulesServicePort + Clone {
    ModulesService::new(instruments)
}
