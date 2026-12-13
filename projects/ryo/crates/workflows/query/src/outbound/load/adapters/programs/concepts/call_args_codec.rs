//! Checked codecs for the larger boxed [`ryo_operators::OperatorCall`] argument structs.

pub(in crate::outbound::load) mod service;
#[cfg(test)]
mod service_test;
