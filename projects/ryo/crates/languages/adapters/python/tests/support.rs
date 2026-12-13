//! Test support owned by this provider, shared cleanly across integration test binaries.

pub(crate) mod allocation;
pub(crate) mod conformance;
pub(crate) mod contract;
pub(crate) mod numbered;
pub(crate) mod points;
pub(crate) mod relations;
pub(crate) mod replay;
pub(crate) mod routes;
pub(crate) mod table_fill;

pub(crate) use contract::{FixtureLanguage, QuietKit};

/// Runs the named integration suite against `language` (when provided) and `manifest_dir`.
pub(crate) fn run(suite: &str, language: Option<&FixtureLanguage<QuietKit>>, manifest_dir: &str) {
    match suite {
        "replay" => assert_eq!(
            replay::run(manifest_dir).map_err(|err| err.to_string()),
            Ok(()),
            "provider replay must match its capture"
        ),
        "conformance" => {
            if let Some(linked) = language {
                conformance::conformance(linked, manifest_dir);
            } else {
                let linked = FixtureLanguage::linked(QuietKit);
                assert!(
                    linked.is_ok(),
                    "python language should link cleanly: {:?}",
                    linked.err()
                );
                if let Ok(linked) = linked {
                    conformance::conformance(&linked, manifest_dir);
                }
            }
        }
        "allocation" => {
            if let Some(linked) = language {
                allocation::allocations_of_linked(linked, manifest_dir);
            } else {
                let linked = FixtureLanguage::linked(QuietKit);
                assert!(
                    linked.is_ok(),
                    "python language should link cleanly: {:?}",
                    linked.err()
                );
                if let Ok(linked) = linked {
                    allocation::allocations_of_linked(&linked, manifest_dir);
                }
            }
        }
        "routes" => routes::run(),
        "numbered" => numbered::run(),
        "points" => points::run(),
        other => assert!(other.is_empty(), "unknown integration test suite `{other}`"),
    }
}
