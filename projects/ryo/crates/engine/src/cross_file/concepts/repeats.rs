//! Cross-request repeat answer memoization (`EvaluatedMemo`) with cell-budget accounting and
//! intermediate node result seeding (`NodeReuseMemo`).

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
