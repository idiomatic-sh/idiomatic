//! Deterministic request validation shared across every `QueryBindingServicePort` adapter.

use super::errors::BindingError;
use super::types::{
    BindingLoadRequest, BindingModule, BindingMultiLoadRequest, BindingParam, BindingRuleEntry,
};
use std::collections::BTreeSet;

/// Borrowed name key used for duplicate validation sets without per-item allocation.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct BorrowedKey<'a>(&'a str);

/// Validate that every parameter key on one entry is non-blank and unique.
fn validate_entry_params(params: &[BindingParam]) -> Result<(), BindingError> {
    let mut seen_params: BTreeSet<BorrowedKey<'_>> = BTreeSet::new();
    for param in params {
        let key = param.key.0.trim();
        if key.is_empty() {
            return Err(BindingError::BlankParamKey);
        }
        if !seen_params.insert(BorrowedKey(key)) {
            return Err(BindingError::DuplicateParamKey);
        }
    }
    Ok(())
}

/// Validate shared entry and library invariants for both Stage-1 and 2-stage requests.
fn validate_entries_and_libraries(
    entries: &[BindingRuleEntry],
    libraries: &[BindingModule],
) -> Result<(), BindingError> {
    if entries.is_empty() {
        return Err(BindingError::EmptyEntries);
    }
    let mut seen_libs: BTreeSet<BorrowedKey<'_>> = BTreeSet::new();
    for lib in libraries {
        let path = lib.path.0.trim();
        if path.is_empty() {
            return Err(BindingError::BlankModulePath);
        }
        if !seen_libs.insert(BorrowedKey(path)) {
            return Err(BindingError::DuplicateModulePath);
        }
    }
    let mut seen_rules: BTreeSet<BorrowedKey<'_>> = BTreeSet::new();
    for entry in entries {
        let rule_name = entry.rule_name.0.trim();
        if rule_name.is_empty() {
            return Err(BindingError::BlankRuleName);
        }
        if !seen_rules.insert(BorrowedKey(rule_name)) {
            return Err(BindingError::DuplicateRuleName);
        }
        if entry.entry_module.path.0.trim().is_empty() {
            return Err(BindingError::BlankModulePath);
        }
        validate_entry_params(&entry.params)?;
    }
    Ok(())
}

/// Validate a Stage-1 [`BindingLoadRequest`] before invoking a host scripting runtime.
///
/// # Errors
/// Returns [`BindingError`] when entries are empty, any rule/module/parameter name is blank,
/// or duplicate rule names, library paths, or parameter keys are supplied.
pub fn validate_load_request(request: &BindingLoadRequest) -> Result<(), BindingError> {
    validate_entries_and_libraries(&request.entries, &request.libraries)
}

/// Validate a 2-stage [`BindingMultiLoadRequest`] before invoking a host scripting runtime.
///
/// # Errors
/// Returns [`BindingError`] when entries are empty, any rule/module/parameter name is blank,
/// or duplicate rule names, library paths, or parameter keys are supplied.
pub fn validate_multi_load_request(request: &BindingMultiLoadRequest) -> Result<(), BindingError> {
    validate_entries_and_libraries(&request.entries, &request.libraries)
}
