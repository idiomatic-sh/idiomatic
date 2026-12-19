//! Allocations for relation readers.
#[path = "catalog/allocations_suite.rs"]
pub(crate) mod catalog;
#[path = "cells/allocations_suite.rs"]
pub(crate) mod cells;
#[path = "description/allocations_suite.rs"]
pub(crate) mod description;
#[path = "form/allocations_suite.rs"]
pub(crate) mod form;
#[path = "row_writer/allocations_suite.rs"]
pub(crate) mod row_writer;
#[path = "terms/allocations_suite.rs"]
pub(crate) mod terms;
