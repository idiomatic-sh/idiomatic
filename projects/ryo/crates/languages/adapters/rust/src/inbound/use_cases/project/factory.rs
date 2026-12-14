//! Bind Rust's project services to the selected link state.

use super::use_case::{ProjectPorts, ProjectUseCaseImpl};
use crate::domain::link_state::interface::LinkState;

/// Construct the project use case with the caller's environment and numbering policy.
pub(crate) fn new(
    env: impl ProjectPorts,
    listing: impl LinkState,
) -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = crate::domain::links::types::Linked,
    PerFile = ryo_language::NoPerFileProject,
> {
    ProjectUseCaseImpl::new(env, listing)
}
