//! Bind the worker's definitions reader once.

use super::interface::Definitions;
use crate::domain::assignments::interface::WriteStatements;
use crate::domain::go_names::interface::{GoNames, StringTokenServicePort};

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    names: impl GoNames + Send + Sync + 'static,
    tokens: impl StringTokenServicePort + Send + Sync + 'static,
    statements: impl WriteStatements + Send + Sync + 'static,
) -> impl Definitions + Send + Sync + 'static {
    super::service::DefinitionsService::new(instruments, names, tokens, statements)
}
