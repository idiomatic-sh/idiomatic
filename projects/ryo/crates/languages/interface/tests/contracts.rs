//! Public `ryo_language` contracts exercised as an external caller.
#![cfg(test)]
use catalog::catalog_shape;
use ryo_language as subject;

#[path = "support/project/fake.rs"]
mod project_fixture;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "support/peer/fake.rs"]
mod second_fixture;
#[path = "support/tables/fake.rs"]
mod store_table;
#[path = "suites/contracts.rs"]
mod suites;
#[path = "support/walk/fake.rs"]
mod walk_fixture;

#[path = "support/catalog/builder.rs"]
mod catalog;

#[path = "support/trees/builder.rs"]
mod fixture_trees;

#[path = "support/symbol_table/fake.rs"]
mod recording_table;

#[path = "support/terms/builder.rs"]
mod fixture_terms;

#[path = "support/author/fake.rs"]
mod author_fixture;

#[path = "support/connection/builder.rs"]
mod connection_builder;

#[path = "support/symbols/builder.rs"]
mod fixture_symbols;

#[path = "support/inputs/builder.rs"]
pub(crate) mod fixture_inputs;

#[path = "support/visit/builder.rs"]
mod visit_fixture;

#[path="support/numbering/builder.rs"]
mod numbering;
