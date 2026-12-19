//! Bind the worker's definitions reader once.

use super::interface::DefinitionsServicePort;
use super::service::DefinitionsService;
use crate::domain::assignments::interface::AssignmentsServicePort;
use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use crate::domain::spec_lookup::interface::SpecLookupServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;
use ryo_language::Instruments;
/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new(
    instruments: impl Instruments,
    names: impl GoNamesServicePort + Send + Sync + 'static,
    tokens: impl StringTokenServicePort + Send + Sync + 'static,
    statements: impl AssignmentsServicePort + Send + Sync + 'static,
    readers: DeclarationReaders<
        impl FieldsServicePort + Send + Sync + 'static,
        impl ScopeLookupServicePort + Send + Sync + 'static,
        impl SignatureLookupServicePort + Send + Sync + 'static,
        impl SpecLookupServicePort + Send + Sync + 'static,
    >,
) -> impl DefinitionsServicePort + Send + Sync + 'static {
    DefinitionsService::new(instruments, names, tokens, statements, readers)
}
