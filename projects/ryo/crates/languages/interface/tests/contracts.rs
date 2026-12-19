//! Public `ryo_language` contracts exercised as an external caller.
#![cfg(test)]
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

#[path = "support/catalog/factory.rs"]
mod catalog;

#[path = "support/trees/factory.rs"]
mod fixture_trees;

#[path = "support/symbol_table/fake.rs"]
mod recording_table;

#[path = "support/terms/factory.rs"]
mod fixture_terms;

#[path = "support/spellings/factory.rs"]
mod author_fixture;

#[path = "support/connection/factory.rs"]
mod connection_factory;

#[path = "support/symbols/factory.rs"]
mod fixture_symbols;

#[path = "support/visit/factory.rs"]
mod visit_fixture;

#[path = "support/numbering/factory.rs"]
mod numbering;

#[path = "support/visit/fake.rs"]
mod refusal;
