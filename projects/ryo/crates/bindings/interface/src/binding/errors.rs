//! Closed error vocabulary returned by `QueryBindingServicePort` implementations.

use super::types::BindingErrorDetail;

/// Refusal or evaluation fault reported by a host-language query binding adapter.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BindingError {
    /// Request contained no entry query modules.
    #[error("binding request contains no entry modules")]
    EmptyEntries,
    /// An entry carried a blank canonical rule identifier.
    #[error("binding rule name is blank")]
    BlankRuleName,
    /// Two entries declared the same canonical rule identifier.
    #[error("duplicate binding rule name")]
    DuplicateRuleName,
    /// A library or entry module carried a blank logical path.
    #[error("binding module path is blank")]
    BlankModulePath,
    /// Two library modules declared the same logical path.
    #[error("duplicate binding module path")]
    DuplicateModulePath,
    /// A host parameter carried a blank key name.
    #[error("binding parameter key is blank")]
    BlankParamKey,
    /// Two parameters on the same entry declared the same key name.
    #[error("duplicate binding parameter key")]
    DuplicateParamKey,
    /// A script requested a library module that was not provided in the request.
    #[error("unknown binding import: {0}")]
    UnknownImport(BindingErrorDetail),
    /// Library modules formed an import cycle.
    #[error("cyclic import detected among binding library modules")]
    CyclicImport,
    /// Host script parsing or evaluation failed.
    #[error("binding script evaluation failed: {0}")]
    Evaluation(BindingErrorDetail),
    /// Host script completed without exporting a valid typed query specification.
    #[error("binding script exported an invalid query specification: {0}")]
    InvalidExport(BindingErrorDetail),
}
