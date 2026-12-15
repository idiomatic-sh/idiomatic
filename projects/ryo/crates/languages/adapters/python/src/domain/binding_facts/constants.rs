//! Names of binding facts.
use crate::domain::lookup_path::constants::{DELETION, TYPE, VALUE};

/// Incomplete frontend analysis must never masquerade as a proven missing name.
pub(crate) const INCOMPLETE: &str = "binding analysis requires complete supported syntax";
/// The text `wildcard`.
pub(crate) const WILDCARD: &str = "wildcard";
/// The text `read`.
pub(crate) const READ: &str = "read";
/// The text `bind`.
pub(crate) const BIND: &str = "bind";
/// The text `delete`.
pub(crate) const DELETE: &str = "delete";
/// The text `cleanup`.
pub(crate) const CLEANUP: &str = "cleanup";
/// The text `global`.
pub(crate) const GLOBAL: &str = "global";
/// The text `nonlocal`.
pub(crate) const NONLOCAL: &str = "nonlocal";
/// The text `unique-declaration`.
pub(crate) const UNIQUE_DECLARATION: &str = "unique-declaration";
/// The text `alternative-declarations`.
pub(crate) const ALTERNATIVE_DECLARATIONS: &str = "alternative-declarations";
/// The text `possibly-unbound`.
pub(crate) const POSSIBLY_UNBOUND: &str = "possibly-unbound";
/// The text `unbound`.
pub(crate) const UNBOUND: &str = "unbound";
/// The text `builtin`.
pub(crate) const BUILTIN: &str = crate::domain::syntax::constants::BUILTIN;
/// The text `declaration-or-builtin`.
pub(crate) const DECLARATION_OR_BUILTIN: &str = "declaration-or-builtin";
/// The text `uncertain`.
pub(crate) const UNCERTAIN: &str = "uncertain";

/// The text `unique`.
pub(crate) const UNIQUE: &str = "unique";
/// The text `alternative`.
pub(crate) const ALTERNATIVE: &str = "alternative";
/// The text `replacement`.
pub(crate) const REPLACEMENT: &str = "replacement";
/// The text `lexical`.
pub(crate) const LEXICAL: &str = "lexical";
/// The words of the binding relations' rows, the same in every file: fixed names of the run.
pub(crate) const FIXED_NAMES: &[ryo_language::NameText<'static>] = &[
    ryo_language::NameText(WILDCARD),
    ryo_language::NameText(READ),
    ryo_language::NameText(BIND),
    ryo_language::NameText(crate::domain::syntax::constants::ANNOTATION_SEED),
    ryo_language::NameText(DELETE),
    ryo_language::NameText(CLEANUP),
    ryo_language::NameText(GLOBAL),
    ryo_language::NameText(NONLOCAL),
    ryo_language::NameText(UNIQUE_DECLARATION),
    ryo_language::NameText(ALTERNATIVE_DECLARATIONS),
    ryo_language::NameText(POSSIBLY_UNBOUND),
    ryo_language::NameText(UNBOUND),
    ryo_language::NameText(BUILTIN),
    ryo_language::NameText(DECLARATION_OR_BUILTIN),
    ryo_language::NameText(UNCERTAIN),
    ryo_language::NameText(VALUE),
    ryo_language::NameText(TYPE),
    ryo_language::NameText(DELETION),
    ryo_language::NameText(UNIQUE),
    ryo_language::NameText(ALTERNATIVE),
    ryo_language::NameText(REPLACEMENT),
    ryo_language::NameText(LEXICAL),
];
