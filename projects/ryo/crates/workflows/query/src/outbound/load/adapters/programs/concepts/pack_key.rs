//! Deterministic `blake3` group-key hashing over `BuildIdentity` and every field of `LoadGroup`.

pub(in crate::outbound::load) mod service;
#[cfg(test)]
mod service_test;
