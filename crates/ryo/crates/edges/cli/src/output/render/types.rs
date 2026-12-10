//! Types shared across the private `Render` adapters.

pub(crate) use crate::output::progress::ProgressShown;

/// The formats an answer is printed in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Format {
    /// Text for a person, styled where stdout takes styles.
    #[default]
    Terminal,
    /// One JSON document, for a program to read.
    Json,
    /// The same text as markdown, never styled.
    Markdown,
    /// Nothing: `--quiet`, where the exit code is the answer.
    #[value(skip)]
    Quiet,
}

/// How a streamed answer reaches stdout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Document {
    /// One JSON document, buffered until the run ends well.
    Whole,
    /// Text, written row by row as it comes.
    Lines,
}
