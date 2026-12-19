//! The `schedule` part of the model: the file's names in the order the language evaluates them. Values come before the targets
//! they are bound to, a callable's body after the phase that defines it, a generator's body after its first iterable, and the
//! arms of branches and loops are marked as alternatives.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

pub(crate) mod constants;
#[cfg(test)]
mod service_test;
