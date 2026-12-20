//! The `add` service: local free-function helpers, private to this use case.

use super::errors::AddError;
use crate::outbound::repository::interface::FoundRepository;
use tastemaker_values::domain::definitions::types::LoadedWorkspace;
use tastemaker_values::domain::paths::service::join;
use tastemaker_values::domain::paths::types::{PathText, RepoPath};
use tastemaker_values::domain::variables::service as variables;

/// Where the entry applies, `at` given from where the command ran: relative to the workspace's directory, as every path
/// of its file is, and the workspace's own directory written `.`, since an empty include reaches nothing.
///
/// # Errors
///
/// `InvalidPath` when `at` is rooted or climbs above the repository root.
pub(super) fn entry_path(
    found: &dyn FoundRepository,
    at: PathText<'_>,
) -> Result<RepoPath, AddError> {
    let Ok(at) = join(found.start(), at) else {
        return Err(AddError::InvalidPath {
            path: at.0.to_owned(),
        });
    };
    let at = if found.workspace().0.is_empty() {
        at
    } else if at == found.workspace().clone() {
        RepoPath::default()
    } else {
        RepoPath(
            at.0.strip_prefix(&*format!("{}/", found.workspace().0))
                .map_or_else(|| at.0.clone(), Into::into),
        )
    };
    Ok(if at.0.is_empty() {
        RepoPath(tastemaker_values::domain::paths::constants::CURRENT.into())
    } else {
        at
    })
}

/// Apply the workspace variables before resolving local selectors.
pub(super) fn resolve_variables(workspace: &mut LoadedWorkspace) {
    variables::apply(
        &mut workspace.composition,
        &mut [
            &mut workspace.section.members,
            &mut workspace.section.rules_exclude,
        ],
    );
}
