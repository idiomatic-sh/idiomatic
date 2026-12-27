//! Batch structural query execution use case.

mod cache;
mod cache_lock;
pub(crate) mod constants;
pub mod errors;
pub(crate) mod factory;
mod hosted_validate;
pub mod interface;
pub mod multi_file;
mod scheduler;
pub mod sealed;
mod staging;
pub mod types;
mod use_case;
mod worker;

#[cfg(test)]
mod cache_lazy_test;
#[cfg(test)]
mod cache_test;
#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod parallel_test;
#[cfg(test)]
mod use_case_test;
