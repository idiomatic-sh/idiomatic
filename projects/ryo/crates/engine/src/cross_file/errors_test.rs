//! Tests covering every variant of `CrossFileError`.

use super::errors::CrossFileError;
use ryo_language::author::types::ToolMessage;

#[test]
fn covers_all_cross_file_error_variants() {
    let workers = CrossFileError::WorkersFailed;
    let memory = CrossFileError::MemoryRead(ToolMessage::from("resident read failed".to_owned()));

    for err in [&workers, &memory] {
        match err {
            CrossFileError::WorkersFailed => {
                assert_eq!(err.to_string(), "cross-file workers failed");
            }
            CrossFileError::MemoryRead(msg) => {
                assert_eq!(msg.as_ref(), "resident read failed");
                assert_eq!(err.to_string(), "resident read failed");
            }
        }
    }

    assert_ne!(workers, memory);
    assert_eq!(workers.clone(), CrossFileError::WorkersFailed);
    assert_eq!(
        memory.clone(),
        CrossFileError::MemoryRead(ToolMessage::from("resident read failed".to_owned()))
    );
}
