//! Cross-request repeat answer memoization (`EvaluatedMemo`) with cell-budget accounting and
//! intermediate node result seeding (`NodeReuseMemo`).

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
