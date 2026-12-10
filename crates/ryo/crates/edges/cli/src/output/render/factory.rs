//! Picks the one [`Render`] adapter for the parsed `--format`, holding the run's [`ProgressSlot`].

use crate::output::pager::PagerCommand;
use crate::output::progress::ProgressSlot;
use crate::output::render::adapters::json::adapter::JsonRender;
use crate::output::render::adapters::markdown::adapter::MarkdownRender;
use crate::output::render::adapters::quiet::adapter::QuietRender;
use crate::output::render::adapters::terminal::adapter::TerminalRender;
use crate::output::render::interface::Render;
use crate::output::render::types::Format;

/// Picks the one render for `format`, holding `slot`: the one place [`Format`] is matched.
#[must_use = "store the chosen Render in Edge"]
pub(crate) fn render(format: Format, slot: ProgressSlot) -> Box<dyn Render> {
    match format {
        Format::Terminal => Box::new(TerminalRender::new(slot, PagerCommand::default_less())),
        Format::Json => Box::new(JsonRender::new(slot)),
        Format::Markdown => Box::new(MarkdownRender::new(slot)),
        Format::Quiet => Box::new(QuietRender::new(slot)),
    }
}
