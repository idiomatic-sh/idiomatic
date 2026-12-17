#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub mod author;
pub mod connection;
pub mod factory;
pub mod project;
pub mod walk;

#[cfg(test)]
extern crate self as ryo_language;
