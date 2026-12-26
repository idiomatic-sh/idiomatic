//! Construct the zero-shadow-tree Haskell language provider.

use crate::settings::Settings;
use ryo_language::walk::concepts::lexical_scope::factory as lexical_scope_factory;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::{ByteSpan, Instruments};

/// Construct a reusable Haskell `SyntaxTreeProviderServicePort + PolicyServicePort`.
#[must_use = "constructs the Haskell syntax-tree provider"]
pub fn new<I>(
    instruments: I,
    settings: Settings,
) -> impl SyntaxTreeProviderServicePort + PolicyServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    let nodes = crate::domain::node::factory::new(instruments.clone());
    let labels = crate::domain::labels::factory::new(instruments.clone());
    let syntax = crate::domain::syntax::factory::new(instruments.clone(), labels);
    let tree = crate::outbound::syntax_tree::adapters::ts_tree::factory::new(
        settings,
        instruments,
        nodes,
        |kit: I, root_span: ByteSpan| lexical_scope_factory::new(kit, root_span),
    );
    crate::inbound::use_cases::walk::factory::new(syntax, tree)
}
