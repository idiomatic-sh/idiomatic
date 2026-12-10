//! Telemetry contract for `ryo_python`: every `PythonPoint` enters and leaves paired and records
//! its associated measurement counts when exercised through `linked(kit)`.

/// Test support owned by this provider.
mod support;

#[test]
fn python_enters_every_point() {
    support::run("points", None, env!("CARGO_MANIFEST_DIR"));
}
