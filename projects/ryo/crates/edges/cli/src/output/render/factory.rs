//! Picks the one [`Render`] adapter for the parsed `--format`, holding the run's [`ProgressSlot`].

use crate::output::pager::PagerCommand;
use crate::output::progress::ProgressShown;
use crate::output::progress::ProgressSlot;
use crate::output::render::adapters::json::adapter::JsonRender;
use crate::output::render::adapters::markdown::adapter::MarkdownRender;
use crate::output::render::adapters::quiet::adapter::QuietRender;
use crate::output::render::adapters::terminal::adapter::TerminalRender;
use crate::output::render::interface::{Encoded, Render};
use crate::output::render::types::{Destination, Document, Format, Stream};

/// Compose each render with the invocation's answer destination.
#[must_use = "store the chosen Render in Edge"]
pub(crate) fn render<I>(
    format: Format,
    slot: ProgressSlot,
    destination: Destination,
    kit: I,
) -> impl Render
where
    I: instrumentation::Instruments,
{
    match format {
        Format::Terminal => Selected::Terminal(TerminalRender::new(
            kit,
            slot,
            PagerCommand::from_env(),
            destination,
        )),
        Format::Json => Selected::Json(JsonRender::new(kit, slot, destination)),
        Format::Markdown => Selected::Markdown(MarkdownRender::new(kit, slot, destination)),
        Format::Quiet => Selected::Quiet(QuietRender::new(kit, slot)),
    }
}

/// The format chosen at composition, carrying either the renderer or its answer writer.
enum Selected<T, J, M, Q> {
    /// Human-readable output with optional paging.
    Terminal(T),
    /// One JSON document.
    Json(J),
    /// Plain Markdown.
    Markdown(M),
    /// Suppressed output.
    Quiet(Q),
}

impl<T: Render, J: Render, M: Render, Q: Render> Render for Selected<T, J, M, Q> {
    fn answer_writer<A>(&self) -> Option<impl FnOnce(&A) -> std::io::Result<()>>
    where
        A: Encoded,
    {
        let writer = match self {
            Self::Terminal(render) => render.answer_writer().map(Selected::Terminal),
            Self::Json(render) => render.answer_writer().map(Selected::Json),
            Self::Markdown(render) => render.answer_writer().map(Selected::Markdown),
            Self::Quiet(render) => render.answer_writer().map(Selected::Quiet),
        }?;
        Some(move |answer: &A| match writer {
            Selected::Terminal(write) => write(answer),
            Selected::Json(write) => write(answer),
            Selected::Markdown(write) => write(answer),
            Selected::Quiet(write) => write(answer),
        })
    }

    fn write_with(&self, body: impl FnOnce(Stream)) -> std::io::Result<()> {
        match self {
            Self::Terminal(render) => render.write_with(body),
            Self::Json(render) => render.write_with(body),
            Self::Markdown(render) => render.write_with(body),
            Self::Quiet(render) => render.write_with(body),
        }
    }

    fn progress_shown(&self) -> ProgressShown {
        match self {
            Self::Terminal(render) => render.progress_shown(),
            Self::Json(render) => render.progress_shown(),
            Self::Markdown(render) => render.progress_shown(),
            Self::Quiet(render) => render.progress_shown(),
        }
    }

    fn document(&self) -> Document {
        match self {
            Self::Terminal(render) => render.document(),
            Self::Json(render) => render.document(),
            Self::Markdown(render) => render.document(),
            Self::Quiet(render) => render.document(),
        }
    }

    fn settle(&self) {
        match self {
            Self::Terminal(render) => render.settle(),
            Self::Json(render) => render.settle(),
            Self::Markdown(render) => render.settle(),
            Self::Quiet(render) => render.settle(),
        }
    }
}
