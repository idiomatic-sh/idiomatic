//! The repository port, implemented with the git command line: one engine for every question, so the renames it
//! carries records through are the ones git itself reports, and nothing else of git is linked.

use std::path::Path;
use std::process::{Command, Stdio};

use super::constants::{
    AT_PATH, CACHED, DIFF, DIFF_TARGET, END, HEAD, INDEX, INDEX_FILE, INTENT_TO_ADD, LOG_ADDED,
    LOG_RENAMES, LS_FILES, LS_TREE, MERGE_BASE, NEGATIVE_ANSWER, PATHS, PEEL, RANGE, REV_PARSE,
    SEPARATOR, SHOW, UNTRACKED,
};
use super::schemas::{history, introductions, is_object_id, paths, renames};
use super::settings::RepositoryGitSettings;
use crate::outbound::repository::errors::RepositoryError;
use crate::outbound::repository::interface::RepositoryPort;
use crate::outbound::repository::types::{
    Files, GitArguments, GitQuery, Introductions, Printed, RenameHistory, Renames, Targets,
    TrackedFile, TrackedFiles, Worktree,
};
use asymptote_values::domain::git::constants::{GIT, HOOK_VARIABLES, NOT_A_REPOSITORY, TOP_LEVEL};
use asymptote_values::domain::inputs::service::beneath;
use asymptote_values::domain::manifest::types::{Pathspec, ProductRoot};
use asymptote_values::domain::operations::types::{OperationText, Revision};
use asymptote_values::domain::renames::types::{Head, HistoryStart};
use asymptote_values::domain::violations::types::RepoPath;

/// The git repository adapter.
#[derive(Debug)]
pub(crate) struct RepositoryGitAdapter {
    /// The working tree the edge listed.
    pub settings: RepositoryGitSettings,
}

impl RepositoryGitAdapter {
    /// The adapter over the product at `root` and `worktree`, the working tree the edge listed once.
    pub(crate) const fn new(
        root: ProductRoot,
        worktree: Result<Worktree, RepositoryError>,
    ) -> Self {
        Self {
            settings: RepositoryGitSettings {
                root,
                worktree,
                hook_index: std::sync::OnceLock::new(),
            },
        }
    }
}

/// Ask Git for the active index in the invoking process's directory. A hook may supply an index relative to
/// that directory, even when this product or its requested `--root` lives elsewhere.
fn hook_index(settings: &RepositoryGitSettings) -> Result<&Path, RepositoryError> {
    settings
        .hook_index
        .get_or_init(|| {
            let worktree = settings.worktree.as_ref().map_err(Clone::clone)?;
            let directory = worktree.top.join(super::constants::GIT_METADATA);
            let directory = directory.to_string_lossy();
            let args = [super::constants::GIT_DIRECTORY, &directory]
                .into_iter()
                .chain(INDEX)
                .collect();
            let output = completed(
                &settings.root,
                &GitArguments(args),
                None,
                GitQuery::HookIndex,
            )?;
            super::schemas::index_path(&output.stdout)
        })
        .as_deref()
        .map_err(Clone::clone)
}

/// Every file of the working tree of the repository `start` is in, listed once from its top: two git commands for
/// every product in it.
fn listed(start: &ProductRoot) -> Result<Worktree, RepositoryError> {
    let top = git(start, &GitArguments(TOP_LEVEL.to_vec()))?;
    let top = std::path::PathBuf::from(top.0.trim());
    let at = ProductRoot(top.display().to_string().into());
    let mut files = paths(&git(&at, &GitArguments(LS_FILES.to_vec()))?.0);
    files.sort();
    files.dedup();
    Ok(Worktree { top, files })
}

