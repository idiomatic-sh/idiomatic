//! Author-library domain concepts and private helper concepts.

pub mod builders;
#[cfg(test)]
pub(crate) mod completion;
pub mod decoded;
pub(crate) mod diagnostics;
pub mod element_reads;
pub mod expansion_marks;
pub mod files;
pub mod flow;
#[cfg(test)]
pub(crate) mod flow_table;
pub mod keys;
pub(crate) mod kind_index;
pub mod names;
pub mod notes;
pub mod project_context;
pub mod shapes;
pub mod symbol_table;
pub mod targets;
pub mod trees;
#[cfg(test)]
pub(crate) mod words;
