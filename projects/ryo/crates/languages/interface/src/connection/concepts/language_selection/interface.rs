//! Collection-level language recognition.
use crate::author::types::SourcePath;
use crate::connection::concepts::vocabulary::types::SkippedDirectory;
use crate::connection::types::Recognition;
use ryo_relations::LanguageName;
use std::collections::BTreeMap;

/// Recognize source paths and expose directory exclusions in registration order.
pub trait LanguageSelection {
    /// Check whether at least one linked language reads the path.
    #[must_use = "use the source path recognition result"]
    fn reads(&self, path: SourcePath<'_>) -> Recognition;
    /// Collect skipped directory names and the languages which declare each exclusion.
    #[must_use = "use the linked languages' directory exclusions"]
    fn skipped(&self) -> BTreeMap<SkippedDirectory, Vec<&LanguageName>>;
}
