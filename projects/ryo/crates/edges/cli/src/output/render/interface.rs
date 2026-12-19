//! Private render contract selected once from `--format`.
use crate::output::progress::ProgressMode;
use crate::output::render::types::{AnswerForm, Document, EncodedAnswer, Opened};
use std::io::Result as IoResult;
use tracing::subscriber::DefaultGuard;

/// How a command prints; one adapter per format (terminal, JSON, Markdown, quiet), picked once at
/// composition so no other code matches on the format.
pub(crate) trait RenderOutboundPort: Send + Sync {
    /// Which answer representation this renderer consumes so callers encode only what is needed.
    fn answer_form(&self) -> AnswerForm;

    /// Deliver one encoded answer in the adapter's format. Quiet mode records suppression without writing.
    ///
    /// # Errors
    ///
    /// Returns any encoding or destination I/O error.
    fn write_answer(&self, answer: IoResult<EncodedAnswer>) -> IoResult<()>;

    /// Open the destination once rows are ready to deliver.
    ///
    /// # Errors
    /// Returns an error if spawning the selected pager fails.
    fn open_stream(&self) -> IoResult<Opened>;

    /// Whether the progress line is drawn for this format.
    fn progress_mode(&self) -> ProgressMode;

    /// Installs the scoped tracing progress layer for this invocation when drawn on a terminal.
    #[must_use = "keep the returned DefaultGuard alive while the command runs"]
    fn install_progress(&self) -> Option<DefaultGuard>;

    /// How an answer reaches stdout: [`Document::Whole`] for JSON, [`Document::Lines`] otherwise.
    fn document(&self) -> Document;

    /// Takes the progress line down so an answer or error starts on a clean line.
    fn settle(&self);
}
