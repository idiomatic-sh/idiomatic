//! One private Git checkout of a captured index, shared by every product in the staged check.

use std::path::Path;
use std::process::{Command, Output, Stdio};

use asymptote_values::domain::git::constants::{GIT, HOOK_VARIABLES, TOP_LEVEL};
use asymptote_values::domain::manifest::types::ProductRoot;

use crate::outbound::repository::errors::RepositoryError;

use crate::outbound::repository::types::StagedSnapshot;

impl StagedSnapshot {
    /// Materialize the effective index without checking out, refreshing or locking the developer's index.
    pub(crate) fn open(start: &ProductRoot) -> Result<Self, RepositoryError> {
        let here = Path::new(&*start.0).canonicalize().map_err(failed)?;
        let source = super::schemas::index_path(&run(git(&here).args(TOP_LEVEL))?.stdout)?
            .canonicalize()
            .map_err(failed)?;
        let relative = here.strip_prefix(&source).map_err(failed)?;
        let index = super::adapter::effective_index(&source)?;
        let checkout = tempfile::tempdir().map_err(failed)?;
        let snapshot = checkout.path();
        drop(run(git(&source)
            .args([
                "clone",
                "--quiet",
                "--local",
                "--shared",
                "--no-checkout",
                "--",
            ])
            .arg(&source)
            .arg(snapshot))?);
        // Copy the real index before asking Git to write its tree. Git may otherwise update the index's cache-tree
        // extension even though the staged files themselves are unchanged.
        let private_index = snapshot.join(".git/asymptote-source-index");
        match std::fs::copy(index, &private_index) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(failed(error)),
        }
        let tree = run(git(&source)
            .arg("write-tree")
            .env("GIT_INDEX_FILE", &private_index)
            .env("GIT_OBJECT_DIRECTORY", snapshot.join(".git/objects")))?;
        let tree = std::str::from_utf8(&tree.stdout)
            .map_err(failed)?
            .trim_end();
        drop(run(git(snapshot).args([
            "read-tree",
            "--reset",
            "-u",
            tree,
        ]))?);
        // The private repository has its own native index and HEAD. Tools cannot accidentally push to the
        // developer checkout as origin. Git objects are shared read-only through the clone's alternates.
        drop(run(git(snapshot).args([
            "config",
            "--unset",
            "remote.origin.url",
        ]))?);
        let staged_start = ProductRoot(snapshot.join(relative).to_string_lossy().into());
        Ok(Self {
            checkout,
            source,
            start: staged_start,
        })
    }

    /// Starting directory for staged manifest discovery and commands.
    #[must_use]
    pub const fn start(&self) -> &ProductRoot {
        &self.start
    }

    /// The product name to report outside this temporary checkout.
    ///
    /// # Errors
    ///
    /// Returns an error if a reported root is outside the snapshot.
    pub fn original(&self, staged: &ProductRoot) -> Result<ProductRoot, RepositoryError> {
        let path = Path::new(&*staged.0).canonicalize().map_err(failed)?;
        let snapshot = self.checkout.path().canonicalize().map_err(failed)?;
        let relative = path.strip_prefix(snapshot).map_err(failed)?;
        Ok(ProductRoot(
            self.source.join(relative).to_string_lossy().into(),
        ))
    }
}

/// A repository-local Git command that cannot inherit an index from the enclosing commit hook.
fn git(directory: &Path) -> Command {
    let mut cmd = Command::new(GIT);
    let _: &mut Command = cmd.current_dir(directory).stdin(Stdio::null());
    for variable in HOOK_VARIABLES {
        let _: &mut Command = cmd.env_remove(variable);
    }
    cmd
}

/// A snapshot is only usable after every Git command completed successfully.
fn run(command: &mut Command) -> Result<Output, RepositoryError> {
    let output = command.output().map_err(failed)?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(failed(String::from_utf8_lossy(&output.stderr).trim_end()))
    }
}

/// An actionable error in preparing or mapping a staged checkout.
fn failed(error: impl std::fmt::Display) -> RepositoryError {
    RepositoryError::Failed {
        reason: format!("could not prepare the staged snapshot: {error}"),
    }
}
