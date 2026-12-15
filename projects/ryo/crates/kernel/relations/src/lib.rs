#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

#[cfg(test)]
mod cases;
#[macro_use]
pub mod catalog;
pub mod cells;
pub mod description;
pub mod factory;
pub mod form;
pub mod row_writer;
pub mod terms;
pub use catalog::service::CatalogService;
pub use cells::service::CellsService;
pub use cells::service::RowEncoder;
pub use description::service::DescriptionService;
pub use form::service::FormService;
pub use row_writer::service::RowWriterService;
pub use terms::service::TermsService;
