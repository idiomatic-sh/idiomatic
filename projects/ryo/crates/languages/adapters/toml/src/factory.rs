//! Construct the canonical TOML language provider backed by `toml_parser`.

use ryo_language::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct a reusable TOML `SyntaxTreeProviderServicePort + PolicyServicePort`.
#[must_use = "constructs the TOML syntax-tree provider"]
pub fn new<I>(
    instruments: I,
) -> impl SyntaxTreeProviderServicePort + PolicyServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    let fields = crate::domain::fields::factory::new(instruments.clone());
    let syntax = crate::domain::syntax::factory::new(instruments.clone(), fields);
    let tree = crate::outbound::syntax_tree::adapters::toml_tree::factory::new(instruments.clone());
    crate::inbound::use_cases::walk::factory::new(instruments, tree, syntax)
}
