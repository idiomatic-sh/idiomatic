//! External catalog parity against the frozen reference.
/// Assemble the production graph for this external caller.
#[path = "support/composition/builder.rs"]
mod composition;

#[path = "support/catalog/builder.rs"]
mod catalog;
#[path = "support/project/builder.rs"]
mod project;
#[path = "suites/contracts.rs"]
mod suites;
