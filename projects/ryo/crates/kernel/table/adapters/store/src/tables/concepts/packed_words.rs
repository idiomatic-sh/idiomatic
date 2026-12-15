//! Compact column word representations (`Constant`, `Sequence`, `Byte`, `Short`, `Int`, `Full`).

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;

pub(crate) use service::{append, at, pack_owned, random_origin_id};

#[cfg(test)]
pub(crate) use service::{pack_slice, payload_bytes};
