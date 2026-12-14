//! Native TypeScript and JavaScript source paths.

use super::constants::EXTENSIONS;
use ryo_language::{Recognition, SourcePath};

/// Path to classify using only the provider's native extensions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativePath<'a>(pub SourcePath<'a>);

impl From<NativePath<'_>> for Recognition {
    fn from(path: NativePath<'_>) -> Self {
        let raw = <&str>::from(path.0);
        if EXTENSIONS.iter().any(|extension| raw.ends_with(extension)) {
            Self::Reads
        } else {
            Self::Declines
        }
    }
}
