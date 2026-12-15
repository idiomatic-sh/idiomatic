pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;

pub(crate) use service::{matching_piece_indices, piece_offsets, reach, same_population};
