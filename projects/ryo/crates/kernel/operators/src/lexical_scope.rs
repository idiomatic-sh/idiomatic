//! Arena-backed lexical scope and binding table service implementing the language scope port.

mod constants;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
