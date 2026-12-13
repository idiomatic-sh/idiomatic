//! Collection-level selection and grammar export.
use super::types::Languages;
use crate::author::types::SourcePath;
use crate::connection::concepts::vocabulary::types::SkippedDirectory;
use crate::connection::types::Recognition;
use ryo_relations::{KindVocabularies, LanguageName};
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

/// Collect the ordered vocabulary tables on a shared language worker.
pub trait LinkedVocabularies<I>: Send + Sync {
    /// Preserve each grammar's slots in registration order.
    fn collect(&self, languages: &Languages<I>) -> KindVocabularies;
}
