//! Construct the canonical Rust language provider.

use crate::domain::fields::interface::FieldsServicePort;
use ryo_language::walk::concepts::lexical_scope::factory as lexical_scope_factory;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::{ByteSpan, Instruments};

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
    let connection = ryo_language::factory::new(instruments.clone());
    let syntax_tree = crate::outbound::syntax_tree::adapters::ra_tree::factory::new(
        instruments.clone(),
        fields,
        connection,
        |kit: I, root_span: ByteSpan| lexical_scope_factory::new(kit, root_span),
    );
    crate::inbound::use_cases::walk::factory::new(instruments, syntax, syntax_tree)
}
