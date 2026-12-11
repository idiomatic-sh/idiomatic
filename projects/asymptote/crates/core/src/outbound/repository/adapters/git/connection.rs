//! One private Git checkout of a captured index, shared by every product in the staged check.

use std::path::Path;
use std::process::{Command, Output, Stdio};

use asymptote_values::domain::git::constants::{GIT, HOOK_VARIABLES, TOP_LEVEL};
use asymptote_values::domain::manifest::constants::MANIFEST;
use asymptote_values::domain::manifest::types::{Pathspec, ProductRoot};
use asymptote_values::domain::operations::types::Revision;
use asymptote_values::domain::violations::types::RepoPath;

use crate::outbound::repository::errors::RepositoryError;

use super::constants::{
    HEAD, INDEX, INDEX_FILE, LS_TREE, MANIFEST_GLOB, MANIFEST_RENAMES, NEGATIVE_ANSWER, PATHS,
    SEPARATOR,
};
use crate::outbound::repository::types::{
    GitArguments, GitQuery, MatchedTargets, Printed, Targets,
};
use asymptote_values::domain::git::constants::NOT_A_REPOSITORY;

/// Owns a temporary checkout until the last selected tool exits.
#[derive(Debug)]
pub struct StagedConnection {
    /// Temporary checkout; dropping the connection removes its files and writable Git metadata.
    checkout: std::sync::Arc<tempfile::TempDir>,
    /// Real repository root used only to map product names for display.
    source: std::path::PathBuf,
    /// The requested starting directory in the staged checkout.
    start: ProductRoot,
}

impl StagedConnection {
    /// Materialize a private checkout of the effective staged index.
    ///
    /// # Errors
    ///
    /// Returns the Git or filesystem error when a consistent snapshot cannot be prepared.
    pub fn open(
        start: &ProductRoot,
        on_signal: fn(Box<dyn Fn() + Send>),
    ) -> Result<Self, RepositoryError> {
        let here = dunce::canonicalize(&*start.0).map_err(failed)?;
        let source = dunce::canonicalize(super::schemas::index_path(
            &run(command(&here).args(TOP_LEVEL))?.stdout,
        )?)
        .map_err(failed)?;
        let relative = here.strip_prefix(&source).map_err(failed)?;
        let index = effective_index(&source)?;
        let checkout = std::sync::Arc::new(tempfile::tempdir().map_err(failed)?);
        let interrupted = std::sync::Arc::clone(&checkout);
        on_signal(Box::new(move || {
            // The registration keeps this checkout alive until normal or signalled teardown has the
            // shutdown lock. A weak reference could disappear while the last owner was still deleting.
            std::fs::remove_dir_all(interrupted.path()).unwrap_or_default();
        }));
        let snapshot = checkout.path();
        drop(run(command(&source)
            .args(super::constants::SHARED_CLONE)
            .arg(&source)
            .arg(snapshot))?);
        // Copy the real index before asking Git to write its tree. Git may otherwise update the index's cache-tree
        // extension even though the staged files themselves are unchanged.
        let private_index = snapshot.join(super::constants::COPIED_INDEX);
        match std::fs::copy(index, &private_index) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(failed(error)),
        }
        let tree = run(command(&source)
            .arg(super::constants::WRITE_TREE)
            .env(INDEX_FILE, &private_index)
            .env(
                super::constants::OBJECT_DIRECTORY,
                snapshot.join(super::constants::CLONE_OBJECTS),
            ))?;
        let tree = std::str::from_utf8(&tree.stdout)
            .map_err(failed)?
            .trim_end();
        drop(run(command(snapshot)
            .args(super::constants::CHECKOUT_TREE)
            .arg(tree))?);
        // The private repository has its own native index and HEAD. Tools cannot accidentally push to the
        // developer checkout as origin. Git objects are shared read-only through the clone's alternates.
        drop(run(
            command(snapshot).args(super::constants::REMOVE_SOURCE_REMOTE)
        )?);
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

    /// The private build output directory, shared only by tools checking this index.
    #[must_use]
    pub fn artifacts(&self) -> std::path::PathBuf {
        self.checkout
            .path()
            .join(super::constants::STAGED_ARTIFACTS)
    }

    /// The product name to report outside this temporary checkout.
    ///
    /// # Errors
    ///
    /// Returns an error if a reported root is outside the snapshot.
    pub fn original(&self, staged: &ProductRoot) -> Result<ProductRoot, RepositoryError> {
        let path = dunce::canonicalize(&*staged.0).map_err(failed)?;
        let snapshot = dunce::canonicalize(self.checkout.path()).map_err(failed)?;
        let relative = path.strip_prefix(snapshot).map_err(failed)?;
        Ok(ProductRoot(
            self.source.join(relative).to_string_lossy().into(),
        ))
    }
}

