//! Profiled iterative flat-tree and monotonic auxiliary-span invariant validator service.

mod constants;
/// Public constructor binding an instrumentation kit to `FlatTreeValidatorService`.
pub mod factory;
/// Local service port extending `ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort`.
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
mod types;
