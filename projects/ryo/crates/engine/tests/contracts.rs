//! Public `ryo_engine` contracts exercised as an external caller across `screen`, `scan`, and `cross_file`.
#![cfg(test)]

use ryo_engine as subject;

#[path = "support/completeness/builder.rs"]
mod completeness_builder;

#[path = "support/cross_file/fake.rs"]
mod cross_file_fixture;
#[path = "support/tables/fake.rs"]
mod fake_store;
#[path = "support/graph/builder.rs"]
mod graph;
#[path = "support/prepare/builder.rs"]
mod prepare;
#[path = "support/scan_worker/builder.rs"]
mod scan_worker;
#[path = "support/worker/builder.rs"]
mod workers;

#[path = "support/programs/builder.rs"]
mod program_builder;
#[path = "support/project/fake.rs"]
mod project_fixture;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "support/rules/builder.rs"]
mod rule_builder;
#[path = "support/scan/builder.rs"]
mod scan_builder;
#[path = "support/scan_harness/builder.rs"]
mod scan_harness;
#[path = "support/screen/fake.rs"]
mod screen_fixture;
#[path = "support/tables/recorder.rs"]
mod store_recorder;
#[path = "suites/contracts.rs"]
mod suites;
#[path = "support/walk/fake.rs"]
mod walk_fixture;