/// A repository-local Git command that cannot inherit an index from the enclosing commit hook.
fn command(directory: &Path) -> Command {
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

/// Ask Git for the active index in the invoking process's directory. A hook may supply an index relative to
/// that directory, even when this product or its requested `--root` lives elsewhere.
fn effective_index(top: &Path) -> Result<std::path::PathBuf, RepositoryError> {
    let directory = top.join(super::constants::GIT_METADATA);
    let directory = directory.to_string_lossy();
    let args = [super::constants::GIT_DIRECTORY, &directory]
        .into_iter()
        .chain(INDEX)
        .collect();
    let root = ProductRoot(top.to_string_lossy().into());
    let output = completed(&root, &GitArguments(args), None, GitQuery::HookIndex)?;
    super::schemas::index_path(&output.stdout)
}

/// The finished run of `git <arguments>` over the index file `index`, when it succeeds.
pub(super) fn completed(
    root: &ProductRoot,
    arguments: &GitArguments<'_>,
    index: Option<&Path>,
    query: GitQuery,
) -> Result<Output, RepositoryError> {
    completed_with_input(root, arguments, index, query, Stdio::null())
}

/// Runs a Git query with one explicit input stream.
pub(super) fn completed_with_input(
    root: &ProductRoot,
    arguments: &GitArguments<'_>,
    index: Option<&Path>,
    query: GitQuery,
    input: Stdio,
) -> Result<Output, RepositoryError> {
    // A hook's variables are removed before the index file is set, which is one of them.
    let literal =
        (index.is_some() && query == GitQuery::Command).then_some(super::constants::LITERAL);
    let mut git = Command::new(GIT);
    if query != GitQuery::HookIndex {
        let _: &mut Command = git.current_dir(Path::new(&*root.0));
    }
    let output = HOOK_VARIABLES
        .iter()
        .copied()
        .filter(|variable| query != GitQuery::HookIndex || *variable != INDEX_FILE)
        .chain(super::constants::PATHSPEC_VARIABLES)
        .fold(
            git.args(literal).args(&arguments.0).stdin(input),
            |command, variable| command.env_remove(variable),
        )
        .envs(index.map(|index| (INDEX_FILE, index)))
        .output()
        .map_err(|error| RepositoryError::Failed {
            reason: error.to_string(),
        })?;
    if output.status.success()
        || (query == GitQuery::TargetDiff && output.status.code() == Some(NEGATIVE_ANSWER))
    {
        return Ok(output);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains(NOT_A_REPOSITORY) {
        return Err(RepositoryError::NotARepository {
            location: root.0.to_string(),
        });
    }
    Err(RepositoryError::Failed {
        reason: stderr.trim().to_owned(),
    })
}

/// What `git <arguments>` printed in the product's directory, or why it failed.
pub(super) fn git(
    root: &ProductRoot,
    arguments: &GitArguments<'_>,
) -> Result<Printed, RepositoryError> {
    git_over(root, arguments, None)
}

/// What `git <arguments>` printed over the index file `index`, the repository's own when none.
pub(super) fn git_over(
    root: &ProductRoot,
    arguments: &GitArguments<'_>,
    index: Option<&Path>,
) -> Result<Printed, RepositoryError> {
    let output = completed(root, arguments, index, GitQuery::Command)?;
    Ok(Printed(String::from_utf8_lossy(&output.stdout).into()))
}

/// The product's directory at an older revision, when Git recognizes its workspace manifest as renamed.
pub(super) fn previous_prefix(
    top: &ProductRoot,
    revision: &Revision,
    relative: &RepoPath,
    prefix: &Pathspec,
) -> Result<Option<Pathspec>, RepositoryError> {
    let manifest = format!("{}{SEPARATOR}{MANIFEST}", relative.0);
    let args = GitArguments(
        MANIFEST_RENAMES
            .iter()
            .copied()
            .chain([&*revision.0, HEAD, PATHS, MANIFEST_GLOB])
            .collect(),
    );
    Ok(super::schemas::renames(&git(top, &args)?.0)
        .into_iter()
        .find(|rename| *rename.to.0 == manifest)
        .map(|rename| {
            rename.from.0.rsplit_once(SEPARATOR).map_or_else(
                || prefix.clone(),
                |(parent, _)| Pathspec(format!("{parent}{SEPARATOR}{}", prefix.0).into()),
            )
        }))
}

/// The historical files in a directory, in the path namespace of Git's current directory.
pub(super) fn tree(
    root: &ProductRoot,
    revision: &Revision,
    prefix: &Pathspec,
) -> Result<Vec<RepoPath>, RepositoryError> {
    let arguments = GitArguments(
        LS_TREE
            .iter()
            .copied()
            .chain([&*revision.0, PATHS, &*prefix.0])
            .collect(),
    );
    Ok(super::schemas::paths(&git(root, &arguments)?.0))
}

/// Ask Git's pathspec engine whether each distinct manifest glob matches any changed path.
pub(super) fn selected_targets(
    root: &ProductRoot,
    targets: &Targets,
    prefix: &GitArguments<'_>,
    index: Option<&Path>,
    query: GitQuery,
) -> Result<Targets, RepositoryError> {
    let mut matched = Targets::default();
    for target in &targets.0 {
        let glob = format!(":(glob){}", target.0);
        let args = prefix
            .0
            .iter()
            .copied()
            .chain([PATHS, glob.as_str()])
            .collect();
        let output = completed(root, &GitArguments(args), index, query)?;
        if !output.stdout.is_empty() || !output.status.success() {
            let _inserted = matched.0.insert(target.clone());
        }
    }
    Ok(matched)
}

/// Ask Git's pathspec engine for the first matched file path of each matching manifest glob.
pub(super) fn selected_target_paths(
    root: &ProductRoot,
    targets: &Targets,
    prefix: &GitArguments<'_>,
    index: Option<&Path>,
) -> Result<MatchedTargets, RepositoryError> {
    let mut matched = MatchedTargets::default();
    for target in &targets.0 {
        let glob = format!(":(glob){}", target.0);
        let args = prefix
            .0
            .iter()
            .copied()
            .chain([PATHS, glob.as_str()])
            .collect();
        let output = completed(root, &GitArguments(args), index, GitQuery::TargetPaths)?;
        if let Some(first) = super::schemas::paths(&String::from_utf8_lossy(&output.stdout))
            .into_iter()
            .next()
        {
            let _inserted = matched.0.insert(target.clone(), first);
        }
    }
    Ok(matched)
}
