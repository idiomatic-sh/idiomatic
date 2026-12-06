#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

#[cfg(test)]
pub mod cases;
pub mod instruments;

pub use instruments::interface::Instruments;
pub use instruments::service::InstrumentsService as InstrumentsOff;
pub use instruments::types::{OutcomeName, PointName, RowsIn, RowsOut, Unmeasured};
