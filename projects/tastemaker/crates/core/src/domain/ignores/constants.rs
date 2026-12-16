//! The text an ignore is read by.

/// The canonical spelling for malformed directives.
pub const MALFORMED: &str = "Malformed ignore. Write `tastemaker-ignore[package/rule]: <reason>`.";
/// What a malformed ignore that names no rule is told.
pub const NO_RULE: &str =
    "`tastemaker-ignore` names no rule. Write `tastemaker-ignore[package/rule]: <reason>`.";
/// What an unused ignore below code is told when its rule found something about the whole file.
pub const LATE_NOTE: &str = " To ignore a whole-file finding, place the directive before any code.";
