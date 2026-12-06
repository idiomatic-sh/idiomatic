// Decode and size-check the recorded table workload before each timed sample.
use ryo_replay::{Capture, OperationId, ReplayError};

/// Decode the versioned capture into the case's declared input and expected results.
pub(crate) fn fixture<T>(capture: &Capture) -> Result<T, ReplayError>
where
    T: serde::de::DeserializeOwned,
{
    let bytes = capture
        .file("django-index.bin")?
        .strip_prefix(b"RYOREPL1")
        .ok_or_else(|| ReplayError::new("unknown Django capture version"))?;
    serde_json::from_slice(bytes).map_err(|error| ReplayError::new(error.to_string()))
}

/// Reject a truncated or extended capture before timing the advertised batch.
pub(crate) fn check_count(
    capture: &Capture,
    operation: OperationId,
    actual: usize,
) -> Result<(), ReplayError> {
    let expected = capture.operation_count(operation)?;
    if usize::try_from(expected) != Ok(actual) {
        return Err(ReplayError::new(format!(
            "expected {expected} operations, capture contains {actual}"
        )));
    }
    Ok(())
}
