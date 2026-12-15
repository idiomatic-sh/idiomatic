#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]
pub use cells::service::CellsService;
pub use cells::service::RowEncoder;
pub use form::service::FormService;
pub use row_writer::service::RowWriterService;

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

/// Answers catalog lookups from static declarations.
#[derive(Clone, Copy, Debug, Default)]
pub struct CatalogService;

/// Describes the catalog's provenance and language obligations.
#[derive(Clone, Copy, Debug, Default)]
pub struct DescriptionService;

/// Resolves each closed term to its declared text and number.
#[derive(Clone, Copy, Debug, Default)]
pub struct TermsService;
