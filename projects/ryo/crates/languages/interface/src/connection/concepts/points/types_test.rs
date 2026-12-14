//! Unit tests for `LanguagePoint` conversions to stable `PointName`s.

use super::types::LanguagePoint;
use instrumentation::{PointName, point_literal};
use ryo_relations::catalog::types::Relation;

#[test]
fn language_points_map_to_stable_names() {
    let cases = [
        (
            LanguagePoint::Connection,
            point_literal(b"language.connection.register"),
        ),
        (
            LanguagePoint::Vocabulary,
            point_literal(b"language.vocabulary"),
        ),
        (
            LanguagePoint::VocabularyFreeze,
            point_literal(b"language.vocabulary.freeze"),
        ),
        (LanguagePoint::Open, point_literal(b"language.open")),
        (
            LanguagePoint::OpenLayer,
            point_literal(b"language.open.layer"),
        ),
        (LanguagePoint::Walk, point_literal(b"language.walk")),
        (
            LanguagePoint::WalkClear,
            point_literal(b"language.walk.clear"),
        ),
        (
            LanguagePoint::WalkWriter,
            point_literal(b"language.walk.writer"),
        ),
        (
            LanguagePoint::WalkSyntax,
            point_literal(b"language.walk.syntax"),
        ),
        (
            LanguagePoint::WalkTree,
            point_literal(b"language.walk.tree"),
        ),
        (
            LanguagePoint::WalkModel,
            point_literal(b"language.walk.model"),
        ),
        (
            LanguagePoint::WalkRecognize,
            point_literal(b"language.walk.recognize"),
        ),
        (
            LanguagePoint::WalkFinished,
            point_literal(b"language.walk.finished"),
        ),
        (
            LanguagePoint::NumberedVisit,
            point_literal(b"language.numbered_visit"),
        ),
        (LanguagePoint::Consume, point_literal(b"language.consume")),
        (
            LanguagePoint::TokenWords,
            point_literal(b"language.token_words"),
        ),
        (
            LanguagePoint::SubmitColumns,
            point_literal(b"language.columns.submit"),
        ),
        (
            LanguagePoint::LinkedVocabularies,
            point_literal(b"language.linked_vocabularies"),
        ),
        (
            LanguagePoint::ReadPrefix,
            point_literal(b"language.source.prefix"),
        ),
        (
            LanguagePoint::KeyClasses,
            point_literal(b"language.keys.classify"),
        ),
        (
            LanguagePoint::ShapeIndex,
            point_literal(b"language.shapes.index"),
        ),
        (
            LanguagePoint::DiagnosticRows,
            point_literal(b"language.diagnostics.rows"),
        ),
        (LanguagePoint::Notes, point_literal(b"language.notes")),
        (
            LanguagePoint::Fill(Relation::SyntaxError),
            point_literal(b"language.fill.syntax_error"),
        ),
        (LanguagePoint::Named, point_literal(b"language.named")),
        (
            LanguagePoint::Projection(Relation::SyntaxError),
            point_literal(b"language.projection.syntax_error"),
        ),
    ];
    for (point, expected) in cases {
        assert_eq!(PointName::from(point), expected);
    }
}

#[test]
fn project_points_map_to_stable_names() {
    let cases = [
        (
            LanguagePoint::ProjectDelivery,
            point_literal(b"language.project.delivery"),
        ),
        (
            LanguagePoint::ProjectAppend,
            point_literal(b"language.project.append"),
        ),
        (
            LanguagePoint::ManifestDemand,
            point_literal(b"language.project.manifest_demand"),
        ),
        (
            LanguagePoint::ProjectCandidates,
            point_literal(b"language.project.candidates"),
        ),
        (LanguagePoint::Project, point_literal(b"language.project")),
        (
            LanguagePoint::ProjectEntries,
            point_literal(b"language.project_entries"),
        ),
        (
            LanguagePoint::ProjectResolve,
            point_literal(b"language.project.resolve"),
        ),
        (
            LanguagePoint::ProjectFileRows,
            point_literal(b"language.project.file_rows"),
        ),
        (
            LanguagePoint::ProjectFileEntries,
            point_literal(b"language.project.file_entries"),
        ),
        (
            LanguagePoint::ProjectContext,
            point_literal(b"language.project.context"),
        ),
        (
            LanguagePoint::ProjectManifest,
            point_literal(b"language.project.manifest"),
        ),
        (
            LanguagePoint::ProjectSpread,
            point_literal(b"language.project.spread"),
        ),
    ];

    for (point, expected) in cases {
        assert_eq!(PointName::from(point), expected);
    }
}
