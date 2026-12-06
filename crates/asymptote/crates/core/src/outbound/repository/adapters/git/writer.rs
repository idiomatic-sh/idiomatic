//! Serialize literal file names for Git's NUL-delimited index-info protocol.
use crate::outbound::repository::errors::RepositoryError;
use crate::outbound::repository::types::Printed;
use std::path::Path;

/// Prepare a stream of synthetic index entries. File contents are never read.
pub(super) fn filenames(
    top: &Path,
    files: &[std::path::PathBuf],
    object: &Printed,
) -> Result<std::fs::File, RepositoryError> {
    use std::io::{Seek as _, Write as _};
    let io_failure = |error: std::io::Error| RepositoryError::Failed {
        reason: error.to_string(),
    };
    let mut records = tempfile::tempfile().map_err(io_failure)?;
    for path in files {
        let mut absolute = std::path::PathBuf::new();
        for component in path.components() {
            if component == std::path::Component::ParentDir {
                let _: bool = absolute.pop();
            } else {
                absolute.push(component);
            }
        }
        let relative = absolute
            .strip_prefix(top)
            .map_err(|_| RepositoryError::Failed {
                reason: format!(
                    "file '{}' is outside repository '{}'",
                    path.display(),
                    top.display()
                ),
            })?;
        if relative.as_os_str().is_empty() {
            return Err(RepositoryError::Failed {
                reason: format!("expected a file below '{}'", top.display()),
            });
        }
        write!(records, "100644 {}\t", object.0.trim()).map_err(io_failure)?;
        let mut components = relative.components().peekable();
        while let Some(component) = components.next() {
            records
                .write_all(component.as_os_str().as_encoded_bytes())
                .map_err(io_failure)?;
            if components.peek().is_some() {
                records
                    .write_all(super::constants::SEPARATOR.as_bytes())
                    .map_err(io_failure)?;
            }
        }
        records.write_all(&[0]).map_err(io_failure)?;
    }
    records.rewind().map_err(io_failure)?;
    Ok(records)
}
