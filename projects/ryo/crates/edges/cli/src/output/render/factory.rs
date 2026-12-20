//! Picks the one [`RenderOutboundPort`] adapter for the parsed `--format`, holding the run's progress service.
use crate::output::pager::PagerCommand;
use crate::output::progress::{ProgressMode, ProgressSlotServicePort};
use crate::output::render::adapters::json::adapter::RenderJsonAdapter;
use crate::output::render::adapters::markdown::adapter::RenderMarkdownAdapter;
use crate::output::render::adapters::quiet::adapter::RenderQuietAdapter;
use crate::output::render::adapters::terminal::adapter::RenderTerminalAdapter;
use crate::output::render::interface::RenderOutboundPort;
use crate::output::render::types::ProgressGuard;
use crate::output::render::types::{
    AnswerForm, DestinationServicePort, Document, EncodedAnswer, Format, Opened,
};
use instrumentation::Instruments;
use std::io::Result as IoResult;

/// Compose each render with the invocation's answer destination.
#[must_use = "store the chosen RenderOutboundPort in Edge"]
pub(crate) fn render<I, P, D>(
    format: Format,
    slot: P,
    destination: D,
    kit: I,
) -> impl RenderOutboundPort
where
    I: Instruments,
    P: ProgressSlotServicePort,
    D: DestinationServicePort,
{
    match format {
        Format::Terminal => SelectedRenderAdapter::Terminal(RenderTerminalAdapter::new(
            kit,
            slot,
            PagerCommand::from_env(),
            destination,
        )),
        Format::Json => SelectedRenderAdapter::Json(RenderJsonAdapter::new(kit, slot, destination)),
        Format::Markdown => {
            SelectedRenderAdapter::Markdown(RenderMarkdownAdapter::new(kit, slot, destination))
        }
        Format::Quiet => SelectedRenderAdapter::Quiet(RenderQuietAdapter::new(kit, slot)),
    }
}

/// The format chosen at composition.
enum SelectedRenderAdapter<T, J, M, Q> {
    /// Human-readable output with optional paging.
    Terminal(T),
    /// One JSON document.
    Json(J),
    /// Plain Markdown.
    Markdown(M),
    /// Suppressed output.
    Quiet(Q),
}

impl<T, J, M, Q> RenderOutboundPort for SelectedRenderAdapter<T, J, M, Q>
where
    T: RenderOutboundPort,
    J: RenderOutboundPort,
    M: RenderOutboundPort,
    Q: RenderOutboundPort,
{
    fn answer_form(&self) -> AnswerForm {
        match self {
            Self::Terminal(render) => render.answer_form(),
            Self::Json(render) => render.answer_form(),
            Self::Markdown(render) => render.answer_form(),
            Self::Quiet(render) => render.answer_form(),
        }
    }

    fn write_answer(&self, answer: IoResult<EncodedAnswer>) -> IoResult<()> {
        match self {
            Self::Terminal(render) => render.write_answer(answer),
            Self::Json(render) => render.write_answer(answer),
            Self::Markdown(render) => render.write_answer(answer),
            Self::Quiet(render) => render.write_answer(answer),
        }
    }

    fn open_stream(&self) -> IoResult<Opened> {
        match self {
            Self::Terminal(render) => render.open_stream(),
            Self::Json(render) => render.open_stream(),
            Self::Markdown(render) => render.open_stream(),
            Self::Quiet(render) => render.open_stream(),
        }
    }

    fn progress_mode(&self) -> ProgressMode {
        match self {
            Self::Terminal(render) => render.progress_mode(),
            Self::Json(render) => render.progress_mode(),
            Self::Markdown(render) => render.progress_mode(),
            Self::Quiet(render) => render.progress_mode(),
        }
    }

    fn install_progress(&self) -> ProgressGuard {
        match self {
            Self::Terminal(render) => render.install_progress(),
            Self::Json(render) => render.install_progress(),
            Self::Markdown(render) => render.install_progress(),
            Self::Quiet(render) => render.install_progress(),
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
