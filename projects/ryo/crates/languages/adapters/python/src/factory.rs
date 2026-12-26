//! Construct the zero-shadow-tree Python language provider.

use crate::settings::Settings;
use ryo_language::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct a reusable Python `SyntaxTreeProviderServicePort + PolicyServicePort`.
#[must_use = "constructs the Python syntax-tree provider"]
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
    let tree = crate::outbound::syntax_tree::adapters::ruff_tree::factory::new(
        settings,
        instruments,
        nodes,
    );
    crate::inbound::use_cases::walk::factory::new(syntax, tree)
}
