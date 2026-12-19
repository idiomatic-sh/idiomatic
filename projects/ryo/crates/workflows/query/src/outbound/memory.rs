//! The `memory` outbound port: resolves run memory budgets and reads process resident memory.

pub(crate) mod adapters;
pub(crate) mod constants;
pub(crate) mod errors;
pub(crate) mod interface;
pub(crate) mod types;

#[cfg(test)]
pub(crate) mod fixtures;
