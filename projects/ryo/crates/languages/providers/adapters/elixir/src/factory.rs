//! Construct the zero-shadow-tree Elixir language provider.

use ryo_language::Instruments;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct a reusable Elixir `SyntaxTreeProviderServicePort`.
#[must_use = "constructs the Elixir syntax-tree provider"]
pub fn new<I>(instruments: I) -> impl SyntaxTreeProviderServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    let labels = crate::domain::labels::factory::new(instruments.clone());
    let syntax = crate::domain::syntax::factory::new(instruments.clone(), labels);
    let tree = crate::outbound::syntax_tree::adapters::ts_tree::factory::new(instruments);
    crate::inbound::use_cases::walk::factory::new(syntax, tree)
}
