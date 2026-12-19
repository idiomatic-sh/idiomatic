//! Unit tests for `LanguagePoint` conversions to stable `PointName`s.
use super::types::LanguagePoint;
use instrumentation as perf;
use instrumentation::PointName;
use ryo_relations::catalog::types::Relation;

#[test]
fn language_points_map_to_stable_names() {
    let cases = [
        (
            LanguagePoint::Connection,
            perf::point_literal(b"language.connection.register"),
        ),
        (
            LanguagePoint::Vocabulary,
            perf::point_literal(b"language.vocabulary"),
        ),
        (
            LanguagePoint::VocabularyFreeze,
            perf::point_literal(b"language.vocabulary.freeze"),
        ),
        (LanguagePoint::Open, perf::point_literal(b"language.open")),
        (
            LanguagePoint::OpenLayer,
            perf::point_literal(b"language.open.layer"),
        ),
        (LanguagePoint::Walk, perf::point_literal(b"language.walk")),
        (
            LanguagePoint::WalkClear,
            perf::point_literal(b"language.walk.clear"),
        ),
        (
            LanguagePoint::WalkWriter,
            perf::point_literal(b"language.walk.writer"),
        ),
        (
            LanguagePoint::WalkSyntax,
            perf::point_literal(b"language.walk.syntax"),
        ),
        (
            LanguagePoint::WalkTree,
            perf::point_literal(b"language.walk.tree"),
        ),
        (
            LanguagePoint::WalkModel,
            perf::point_literal(b"language.walk.model"),
        ),
        (
            LanguagePoint::WalkRecognize,
            perf::point_literal(b"language.walk.recognize"),
        ),
        (
            LanguagePoint::WalkFinished,
            perf::point_literal(b"language.walk.finished"),
        ),
        (
            LanguagePoint::NumberedVisit,
            perf::point_literal(b"language.numbered_visit"),
        ),
        (
            LanguagePoint::Consume,
            perf::point_literal(b"language.consume"),
        ),
        (
            LanguagePoint::TokenWords,
            perf::point_literal(b"language.token_words"),
        ),
        (
            LanguagePoint::SubmitColumns,
            perf::point_literal(b"language.columns.submit"),
        ),
        (
            LanguagePoint::LinkedVocabularies,
            perf::point_literal(b"language.linked_vocabularies"),
        ),
        (
            LanguagePoint::ReadPrefix,
            perf::point_literal(b"language.source.prefix"),
        ),
        (
            LanguagePoint::KeyClasses,
            perf::point_literal(b"language.keys.classify"),
        ),
        (
            LanguagePoint::ShapeIndex,
            perf::point_literal(b"language.shapes.index"),
        ),
        (
            LanguagePoint::DiagnosticRows,
            perf::point_literal(b"language.diagnostics.rows"),
        ),
        (LanguagePoint::Notes, perf::point_literal(b"language.notes")),
        (
            LanguagePoint::Fill(Relation::SyntaxError),
            perf::point_literal(b"language.fill.syntax_error"),
        ),
        (LanguagePoint::Named, perf::point_literal(b"language.named")),
        (
            LanguagePoint::Projection(Relation::SyntaxError),
            perf::point_literal(b"language.projection.syntax_error"),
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
            perf::point_literal(b"language.project.delivery"),
        ),
        (
            LanguagePoint::ProjectAppend,
            perf::point_literal(b"language.project.append"),
        ),
        (
            LanguagePoint::ManifestDemand,
            perf::point_literal(b"language.project.manifest_demand"),
        ),
        (
            LanguagePoint::ProjectCandidates,
            perf::point_literal(b"language.project.candidates"),
        ),
        (
            LanguagePoint::Project,
            perf::point_literal(b"language.project"),
        ),
        (
            LanguagePoint::ProjectEntries,
            perf::point_literal(b"language.project_entries"),
        ),
        (
            LanguagePoint::ProjectResolve,
            perf::point_literal(b"language.project.resolve"),
        ),
        (
            LanguagePoint::ProjectFileRows,
            perf::point_literal(b"language.project.file_rows"),
        ),
        (
            LanguagePoint::ProjectFileEntries,
            perf::point_literal(b"language.project.file_entries"),
        ),
        (
            LanguagePoint::ProjectContext,
            perf::point_literal(b"language.project.context"),
        ),
        (
            LanguagePoint::ProjectManifest,
            perf::point_literal(b"language.project.manifest"),
        ),
        (
            LanguagePoint::ProjectSpread,
            perf::point_literal(b"language.project.spread"),
        ),
    ];

    for (point, expected) in cases {
        assert_eq!(PointName::from(point), expected);
    }
}
