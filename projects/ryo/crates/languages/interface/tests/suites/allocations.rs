//! Native allocation suite module registration.

#[path = "author/allocations_suite.rs"]
pub(crate) mod author;
#[path = "connection/allocations_suite.rs"]
pub(crate) mod connection;
#[path = "frozen/allocations_suite.rs"]
pub(crate) mod frozen;
#[path = "project/allocations_suite.rs"]
pub(crate) mod project;
#[path = "rows/allocations_suite.rs"]
pub(crate) mod rows;
#[path = "walk/allocations_suite.rs"]
pub(crate) mod walk;
