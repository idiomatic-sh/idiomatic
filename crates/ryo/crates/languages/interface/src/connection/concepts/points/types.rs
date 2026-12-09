//! Measuring point identifiers and their stable `PointName` conversions.

use instrumentation::{PointName, point_literal};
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
        macro_rules! relation_point_fns {
            ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
                const fn fill_point_name(relation: Relation) -> PointName {
                    match relation {
                        $( $( Relation::$variant => const {
                            point_literal(concat!("language.fill.", stringify!($module)).as_bytes())
                        }, )* )*
                    }
                }
                #[cfg(test)]
                const fn projection_point_name(relation: Relation) -> PointName {
                    match relation {
                        $( $( Relation::$variant => const {
                            point_literal(concat!("language.projection.", stringify!($module)).as_bytes())
                        }, )* )*
                    }
                }
            };
        }
        ryo_relations::each_relation!(relation_point_fns);
        match point {
            LanguagePoint::Vocabulary => const { point_literal(b"language.vocabulary") },
            LanguagePoint::VocabularyFreeze => {
                const { point_literal(b"language.vocabulary.freeze") }
            }
            LanguagePoint::Open => const { point_literal(b"language.open") },
            LanguagePoint::OpenLayer => const { point_literal(b"language.open.layer") },
            LanguagePoint::Walk => const { point_literal(b"language.walk") },
            LanguagePoint::WalkClear => const { point_literal(b"language.walk.clear") },
            LanguagePoint::WalkWriter => const { point_literal(b"language.walk.writer") },
            #[cfg(test)]
            LanguagePoint::WalkSyntax => const { point_literal(b"language.walk.syntax") },
            #[cfg(test)]
            LanguagePoint::WalkTree => const { point_literal(b"language.walk.tree") },
            #[cfg(test)]
            LanguagePoint::WalkModel => const { point_literal(b"language.walk.model") },
            #[cfg(test)]
            LanguagePoint::WalkRecognize => const { point_literal(b"language.walk.recognize") },
            #[cfg(test)]
            LanguagePoint::WalkFinished => const { point_literal(b"language.walk.finished") },
            LanguagePoint::Consume => const { point_literal(b"language.consume") },
            LanguagePoint::TokenWords => const { point_literal(b"language.token_words") },
            LanguagePoint::Notes => const { point_literal(b"language.notes") },
            LanguagePoint::Fill(relation) => fill_point_name(relation),
            LanguagePoint::Named => const { point_literal(b"language.named") },
            #[cfg(test)]
            LanguagePoint::Projection(relation) => projection_point_name(relation),
            LanguagePoint::Project => const { point_literal(b"language.project") },
            LanguagePoint::ProjectEntries => const { point_literal(b"language.project_entries") },
            LanguagePoint::ProjectResolve => const { point_literal(b"language.project.resolve") },
            LanguagePoint::ProjectFileRows => {
                const { point_literal(b"language.project.file_rows") }
            }
            LanguagePoint::ProjectFileEntries => {
                const { point_literal(b"language.project.file_entries") }
            }
            #[cfg(test)]
            LanguagePoint::ProjectContext => const { point_literal(b"language.project.context") },
            #[cfg(test)]
            LanguagePoint::ProjectManifest => const { point_literal(b"language.project.manifest") },
            #[cfg(test)]
            LanguagePoint::ProjectSpread => const { point_literal(b"language.project.spread") },
        }
    }
}
