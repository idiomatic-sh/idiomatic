//! JSON render adapter: one compact JSON document written only when the run ends well.

use std::io::Write as _;

use crate::output::progress::{ProgressShown, ProgressSlot};
use crate::output::render::interface::{Encoded, Render};
use crate::output::render::types::Document;

/// Renders answers as compact JSON documents, drawing progress into `slot`.
#[derive(Clone, Debug)]
pub(crate) struct JsonRender {
    /// Run-scoped progress slot.
    slot: ProgressSlot,
}

impl JsonRender {
    /// Builds a JSON render holding `slot`.
    #[must_use = "box JsonRender as a Render"]
    pub(crate) const fn new(slot: ProgressSlot) -> Self {
        Self { slot }
    }
}

impl Render for JsonRender {
    fn answer(&self, answer: &dyn Encoded) -> std::io::Result<()> {
        let mut stdout = anstream::stdout().lock();
        answer.json(&mut stdout).and_then(|()| writeln!(stdout))?;
        stdout.flush()
    }

    fn write_with(
        &self,
        body: Box<dyn FnOnce(Box<dyn std::io::Write + Send>) + '_>,
    ) -> std::io::Result<()> {
        body(Box::new(std::io::BufWriter::new(anstream::stdout())));
        Ok(())
    }

    fn progress_shown(&self) -> ProgressShown {
        ProgressShown::Drawn(self.slot.clone())
    }

    fn document(&self) -> Document {
        Document::Whole
    }

    fn settle(&self) {
        self.slot.settle();
    }
}