/// The path of the product at `root` from the repository's top `top`.
fn from_top(root: &ProductRoot, top: &Path) -> Result<RepoPath, RepositoryError> {
    let canonical =
        Path::new(&*root.0)
            .canonicalize()
            .map_err(|error| RepositoryError::Failed {
                reason: error.to_string(),
            })?;
    // Both sides canonical: git prints its top in its own form (on Windows `C:/Users/...`), never a short name or a
    // link, which the product's root may be written in.
    let top = top
        .canonicalize()
        .map_err(|error| RepositoryError::Failed {
            reason: error.to_string(),
        })?;
    let beneath = canonical
        .strip_prefix(&top)
        .map_err(|error| RepositoryError::Failed {
            reason: format!("`{}` is not beneath `{}`: {error}", root.0, top.display()),
        })?;
    Ok(RepoPath(
        beneath
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(SEPARATOR)
            .into(),
    ))
}

/// What `git <arguments>` printed in the product's directory, or why it failed.
fn git(root: &ProductRoot, arguments: &GitArguments<'_>) -> Result<Printed, RepositoryError> {
    git_over(root, arguments, None)
}

/// What `git <arguments>` printed over the index file `index`, the repository's own when none.
fn git_over(
    root: &ProductRoot,
    arguments: &GitArguments<'_>,
    index: Option<&Path>,
) -> Result<Printed, RepositoryError> {
    let output = completed(root, arguments, index, GitQuery::Command)?;
    Ok(Printed(String::from_utf8_lossy(&output.stdout).into()))
}

/// Runs `git <arguments>` over the index file `index` for its effect alone: nothing it prints is wanted.
fn applied(
    root: &ProductRoot,
    arguments: &GitArguments<'_>,
    index: &Path,
) -> Result<(), RepositoryError> {
    // The run's output is std's record of it; only that it succeeded counts.
    drop(completed(root, arguments, Some(index), GitQuery::Command)?);
    Ok(())
}

/// The finished run of `git <arguments>` over the index file `index`, when it succeeds.
fn completed(
    root: &ProductRoot,
    arguments: &GitArguments<'_>,
    index: Option<&Path>,
    query: GitQuery,
) -> Result<std::process::Output, RepositoryError> {
    completed_with_input(root, arguments, index, query, Stdio::null())
}

