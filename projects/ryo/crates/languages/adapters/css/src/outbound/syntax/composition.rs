//! Compose the stylesheet writer with the same grammar and kit as the walk.
use super::interface::SyntaxOutboundPort;
use crate::domain::file_view::interface::FileView;
use crate::domain::syntax::interface::Declarations;
use crate::domain::walked_targets::interface::WalkedTargets;

/// Select the stylesheet writer shared across parses.
#[must_use = "constructs the syntax adapter with the selected readers and kit"]
pub(crate) fn build_parser<I>(
    instruments: I,
    view: impl FileView + Send + Sync,
    resolver: impl WalkedTargets + Send + Sync,
    trees: impl ryo_language::Trees + Send + Sync,
    grammar: impl Declarations + Send + Sync,
) -> impl SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
{
    let writer = super::adapters::cssparser::writer::service::SheetWriterService::new(
        instruments.clone(),
        view,
        resolver,
        trees,
        grammar,
    );
    super::factory::cssparser(instruments, writer)
}
