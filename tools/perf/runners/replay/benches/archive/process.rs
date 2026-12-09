//! Filesystem and child-process boundaries for isolated archive builds.

use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
};
/// Exclusively claim a new destination, refusing an existing output directory.
pub(super) fn claim(path: &Path) -> io::Result<()> {
    std::fs::DirBuilder::new().create(path)
}

/// Run a build step and preserve the failing command in errors.
pub(super) fn success(command: &mut Command) -> io::Result<()> {
    let status = command.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{command:?}: {status}")))
    }
}

/// Create a private build directory atomically even when an earlier process left a directory.
pub(super) fn temporary(parent: &Path) -> io::Result<PathBuf> {
    for sequence in 0_u64.. {
        let path = parent.join(format!("ryo-tree-price-{}-{sequence}", std::process::id()));
        match claim(&path) {
            Ok(()) => return Ok(path),
            Err(problem) if problem.kind() == io::ErrorKind::AlreadyExists => {}
            Err(problem) => return Err(problem),
        }
    }
    Err(io::Error::other(
        "exhausted private build directory numbers",
    ))
}
