//! Independent observations of bound operations.

/// The observable ordinals of a prepared projection.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::operator_catalog::concepts::operator_bindings::service_test) struct Projection(
    pub(in crate::operator_catalog::concepts::operator_bindings::service_test) Vec<u32>,
);
