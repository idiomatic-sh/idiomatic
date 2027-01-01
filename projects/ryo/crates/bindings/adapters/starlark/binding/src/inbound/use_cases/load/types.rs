//! Plain inbound request and report types for the `load` use case.

use ryo::query::Rule;
use ryo_bindings::binding::types::Request;

/// Inbound request carrying a Starlark rule-loading request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackRequest {
    /// Host binding request containing entry scripts and shared libraries.
    pub request: Request,
}

/// Inbound report carrying ordered lowered Ryo rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackReport {
    /// Ordered lowered rules matching the request entries.
    pub rules: Vec<Rule>,
}
