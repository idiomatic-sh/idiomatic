//! Local integration-test support owned by `idiomatic-sh-ryo-typescript`.
use self::tables_fake as reading;
mod allocation;
mod conformance;
pub(crate) mod contract;

// The unit and integration modules share the same typed row definitions.

mod growth;
mod numbered;
mod points;
pub(crate) mod relations;
pub(crate) mod replay;
mod routes;
mod tables_fake;

/// Manifest directory wrapper matching the language conformance and allocation templates.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ManifestDir(pub(crate) &'static str);

/// Dispatches one integration-test check by target name so every support module stays live.
///
/// # Errors
///
/// Returns a descriptive failure message if any integration check fails.
pub(crate) fn run(target: &str, manifest_dir: ManifestDir) -> Result<(), String> {
    match target {
        "replay" => replay::run(manifest_dir.0).map_err(|err| err.to_string()),
        "allocation" => allocation::check_allocations(manifest_dir.0),
        "conformance" => conformance::run(manifest_dir.0),
        "growth" => growth::run(manifest_dir.0),
        "numbered" => numbered::run(manifest_dir.0),
        "points" => points::run(manifest_dir.0),
        "routes" => routes::run(manifest_dir.0),
        other => Err(format!("unknown integration test target: {other}")),
    }
}

#[path = "support/provider/factory.rs"]
mod wiring;

#[path = "support/provider/fixtures.rs"]
pub(crate) mod observe;
