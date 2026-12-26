//! Construct the canonical Markdown language provider backed by `pulldown-cmark`.

use ryo_language::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct a reusable Markdown `SyntaxTreeProviderServicePort + PolicyServicePort`.
#[must_use = "constructs the Markdown syntax-tree provider"]
pub fn new<I>(
    instruments: I,
) -> impl SyntaxTreeProviderServicePort + PolicyServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    let fields = crate::domain::fields::factory::new(instruments.clone());
    let syntax = crate::domain::syntax::factory::new(instruments.clone(), fields);
    let tree = crate::outbound::syntax_tree::adapters::pulldown_tree::factory::new(
        instruments.clone(),
    );
    crate::inbound::use_cases::walk::factory::new(instruments, tree, syntax)
}
