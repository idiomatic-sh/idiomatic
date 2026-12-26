//! Construct the canonical SQL language provider.

use ryo_language::walk::concepts::lexical_scope::factory as lexical_scope_factory;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::{ByteSpan, Instruments};

/// Construct a reusable SQL `SyntaxTreeProviderServicePort + PolicyServicePort`.
#[must_use = "constructs the SQL syntax-tree provider"]
pub fn new<I>(
    instruments: I,
) -> impl SyntaxTreeProviderServicePort + PolicyServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    let fields = crate::domain::fields::factory::new(instruments.clone());
    let syntax = crate::domain::syntax::factory::new(instruments.clone(), fields);
    let tree = crate::outbound::syntax_tree::adapters::sqlparser_tree::factory::new(
        instruments.clone(),
        |kit: I, root_span: ByteSpan| lexical_scope_factory::new(kit, root_span),
    );
    crate::inbound::use_cases::walk::factory::new(instruments, tree, syntax)
}
