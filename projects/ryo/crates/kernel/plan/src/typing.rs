//! Typed checking run by `LowerServicePort::judge`.

pub(crate) mod concepts;
pub(crate) mod constants;
/// Typed refusal errors produced by typing.
pub mod errors;
#[cfg(test)]
mod errors_test;
/// Typing interface.
pub mod interface;
/// Concrete [`interface::TypingServicePort`] service.
pub mod service;
#[cfg(test)]
mod service_test;
/// Typing result and fault types.
pub mod types;
