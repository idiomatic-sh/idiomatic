//! Compile 2-source `Select` joins (inner joins and `ProbeMark::Probed` semijoins) into
//! [`ChainState`](crate::prepare::concepts::prefix::schema::ChainState)s.

pub(crate) mod interface;
pub(crate) mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
