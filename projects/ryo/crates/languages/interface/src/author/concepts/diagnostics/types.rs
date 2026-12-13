//! Diagnostic query names and syntax completeness.
use ryo_table::NameText;

/// Whether a file's syntax or lexical stream remained complete.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SyntaxCompleteness {
    /// No diagnostic compromised completeness.
    #[default]
    Complete,
    /// At least one diagnostic indicates missing or recovered syntax.
    Incomplete,
}

/// Stable query spelling shared by diagnostic phases and tree impacts.
pub(super) struct DiagnosticLabel(pub(super) NameText<'static>);
