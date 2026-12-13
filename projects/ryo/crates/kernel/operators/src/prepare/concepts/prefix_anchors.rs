//! Lower a multi-register [`ChainState`](crate::prepare::concepts::prefix::schema::ChainState)
//! into a canonical [`TreePattern`](crate::prepare::concepts::prefix::types::TreePattern)
//! with rarest-kind anchor plans.

pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
