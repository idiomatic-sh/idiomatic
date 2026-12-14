//! Test support owned by this provider, shared cleanly across integration test binaries.

pub(crate) mod allocation;
pub(crate) mod conformance;
pub(crate) mod contract;

// The unit and integration modules share the same typed row definitions.
use self::contract as reading;

pub(crate) mod numbered;
pub(crate) mod points;
pub(crate) mod relations;
pub(crate) mod replay;
pub(crate) mod routes;
pub(crate) mod table_fill;

use contract::{FixtureLanguage, QuietKit};

/// Root of this provider's captured fixtures.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ManifestDir(pub(crate) &'static str);

/// Dispatch a provider check, returning the selected replay verdict unchanged.
///
/// # Errors
///
/// Returns a provider setup failure, a failed replay or an unknown check.
pub(crate) fn run(check: &str, root: ManifestDir) -> Result<(), String> {
    match check {
        "allocation" | "conformance" => {
            let language = FixtureLanguage::linked(QuietKit)
                .map_err(|error| format!("could not link the Python provider: {error:?}"))?;
            if check == "allocation" {
                allocation::allocations_of_linked(&language, root.0);
            } else {
                conformance::conformance(&language, root.0);
            }
            Ok(())
        }
        "replay" => replay::run(root.0).map_err(|error| error.to_string()),
        "routes" => {
            routes::run();
            Ok(())
        }
        "numbered" => {
            numbered::run();
            Ok(())
        }
        "points" => {
            points::run();
            Ok(())
        }
        _ => Err(format!("unknown provider check {check}")),
    }
}
