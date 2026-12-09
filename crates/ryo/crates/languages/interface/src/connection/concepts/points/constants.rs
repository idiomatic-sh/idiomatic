//! Stable measuring point name constants for language operations.

use instrumentation::{PointName, point_literal};
use ryo_relations::Relation;

/// Stable point name for `language.vocabulary`.
pub(super) const POINT_VOCABULARY: PointName = point_literal(b"language.vocabulary");
/// Stable point name for `language.vocabulary.freeze`.
pub(super) const POINT_VOCABULARY_FREEZE: PointName = point_literal(b"language.vocabulary.freeze");
/// Stable point name for `language.open`.
pub(super) const POINT_OPEN: PointName = point_literal(b"language.open");
/// Stable point name for `language.open.layer`.
pub(super) const POINT_OPEN_LAYER: PointName = point_literal(b"language.open.layer");
/// Stable point name for `language.walk`.
pub(super) const POINT_WALK: PointName = point_literal(b"language.walk");
/// Stable point name for `language.walk.clear`.
pub(super) const POINT_WALK_CLEAR: PointName = point_literal(b"language.walk.clear");
/// Stable point name for `language.walk.writer`.
pub(super) const POINT_WALK_WRITER: PointName = point_literal(b"language.walk.writer");
/// Stable point name for `language.walk.syntax`.
#[cfg(test)]
pub(super) const POINT_WALK_SYNTAX: PointName = point_literal(b"language.walk.syntax");
/// Stable point name for `language.walk.tree`.
#[cfg(test)]
pub(super) const POINT_WALK_TREE: PointName = point_literal(b"language.walk.tree");
/// Stable point name for `language.walk.model`.
#[cfg(test)]
pub(super) const POINT_WALK_MODEL: PointName = point_literal(b"language.walk.model");
/// Stable point name for `language.walk.recognize`.
#[cfg(test)]
pub(super) const POINT_WALK_RECOGNIZE: PointName = point_literal(b"language.walk.recognize");
/// Stable point name for `language.walk.finished`.
#[cfg(test)]
pub(super) const POINT_WALK_FINISHED: PointName = point_literal(b"language.walk.finished");
/// Stable point name for `language.consume`.
pub(super) const POINT_CONSUME: PointName = point_literal(b"language.consume");
/// Stable point name for `language.token_words`.
pub(super) const POINT_TOKEN_WORDS: PointName = point_literal(b"language.token_words");
/// Stable point name for `language.notes`.
pub(super) const POINT_NOTES: PointName = point_literal(b"language.notes");
/// Stable point name for `language.named`.
pub(super) const POINT_NAMED: PointName = point_literal(b"language.named");
/// Stable point name for `language.project`.
pub(super) const POINT_PROJECT: PointName = point_literal(b"language.project");
/// Stable point name for `language.project_entries`.
pub(super) const POINT_PROJECT_ENTRIES: PointName = point_literal(b"language.project_entries");
/// Stable point name for `language.project.resolve`.
pub(super) const POINT_PROJECT_RESOLVE: PointName = point_literal(b"language.project.resolve");
/// Stable point name for `language.project.file_rows`.
pub(super) const POINT_PROJECT_FILE_ROWS: PointName = point_literal(b"language.project.file_rows");
/// Stable point name for `language.project.file_entries`.
pub(super) const POINT_PROJECT_FILE_ENTRIES: PointName =
    point_literal(b"language.project.file_entries");
/// Stable point name for `language.project.context`.
#[cfg(test)]
pub(super) const POINT_PROJECT_CONTEXT: PointName = point_literal(b"language.project.context");
/// Stable point name for `language.project.manifest`.
#[cfg(test)]
pub(super) const POINT_PROJECT_MANIFEST: PointName = point_literal(b"language.project.manifest");
/// Stable point name for `language.project.spread`.
#[cfg(test)]
pub(super) const POINT_PROJECT_SPREAD: PointName = point_literal(b"language.project.spread");

/// Maps every catalog relation to its stable fill and projection point names.
macro_rules! relation_point_names {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        /// Returns the stable `language.fill.<relation>` point name.
        pub(super) const fn fill_point_name(relation: Relation) -> PointName {
            match relation {
                $( $( Relation::$variant => const {
                    point_literal(concat!("language.fill.", stringify!($module)).as_bytes())
                }, )* )*
            }
        }

        /// Returns the stable `language.projection.<relation>` point name.
        #[cfg(test)]
        pub(super) const fn projection_point_name(relation: Relation) -> PointName {
            match relation {
                $( $( Relation::$variant => const {
                    point_literal(concat!("language.projection.", stringify!($module)).as_bytes())
                }, )* )*
            }
        }
    };
}

ryo_relations::each_relation!(relation_point_names);
