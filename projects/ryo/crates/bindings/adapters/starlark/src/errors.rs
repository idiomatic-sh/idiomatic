//! Diagnostic error constructors mapping Starlark evaluation and decode faults into `BindingError`.

use crate::types::{ContextLabel, DictKey, WireText};
use ryo_bindings::{BindingError, BindingErrorDetail};

/// Construct a `BindingError::Evaluation` carrying a diagnostic detail message.
pub(crate) fn evaluation(detail: &str) -> BindingError {
    BindingError::Evaluation(BindingErrorDetail(Box::from(detail)))
}

/// Construct a `BindingError::UnknownImport` carrying the unresolved module path.
pub(crate) fn unknown_import(module_path: &str) -> BindingError {
    BindingError::UnknownImport(BindingErrorDetail(Box::from(module_path)))
}

/// Construct a `BindingError::InvalidExport` carrying a static diagnostic description.
pub(crate) fn invalid_export(detail: &str) -> BindingError {
    BindingError::InvalidExport(BindingErrorDetail(Box::from(detail)))
}

/// Construct a `BindingError::InvalidExport` combining a context label and detail phrase.
pub(crate) fn invalid_export_context(context: &str, detail: &str) -> BindingError {
    let mut message =
        String::with_capacity(context.len().saturating_add(detail.len()).saturating_add(2));
    message.push_str(context);
    message.push_str(": ");
    message.push_str(detail);
    BindingError::InvalidExport(BindingErrorDetail(message.into_boxed_str()))
}

/// Construct a `BindingError::InvalidExport` reporting an expected Starlark value kind.
pub(crate) fn expected_type(context: ContextLabel, expected: &str) -> BindingError {
    invalid_export_context(context.0, expected)
}

/// Construct a `BindingError::InvalidExport` reporting a missing dict key.
pub(crate) fn missing_key(context: ContextLabel, key: DictKey) -> BindingError {
    let mut message = String::with_capacity(
        context
            .0
            .len()
            .saturating_add(key.0.len())
            .saturating_add(16),
    );
    message.push_str(context.0);
    message.push_str(": missing `");
    message.push_str(key.0);
    message.push('`');
    BindingError::InvalidExport(BindingErrorDetail(message.into_boxed_str()))
}

/// Construct a `BindingError::InvalidExport` reporting an unexpected discriminator or spelling.
pub(crate) fn unexpected_text(context: ContextLabel, found: WireText<'_>) -> BindingError {
    let mut message = String::with_capacity(
        context
            .0
            .len()
            .saturating_add(found.0.len())
            .saturating_add(16),
    );
    message.push_str(context.0);
    message.push_str(": unexpected `");
    message.push_str(found.0);
    message.push('`');
    BindingError::InvalidExport(BindingErrorDetail(message.into_boxed_str()))
}
