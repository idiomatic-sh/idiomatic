//! Construct the canonical Rust language provider.

use crate::domain::fields::interface::FieldsServicePort;
use ryo_language::Instruments;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct a Rust provider implementing `SyntaxTreeProviderServicePort`.
pub fn new<I>(instruments: I) -> impl SyntaxTreeProviderServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    let labels = crate::domain::labels::factory::new(instruments.clone());
    let fields = crate::domain::fields::factory::new(instruments.clone(), labels);
    let syntax = crate::domain::syntax::factory::new(
        instruments.clone(),
        fields.clone(),
        FieldsServicePort::vocabulary,
    );
    let connection = crate::domain::connection::factory::new(instruments.clone());
    let syntax_tree = crate::outbound::syntax_tree::adapters::ra_tree::factory::new(
        instruments.clone(),
        fields,
        connection,
    );
    crate::inbound::use_cases::walk::factory::new(instruments, syntax, syntax_tree)
}
