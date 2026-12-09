//! Public `ryo_language` contracts exercised as an external caller.
#![cfg(test)]

use ryo_language as subject;

#[path = "support/project/fake.rs"]
mod project_fixture;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "support/peer/fake.rs"]
mod second_fixture;
#[path = "support/store/builder.rs"]
mod store_table;
#[path = "suites/contracts.rs"]
mod suites;
#[path = "support/walk/fake.rs"]
mod walk_fixture;
