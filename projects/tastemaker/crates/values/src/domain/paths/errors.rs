//! The `paths` concept's failures.

/// Why a path cannot be placed beneath the repository root.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PathsError {
    /// The path is rooted or climbs above the repository root with `..`.
    #[error("`{path}` escapes the repository root")]
    EscapesRoot {
        /// The path as written.
        path: String,
    },
}