/// Runs a Git query with one explicit input stream.
fn completed_with_input(
    root: &ProductRoot,
    arguments: &GitArguments<'_>,
    index: Option<&Path>,
    query: GitQuery,
    input: Stdio,
) -> Result<std::process::Output, RepositoryError> {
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

/// The commit `revision` names, when it names one.
fn commit(root: &ProductRoot, revision: &Revision) -> Result<Option<Revision>, RepositoryError> {
    let peeled = format!("{}{PEEL}", revision.0);
    match git(
        root,
        &GitArguments(REV_PARSE.iter().copied().chain([&*peeled]).collect()),
    ) {
        Ok(id) if is_object_id(id.0.trim()) => Ok(Some(Revision(id.0.trim().into()))),
        Ok(_) | Err(RepositoryError::Failed { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

/// The commit `revision` names, refused when it names none.
fn known(root: &ProductRoot, revision: &Revision) -> Result<Revision, RepositoryError> {
    commit(root, revision)?.ok_or_else(|| RepositoryError::UnknownRevision {
        revision: revision.0.to_string(),
    })
}

/// Ask Git's pathspec engine about each distinct manifest glob.
fn selected_targets(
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
            let _: bool = matched.0.insert(target.clone());
        }
    }
    Ok(matched)
}

/// A one-use index contains exactly the paths the caller supplied, even for a deleted or ignored file.
/// It stores names only; no file contents or objects are written to the repository.
fn explicit_index(
    top: &Path,
    files: &[std::path::PathBuf],
    index: &Path,
) -> Result<(), RepositoryError> {
    let at = ProductRoot(top.to_string_lossy().into_owned().into());
    let object = git(&at, &GitArguments(super::constants::EMPTY_BLOB.to_vec()))?;
    let records = super::writer::filenames(top, files, &object)?;
    drop(completed_with_input(
        &at,
        &GitArguments(super::constants::LOAD_FILENAMES.to_vec()),
        Some(index),
        GitQuery::Command,
        records.into(),
    )?);
    Ok(())
}

/// Wrap an I/O error from building the temporary selection index.
fn io_failure(error: std::io::Error) -> RepositoryError {
    RepositoryError::Failed {
        reason: error.to_string(),
    }
}

impl RepositoryPort for RepositoryGitAdapter {
    fn worktree(&self) -> Result<Worktree, RepositoryError> {
        listed(&self.settings.root)
    }

    fn head(&self) -> Result<Head, RepositoryError> {
        let root = &self.settings.root;
        match commit(root, &Revision(HEAD.into())) {
            Ok(Some(revision)) => Ok(Head::Commit(revision)),
            Ok(None) | Err(RepositoryError::NotARepository { .. }) => Ok(Head::Detached),
            Err(error) => Err(error),
        }
    }

    fn commit(&self, revision: &Revision) -> Result<Revision, RepositoryError> {
        let root = &self.settings.root;
        known(root, revision)
    }

    fn merge_base(&self, one: &Revision, other: &Revision) -> Result<Revision, RepositoryError> {
        let root = &self.settings.root;
        let one = known(root, one)?;
        let other = known(root, other)?;
        match git(root, &GitArguments(vec![MERGE_BASE, &one.0, &other.0])) {
            Ok(base) if is_object_id(base.0.trim()) => Ok(Revision(base.0.trim().into())),
            Ok(_) | Err(RepositoryError::Failed { .. }) => Err(RepositoryError::UnknownRevision {
                revision: other.0.to_string(),
            }),
            Err(error) => Err(error),
        }
    }

    fn matching_targets(
        &self,
        changes: &crate::outbound::repository::types::ChangedPaths,
        targets: &Targets,
    ) -> Result<Targets, RepositoryError> {
        use crate::outbound::repository::types::ChangedPaths;
        let root = &self.settings.root;
        // Local preparations are scoped to this request; each manifest glob is asked once.
        let scratch;
        let mut arguments = DIFF_TARGET.to_vec();
        let empty;
        let index = match changes {
            ChangedPaths::Files(files) => {
                scratch = tempfile::tempdir().map_err(io_failure)?;
                let index = scratch.path().join(super::constants::SCRATCH_INDEX);
                let top = &self.settings.worktree.as_ref().map_err(Clone::clone)?.top;
                explicit_index(top, files, &index)?;
                return selected_targets(
                    root,
                    targets,
                    &GitArguments(super::constants::SELECT_FILES.to_vec()),
                    Some(&index),
                    GitQuery::TargetPaths,
                );
            }
            ChangedPaths::WorkingTree => {
                scratch = tempfile::tempdir().map_err(io_failure)?;
                let index = scratch.path().join(super::constants::SCRATCH_INDEX);
                let current = git(root, &GitArguments(INDEX.to_vec()))?;
                let current = Path::new(current.0.trim_end());
                if current.is_file() {
                    let _: u64 = std::fs::copy(current, &index).map_err(io_failure)?;
                }
                let top = &self.settings.worktree.as_ref().map_err(Clone::clone)?.top;
                let at = ProductRoot(top.to_string_lossy().into_owned().into());
                applied(&at, &GitArguments(INTENT_TO_ADD.to_vec()), &index)?;
                if let Some(revision) = commit(root, &Revision(HEAD.into()))? {
                    empty = revision.0;
                } else {
                    empty = git(root, &GitArguments(super::constants::EMPTY_TREE.to_vec()))?.0;
                }
                arguments.push(empty.trim());
                Some(index)
            }
            ChangedPaths::Staged => {
                arguments.push(CACHED);
                Some(hook_index(&self.settings)?.to_owned())
            }
            ChangedPaths::Commits {
                merge_base, head, ..
            } => {
                arguments.extend([&*merge_base.0, &*head.0]);
                None
            }
        };
        selected_targets(
            root,
            targets,
            &GitArguments(arguments),
            index.as_deref(),
            GitQuery::TargetDiff,
        )
    }

    fn renames_to_worktree(&self, from: &Revision) -> Result<Renames, RepositoryError> {
        let root = &self.settings.root;
        // Moving a file with `mv` is a rename before `git add` says so. Git's diff reads only the paths its index
        // holds, so the untracked files are added, intent-to-add, to a copy of the index the diff then reads; the
        // repository's own index is never written.
        let arguments = GitArguments(DIFF.iter().copied().chain([&*from.0]).collect());
        if git(root, &GitArguments(UNTRACKED.to_vec()))?.0.is_empty() {
            return Ok(Renames(renames(&git(root, &arguments)?.0)));
        }
        let failed = |error: std::io::Error| RepositoryError::Failed {
            reason: error.to_string(),
        };
        let index = git(root, &GitArguments(INDEX.to_vec()))?;
        let index = Path::new(index.0.trim_end_matches('\n'));
        let copy = tempfile::NamedTempFile::new().map_err(failed)?;
        if index.is_file() {
            let _: u64 = std::fs::copy(index, copy.path()).map_err(failed)?;
        }
        applied(root, &GitArguments(INTENT_TO_ADD.to_vec()), copy.path())?;
        Ok(Renames(renames(
            &git_over(root, &arguments, Some(copy.path()))?.0,
        )))
    }

    fn rename_history(
        &self,
        from: &HistoryStart,
        to: &Revision,
    ) -> Result<RenameHistory, RepositoryError> {
        let root = &self.settings.root;
        let range = match from {
            HistoryStart::Beginning => to.0.to_string(),
            HistoryStart::After(revision) => format!("{}{RANGE}{}", known(root, revision)?.0, to.0),
        };
        history(
            &git(
                root,
                &GitArguments(LOG_RENAMES.iter().copied().chain([&*range]).collect()),
            )?
            .0,
        )
        .map(RenameHistory)
    }

    fn introductions(
        &self,
        to: &Revision,
        prefix: &Pathspec,
    ) -> Result<Introductions, RepositoryError> {
        let root = &self.settings.root;
        introductions(
            &git(
                root,
                &GitArguments(
                    LOG_ADDED
                        .iter()
                        .copied()
                        .chain([END, &*to.0, PATHS, &*prefix.0])
                        .collect(),
                ),
            )?
            .0,
        )
        .map(Introductions)
    }

    fn read_all_at(
        &self,
        revision: &Revision,
        prefix: &Pathspec,
    ) -> Result<TrackedFiles, RepositoryError> {
        let root = &self.settings.root;
        let revision = known(root, revision)?;
        let listed = git(
            root,
            &GitArguments(
                LS_TREE
                    .iter()
                    .copied()
                    .chain([&*revision.0, PATHS, &*prefix.0])
                    .collect(),
            ),
        )?;
        let mut files = Vec::new();
        for path in paths(&listed.0) {
            let at = format!("{}{AT_PATH}{}", revision.0, path.0);
            let text = git(root, &GitArguments(vec![SHOW, &at]))?;
            files.push(TrackedFile {
                path,
                text: OperationText(text.0),
            });
        }
        Ok(TrackedFiles(files))
    }

    fn files(&self, inputs: &[Pathspec]) -> Result<Files, RepositoryError> {
        let root = &self.settings.root;
        let worktree = self.settings.worktree.as_ref().map_err(Clone::clone)?;
        let base = from_top(root, &worktree.top)?;
        let mut files: Vec<RepoPath> = inputs
            .iter()
            .flat_map(|input| beneath(&worktree.files, &base, input))
            .collect();
        files.sort();
        files.dedup();
        Ok(Files(files))
    }
}
