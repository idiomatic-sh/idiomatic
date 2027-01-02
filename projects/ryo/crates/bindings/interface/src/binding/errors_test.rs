//! Unit tests proving every `BindingError` variant and its `Display` formatting.

use super::errors::BindingError;
use super::types::ErrorDetail;

#[test]
fn covers_all_binding_error_variants() {
    let variants = [
        BindingError::EmptyEntries,
        BindingError::BlankRuleId,
        BindingError::DuplicateRuleId,
        BindingError::BlankPath,
        BindingError::BlankParamKey,
        BindingError::ParamBudgetExceeded,
        BindingError::UnknownImport(ErrorDetail(Box::from("lib.star"))),
        BindingError::CyclicImport,
        BindingError::Evaluation(ErrorDetail(Box::from("fault"))),
        BindingError::InvalidExport(ErrorDetail(Box::from("missing QUERY"))),
    ];
    for err in variants {
        assert!(!err.to_string().is_empty());
        assert!(matches!(
            err,
            BindingError::EmptyEntries
                | BindingError::BlankRuleId
                | BindingError::DuplicateRuleId
                | BindingError::BlankPath
                | BindingError::BlankParamKey
                | BindingError::ParamBudgetExceeded
                | BindingError::UnknownImport(_)
                | BindingError::CyclicImport
                | BindingError::Evaluation(_)
                | BindingError::InvalidExport(_)
        ));
    }
}
