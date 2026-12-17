//! Static contract for reporting original read errors on missing closed-project contributions.

use ryo_language::author::types::{FilePath};
use ryo_language::author::types::{RootPath};
use ryo_language::author::types::{ToolMessage};

/// Reports why a repository inventory slot lacked a contribution during closed collection.
pub trait MissingServicePort: Send + Sync {
    /// Returns the original open failure message for `path` under `root`, or `"cannot read the file"`
    /// when a late open succeeds.
    fn missing_contribution(&self, root: &RootPath, path: &FilePath) -> ToolMessage;
}
