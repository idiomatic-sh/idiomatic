//! Public `ryo_engine` contracts exercised as an external caller across `screen`, `scan`, and `cross_file`.
#![cfg(test)]

use ryo_engine as subject;

#[path = "support/completeness/factory.rs"]
mod completeness_factory;

#[path = "support/cross_file/fake.rs"]
mod cross_file_fixture;
#[path = "support/tables/fake.rs"]
mod fake_store;
#[path = "support/graph/factory.rs"]
mod graph;
#[path = "support/prepare/factory.rs"]
mod prepare;
#[path = "support/scan_worker/factory.rs"]
mod scan_worker;
#[path = "support/worker/factory.rs"]
mod workers;

#[path = "support/programs/factory.rs"]
mod program_factory;
#[path = "support/project/fake.rs"]
mod project_fixture;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "support/rules/factory.rs"]
mod rule_factory;
#[path = "support/scan/factory.rs"]
mod scan_factory;
#[path = "support/scan_harness/factory.rs"]
mod scan_harness;
#[path = "support/screen/fake.rs"]
mod screen_fixture;
#[path = "support/tables/recorder.rs"]
mod store_recorder;
#[path = "suites/contracts.rs"]
mod suites;
#[path = "support/walk/fake.rs"]
mod walk_fixture;

/// Structural execution dependencies.
#[path = "support/structural/factory.rs"]
mod structural;

/// Deterministic tree fixtures for `direct_walk`.
#[path = "support/direct_walk/factory.rs"]
mod direct_walk_fixture;

/// Alternate provider and visitor doubles for `direct_walk` DI swap tests.
#[path = "support/direct_walk/fake.rs"]
mod direct_walk_swap;
