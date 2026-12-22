//! Data borrowed or owned by a single rust-analyzer visit.
use ra_ap_syntax::SyntaxKind;
use ryo_language::Offset;

/// A parser event and its segment-relative byte position.
#[derive(Clone, Copy)]
pub(super) struct Event {
    /// Enter and token events start here, exit events end here.
    pub(super) offset: Offset,
    /// The parser action.
    pub(super) step: Step,
}

/// Text and diagnostics stay in the input and writer respectively.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// Begin a node.
    Enter(SyntaxKind),
    /// A token, ending at the following event's offset.
    Token(SyntaxKind),
    /// Finish the current node.
    Exit,
}

/// One clean matches! argument and its offset in the file.
pub(super) struct MacroArgument {
    /// Original file offset.
    pub(super) base: Offset,
    /// Complete argument events.
    pub(super) events: Vec<Event>,
}

/// Syntax tree and the result of syntax recovery.
pub(super) struct ParsedRust {
    /// Live root.
    pub(super) events: Vec<Event>,
    /// A recovered tree is valid for the file but cannot supply a macro argument.
    pub(super) status: ParseStatus,
}

/// Whether an entry point needed diagnostics.
#[derive(PartialEq, Eq)]
pub(super) enum ParseStatus {
    /// Parsed without diagnostics.
    Clean,
    /// One or more diagnostics.
    Recovered,
}
