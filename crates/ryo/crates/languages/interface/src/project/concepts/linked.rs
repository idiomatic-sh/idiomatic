//! `LinkedProject` adapter wrapping a `ProjectUseCase` and measuring kit as `ProjectEngine`.

pub mod constants;
pub mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
