#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub use crate::binding::StarlarkBindingService;

/// Starlark binding service implementing `QueryBindingServicePort`.
pub mod binding;

mod constants;
mod decode;
mod errors;
mod runtime;
mod types;

#[cfg(test)]
mod binding_test;
