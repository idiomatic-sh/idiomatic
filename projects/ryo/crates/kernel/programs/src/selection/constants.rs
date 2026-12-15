//! Stable construction points, including the persisted loader selection clock.
/// Assemble the load pipeline from configured collaborators.
pub(super) const LOADER: &str = "ryo_programs::selection::service::loader";
/// Assemble the owner-side binding pipeline.
pub(super) const BINDER: &str = "ryo_programs::selection::service::binder";
/// Assemble the program catalog codec.
pub(super) const SNAPSHOTS: &str = "ryo_programs::selection::service::snapshots";
