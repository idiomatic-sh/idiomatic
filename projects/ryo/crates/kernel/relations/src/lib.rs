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
pub use catalog::constants::CONTEXT;
pub use catalog::constants::NUMBER;
pub use catalog::constants::PARENT;
pub use catalog::constants::SOURCE;
pub use catalog::constants::SYNTAX_ERRORS;
pub use catalog::constants::UNPARSED;
pub use catalog::service::CatalogService;
pub use cells::constants::CROSS_FILE;
pub use cells::constants::CROSS_PLACE;
pub use cells::constants::DIAGNOSTIC_BASE;
pub use cells::constants::NO_FILE;
pub use cells::service::CellsService;
pub use cells::service::RowEncoder;
pub use description::service::DescriptionService;
pub use form::service::FormService;
pub use row_writer::constants::UNLOCATED;
pub use row_writer::service::RowWriterService;
pub use ryo_table::NO_SPAN;
pub use terms::constants::NO_SYMBOL;
pub use terms::service::TermsService;
