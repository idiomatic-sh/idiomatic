//! Markdown render adapter: plain text with ANSI styles stripped.

use crate::output::progress::{ProgressShown, ProgressSlot};
use crate::output::render::interface::{Encoded, Render};
use crate::output::render::types::{Destination, Document};
use crate::output::render::types::{RenderPoint, RenderSession};
use std::io::Write as _;

/// Renders answers as unstyled markdown text, drawing progress into `slot`.
#[derive(Clone, Debug)]
pub(crate) struct MarkdownRender<I> {
    /// Instrumentation and progress for this invocation.
    context: RenderSession<I>,
    /// Answer destination chosen at composition.
    destination: Destination,
}

impl<I> MarkdownRender<I> {
    /// Builds a markdown render holding `slot`.
    #[must_use = "use MarkdownRender as a Render"]
    pub(crate) const fn new(kit: I, slot: ProgressSlot, destination: Destination) -> Self {
        Self {
            context: RenderSession { kit, slot },
            destination,
        }
    }
}

impl<I: instrumentation::Instruments> Render for MarkdownRender<I> {
    fn answer_writer<A>(&self) -> Option<impl FnOnce(&A) -> std::io::Result<()>>
    where
        A: Encoded,
    {
        Some(move |answer: &A| {
            self.context.kit.measure(RenderPoint::Markdown.into(), || {
                self.destination.write(|stdout| {
                    let text = answer.to_string();
                    write!(stdout, "{}", anstream::adapter::strip_str(&text))?;
                    stdout.flush()
                })
            })
        })
    }

    fn open_stream(&self) -> std::io::Result<crate::output::render::types::Opened> {
        Ok(crate::output::render::types::Opened::Direct(
            self.destination.stream(),
        ))
    }

    fn progress_shown(&self) -> ProgressShown {
        ProgressShown::Drawn(self.context.slot.clone())
    }

    fn document(&self) -> Document {
        Document::Lines
    }

    fn settle(&self) {
        self.context.slot.settle();
    }
}
