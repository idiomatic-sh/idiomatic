#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub mod factory;
pub mod history;
pub mod intern;
pub mod lookup;
pub mod probe;
