//! Compile 2-source `Select`, `Edges`, `Antijoin`, and `Axis` steps into multi-register
//! [`ChainState`](crate::prepare::concepts::prefix::schema::ChainState)s.

pub(crate) mod interface;
pub(crate) mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
