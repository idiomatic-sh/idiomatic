//! The `language` service: free functions named by verb over the domain's types, with no IO and no ports. It says which files are
//! CSS.

use super::constants::EXTENSION;
use ryo_language::{Recognition, SourcePath};

/// Whether `path` names a CSS file: one ending in `.css`, in any case.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn reads(path: SourcePath<'_>) -> Recognition {
    let raw: &str = path.into();
    let ending = raw
        .len()
        .checked_sub(EXTENSION.len())
        .and_then(|from| raw.get(from..));
    if ending.is_some_and(|suffix| suffix.eq_ignore_ascii_case(EXTENSION)) {
        Recognition::Reads
    } else {
        Recognition::Declines
    }
}
