//! Construct the canonical zero-copy Go language provider.

use ryo_language::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct a reusable Go `SyntaxTreeProviderServicePort + PolicyServicePort`.
#[must_use = "constructs the Go syntax-tree provider"]
pub fn new<I>(
    instruments: I,
) -> impl SyntaxTreeProviderServicePort + PolicyServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    let fields = crate::domain::fields::factory::new(instruments.clone());
    let syntax = crate::domain::syntax::factory::new(instruments.clone(), fields);
    let tree = crate::outbound::syntax_tree::adapters::ts_go::factory::new(instruments.clone());
    crate::inbound::use_cases::walk::factory::new(instruments, tree, syntax)
}
