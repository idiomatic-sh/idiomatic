#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub mod factory;

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
pub mod settings;
mod types;

pub use types::PythonPoint;

#[cfg(test)]
pub(crate) mod cases;

#[cfg(test)]
pub(crate) mod fixtures;

#[cfg(test)]
mod lib_test;
