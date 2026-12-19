//! External catalog parity against the frozen reference.
/// Assemble the production graph for this external caller.
#[path = "support/composition/factory.rs"]
mod composition;

#[path = "support/catalog/factory.rs"]
mod catalog;
#[path = "support/project/factory.rs"]
mod project;
#[path = "suites/contracts.rs"]
mod suites;
