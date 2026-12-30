#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub use crate::binding::errors::BindingError;
pub use crate::binding::interface::QueryBindingServicePort;
pub use crate::binding::types::{
    BindingAdapterId, BindingErrorDetail, BindingFileExtension, BindingLoadRequest, BindingModule,
    BindingModulePath, BindingMultiLoadRequest, BindingParam, BindingParamFlag, BindingParamInt,
    BindingParamKey, BindingParamText, BindingParamValue, BindingRuleEntry, BindingSourceText,
};
pub use crate::binding::validation::{validate_load_request, validate_multi_load_request};
pub use crate::contract::connections::check_binding_contract;
pub use crate::contract::types::BindingContractVerifier;

/// Host-language binding port, request types, errors, and request validation.
pub mod binding;
/// Shared behavioral contract verification suite for binding adapters.
pub mod contract;
