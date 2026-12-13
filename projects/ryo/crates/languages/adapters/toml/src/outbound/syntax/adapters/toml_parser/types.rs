//! The types of the `toml_parser` adapter: plain data, public fields and derives, with no constructor and no inherent impl.

use ryo_language::Count;
use toml_parser::decoder::{Encoding, ScalarKind};
use toml_parser::parser::EventKind;

/// What the adapter reads a part of a file as: the library's own kinds stand here, and the schemas map each to the language's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    /// An event of the parser.
    Event(EventKind),
    /// A string, by the encoding the decoder gives it.
    String(Encoding),
    /// An unquoted scalar, by the class the decoder gives it.
    Scalar(ScalarKind),
}

/// What the adapter is reading: a header, whose key opens no key-value, or the entries below one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TableReadPhase {
    /// A header, `[a.b]` or `[[a.b]]`.
    Header,
    /// Entries.
    Entries,
}

/// Whether the library's decoder reported anything of a token it decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DecodeOutcome {
    /// It read the token cleanly.
    Clean,
    /// It refused something in it.
    Refused,
}

/// What the decoder reads a token as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TokenPart {
    /// A part of a key.
    Key,
    /// A value.
    Value,
}

/// Whether an array or an inline table was opened, or refused past the nesting the library reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Opened {
    /// It was opened.
    Opened,
    /// It was refused.
    Refused,
}

/// What the library said is wrong at one place of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ParseReport {
    /// What it said.
    pub message: ReportMessage,
    /// Where it starts, in bytes.
    pub start: Count,
    /// Where it ends.
    pub end: Count,
}

/// What the library said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReportMessage(pub String);

/// The part of a file's bytes that is UTF-8 text, which the library reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TomlText<'a>(pub &'a str);

/// What the decoder made of a token: what it classified an unquoted scalar as, and whether it refused anything in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Decoding {
    /// The class of the scalar.
    pub classified: ScalarKind,
    /// Whether the decoder refused anything.
    pub said: DecodeOutcome,
}

/// What reading the events of a document into a tree leaves besides the tree.
#[derive(Debug)]
pub(super) struct ParsedEvents<T> {
    /// The tree, written whole.
    pub tree: T,
    /// How many bytes of the text are UTF-8, which the library reads.
    pub readable: Count,
    /// What the library said is wrong with the document.
    pub reports: Vec<ParseReport>,
}

/// Whole-file TOML passes sharing the kit selected at provider construction.
#[derive(Debug)]
pub(crate) struct TomlPasses<I, T> {
    /// Source text reader bound at provider construction.
    pub(crate) source: T,
    /// Injected measuring kit.
    pub(crate) instruments: I,
}
