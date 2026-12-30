//! Constants for canonical query-builder lowering and validation.

/// Built-in file metadata relation name forbidden as a Stage-1 `extract` target.
pub(crate) const BUILTIN_FILES_RELATION: &str = "files";

/// Synthetic root capture name used when an extract clause has an anonymous root and no explicit column bindings.
pub(crate) const SYNTHETIC_EXTRACT_ROOT: &str = "__ryo_extract_root";

/// Empty placeholder text used when pre-sizing dense slot name buffers.
pub(crate) const EMPTY_SLOT_TEXT: &str = "";

/// Named capture group required on comment suppression directive regexes.
pub(crate) const DIRECTIVE_ACTION_GROUP: &str = "action";

/// Directive action group spelling for same-line suppression.
pub(crate) const DIRECTIVE_ACTION_SAME: &str = "same";

/// Directive action group spelling for next-line suppression.
pub(crate) const DIRECTIVE_ACTION_NEXT: &str = "next";

/// Directive action group spelling for previous-line suppression.
pub(crate) const DIRECTIVE_ACTION_PREV: &str = "prev";

/// Directive action group spelling for multi-line suppression.
pub(crate) const DIRECTIVE_ACTION_LINES: &str = "lines";

/// Directive action group spelling for file-wide suppression.
pub(crate) const DIRECTIVE_ACTION_FILE: &str = "file";

/// Directive action group spelling for unconditional file suppression.
pub(crate) const DIRECTIVE_ACTION_FILE_ANY: &str = "file_any";

/// Directive action group spelling for region disable.
pub(crate) const DIRECTIVE_ACTION_DISABLE: &str = "disable";

/// Directive action group spelling for span disable.
pub(crate) const DIRECTIVE_ACTION_DISABLE_SPAN: &str = "disable_span";

/// Directive action group spelling for flat disable.
pub(crate) const DIRECTIVE_ACTION_DISABLE_FLAT: &str = "disable_flat";

/// Directive action group spelling for region enable.
pub(crate) const DIRECTIVE_ACTION_ENABLE: &str = "enable";
