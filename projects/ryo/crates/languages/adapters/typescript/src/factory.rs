//! Construct the zero-shadow-tree TypeScript language provider.

use ryo_language::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct a reusable TypeScript `SyntaxTreeProviderServicePort + PolicyServicePort`.
#[must_use = "constructs the TypeScript syntax-tree provider"]
pub fn new<I>(
    instruments: I,
) -> impl SyntaxTreeProviderServicePort + PolicyServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    let decoder = ryo_language::author::concepts::decoded::factory::new(instruments.clone());
    let fields = crate::domain::fields::factory::new(instruments.clone());
    let syntax = crate::domain::syntax::factory::new(instruments.clone(), fields);
    let tree = crate::outbound::syntax_tree::adapters::oxc_tree::factory::new(
        instruments.clone(),
        decoder,
    );
    crate::inbound::use_cases::walk::factory::new(instruments, tree, syntax)
}
