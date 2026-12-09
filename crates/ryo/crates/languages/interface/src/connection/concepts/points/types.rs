//! Measuring point identifiers and their stable `PointName` conversions.

use super::constants::{
    POINT_CONSUME, POINT_NAMED, POINT_NOTES, POINT_OPEN, POINT_OPEN_LAYER, POINT_PROJECT,
    POINT_PROJECT_ENTRIES, POINT_PROJECT_FILE_ENTRIES, POINT_PROJECT_FILE_ROWS,
    POINT_PROJECT_RESOLVE, POINT_TOKEN_WORDS, POINT_VOCABULARY, POINT_VOCABULARY_FREEZE,
    POINT_WALK, POINT_WALK_CLEAR, POINT_WALK_WRITER, fill_point_name,
};
#[cfg(test)]
use super::constants::{
    POINT_PROJECT_CONTEXT, POINT_PROJECT_MANIFEST, POINT_PROJECT_SPREAD, POINT_WALK_FINISHED,
    POINT_WALK_MODEL, POINT_WALK_RECOGNIZE, POINT_WALK_SYNTAX, POINT_WALK_TREE,
    projection_point_name,
};
use instrumentation::PointName;
use ryo_relations::Relation;

/// Stable measuring points entered by the language contract and services.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LanguagePoint {
    /// Reading a walk's static vocabulary once at link.
    Vocabulary,
    /// Freezing a walk's base fixed-name dictionary.
    VocabularyFreeze,
    /// Opening one worker's reader.
    Open,
    /// Opening one worker's per-file dictionary layers.
    OpenLayer,
    /// Walking one file through the numbered reader.
    Walk,
    /// Clearing a worker's per-file dictionary layers.
    WalkClear,
    /// Preparing the file tree writer for one file.
    WalkWriter,
    /// Parsing source syntax inside a walk.
    #[cfg(test)]
    WalkSyntax,
    /// Building the file tree inside a walk.
    #[cfg(test)]
    WalkTree,
    /// Building a language's file model inside a walk.
    #[cfg(test)]
    WalkModel,
    /// Recognizing a source path inside a walk.
    #[cfg(test)]
    WalkRecognize,
    /// Finishing the file tree writer inside a walk.
    #[cfg(test)]
    WalkFinished,
    /// Handing a walked file to the consumer.
    Consume,
    /// Building per-element token words for syntax-tree queries.
    TokenWords,
    /// Writing per-file project notes.
    Notes,
    /// Filling one catalog relation for a file.
    Fill(Relation),
    /// Filling declared named file-scope relations.
    Named,
    /// Projecting one native tree relation.
    #[cfg(test)]
    Projection(Relation),
    /// Reading a repository's project across linked languages.
    Project,
    /// Collecting project entry candidates across linked languages.
    ProjectEntries,
    /// Resolving manifests for one language.
    ProjectResolve,
    /// Reading one file's project rows.
    ProjectFileRows,
    /// Collecting one file's project entry candidates.
    ProjectFileEntries,
    /// Building project context inside a project read.
    #[cfg(test)]
    ProjectContext,
    /// Reading one manifest inside a project read.
    #[cfg(test)]
    ProjectManifest,
    /// Spreading project work across files.
    #[cfg(test)]
    ProjectSpread,
}

impl From<LanguagePoint> for PointName {
    fn from(point: LanguagePoint) -> Self {
        match point {
            LanguagePoint::Vocabulary => POINT_VOCABULARY,
            LanguagePoint::VocabularyFreeze => POINT_VOCABULARY_FREEZE,
            LanguagePoint::Open => POINT_OPEN,
            LanguagePoint::OpenLayer => POINT_OPEN_LAYER,
            LanguagePoint::Walk => POINT_WALK,
            LanguagePoint::WalkClear => POINT_WALK_CLEAR,
            LanguagePoint::WalkWriter => POINT_WALK_WRITER,
            #[cfg(test)]
            LanguagePoint::WalkSyntax => POINT_WALK_SYNTAX,
            #[cfg(test)]
            LanguagePoint::WalkTree => POINT_WALK_TREE,
            #[cfg(test)]
            LanguagePoint::WalkModel => POINT_WALK_MODEL,
            #[cfg(test)]
            LanguagePoint::WalkRecognize => POINT_WALK_RECOGNIZE,
            #[cfg(test)]
            LanguagePoint::WalkFinished => POINT_WALK_FINISHED,
            LanguagePoint::Consume => POINT_CONSUME,
            LanguagePoint::TokenWords => POINT_TOKEN_WORDS,
            LanguagePoint::Notes => POINT_NOTES,
            LanguagePoint::Fill(relation) => fill_point_name(relation),
            LanguagePoint::Named => POINT_NAMED,
            #[cfg(test)]
            LanguagePoint::Projection(relation) => projection_point_name(relation),
            LanguagePoint::Project => POINT_PROJECT,
            LanguagePoint::ProjectEntries => POINT_PROJECT_ENTRIES,
            LanguagePoint::ProjectResolve => POINT_PROJECT_RESOLVE,
            LanguagePoint::ProjectFileRows => POINT_PROJECT_FILE_ROWS,
            LanguagePoint::ProjectFileEntries => POINT_PROJECT_FILE_ENTRIES,
            #[cfg(test)]
            LanguagePoint::ProjectContext => POINT_PROJECT_CONTEXT,
            #[cfg(test)]
            LanguagePoint::ProjectManifest => POINT_PROJECT_MANIFEST,
            #[cfg(test)]
            LanguagePoint::ProjectSpread => POINT_PROJECT_SPREAD,
        }
    }
}
