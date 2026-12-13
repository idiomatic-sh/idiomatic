//! Picks the one [`Render`] adapter for the parsed `--format`, holding the run's [`ProgressSlot`].

use crate::output::pager::PagerCommand;
use crate::output::progress::ProgressSlot;
use crate::output::render::adapters::json::adapter::JsonRender;
use crate::output::render::adapters::markdown::adapter::MarkdownRender;
use crate::output::render::adapters::quiet::adapter::QuietRender;
use crate::output::render::adapters::terminal::adapter::TerminalRender;
use crate::output::render::interface::Render;
use crate::output::render::types::{Destination, Format};

/// Compose each render with the invocation's answer destination.
#[must_use = "store the chosen Render in Edge"]
pub(crate) fn render<I>(
    format: Format,
    slot: ProgressSlot,
    destination: Destination,
    kit: I,
) -> Box<dyn Render>
where
    I: instrumentation::Instruments,
{
    match format {
        Format::Terminal => Box::new(TerminalRender::new(
            kit,
            slot,
            PagerCommand::from_env(),
            destination,
        )),
        Format::Json => Box::new(JsonRender::new(kit, slot, destination)),
        Format::Markdown => Box::new(MarkdownRender::new(kit, slot, destination)),
        Format::Quiet => Box::new(QuietRender::new(kit, slot)),
    }
}

/// Bind query serialization to this invocation's framing, codec and instruments.
pub(crate) fn report_writer<I>(
    document: super::types::Document,
    kit: I,
) -> impl super::interface::ReportWriter
where
    I: instrumentation::Instruments,
{
    crate::output::schemas::RowsSchema::new(ryo_relations::CellsService, document, kit)
}
