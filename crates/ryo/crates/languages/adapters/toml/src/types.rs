//! Measurement points emitted by the TOML language provider.

use crate::domain::language::constants::{POINT_WALK_FINISHED, POINT_WALK_SYNTAX};
use ryo_language::PointName;

/// Measuring points entered by the TOML language walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TomlPoint {
    /// Parsing TOML source text and writing the numbered file tree.
    WalkSyntax,
    /// Finalizing the file tree writer at the end of a file walk.
    WalkFinished,
}

impl From<TomlPoint> for PointName {
    fn from(point: TomlPoint) -> Self {
        match point {
            TomlPoint::WalkSyntax => Self::from(POINT_WALK_SYNTAX),
            TomlPoint::WalkFinished => Self::from(POINT_WALK_FINISHED),
        }
    }
}
