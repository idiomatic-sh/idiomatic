//! The `language` service: free functions named by verb over the domain's types, with no IO and
//! no ports. It says which files are Markdown.

use super::constants::EXTENSIONS;
use ryo_language::{Recognition, SourcePath};

/// Whether `path` names a Markdown file: one ending in `.md` or `.markdown`.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn reads(path: SourcePath<'_>) -> Recognition {
    if EXTENSIONS
        .iter()
        .any(|extension| path.as_ref().ends_with(extension))
    {
        Recognition::Reads
    } else {
        Recognition::Declines
    }
}
