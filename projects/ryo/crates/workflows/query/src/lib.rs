#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

mod application;
mod domain;
pub mod factory;
pub mod inbound;
mod outbound;

#[cfg(test)]
pub(crate) mod cases;

#[cfg(test)]
pub(crate) mod cases_test;
