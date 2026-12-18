//! Canonical `blake3` hashing of `(BuildIdentity, LoadGroup)` into a 32-byte [`PackGroupKey`].

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
