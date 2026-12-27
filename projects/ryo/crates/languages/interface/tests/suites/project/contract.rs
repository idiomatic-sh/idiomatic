//! End-to-end `ProjectUseCase` and `LanguagePort::project` contract tests.
use crate::author_fixture;
use crate::project_fixture::{FixtureProject, ProjectMode, ProjectRowSink};
use crate::recorder::PointLog;
use crate::second_fixture::SecondWalk;
use crate::subject::author::concepts::symbol_table::types::Symbols;
use crate::subject::author::types::{
    Bytes, FilePath, GivenProjectInventory, ObservedEntries, ProjectSearchScope, Repository,
    RootPath, ToolMessage,
};
use crate::subject::connection::concepts::language_port::errors::LanguageError;
use crate::subject::connection::concepts::language_port::interface::LanguagePortServicePort as _;
use crate::subject::connection::concepts::language_port::types::{
    FileNote, LanguageNumber, ProjectAnswer, ProjectToRead, RefusedManifest,
};
use crate::subject::connection::concepts::languages::types::Languages;
use crate::subject::connection::concepts::manifest::types::{ManifestFile, ManifestText};
use crate::subject::connection::concepts::project_rows::types::Delivery;
use crate::subject::connection::concepts::project_rows::types::ProjectFileRows;
use crate::subject::connection::concepts::{language_port, languages, project_rows, vocabulary};
use crate::walk_fixture::FixtureWalk;
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_relations::row_writer::types::Missing;
use std::sync::{Arc, RwLock};

/// Fixture manifest list mixing one refused manifest and two readable manifests across languages.
fn mixed_manifests() -> [ManifestFile; 3] {
    [
        ManifestFile {
            path: FilePath::from("bad/fixture.toml".to_owned()),
            text: ManifestText::from("bad".to_owned()),
        },
        ManifestFile {
            path: FilePath::from("good/fixture.toml".to_owned()),
            text: ManifestText::from("partial".to_owned()),
        },
        ManifestFile {
            path: FilePath::from("pkg/second.toml".to_owned()),
            text: ManifestText::from("ok".to_owned()),
        },
    ]
}

/// Fixture per-file notes authored by language 0, language 1, and an unwritten file.
fn mixed_notes() -> [FileNote; 3] {
    [
        FileNote::Written {
            language: LanguageNumber::from(0_u32),
            notes: Bytes::from(b"note-for-primary".to_vec()),
        },
        FileNote::Written {
            language: LanguageNumber::from(1_u32),
            notes: Bytes::from(b"note-for-secondary".to_vec()),
        },
        FileNote::Unwritten,
    ]
}

/// Verifies rows, partials, consulted deps, and per-language note isolation from `project`.
fn assert_mixed_project_outcome(
    answer: &ProjectAnswer,
    sink: &ProjectRowSink,
    seen_one: &Arc<RwLock<Vec<Vec<u8>>>>,
    seen_two: &Arc<RwLock<Vec<Vec<u8>>>>,
) {
    assert_eq!(
        answer.refused,
        vec![RefusedManifest {
            language: LanguageName::from("primary".to_owned()),
            path: FilePath::from("bad/fixture.toml".to_owned()),
            reason: ToolMessage::from("malformed manifest".to_owned()),
        }],
        "refused manifest tagged with owning language",
    );
    assert_eq!(
        sink.members(),
        &crate::project_fixture::expected_members(),
        "both readable manifests across both languages emit rows in link order",
    );
    assert_eq!(
        sink.partial_files(),
        &[(
            FileId::from(11_u32),
            "partial member list".to_owned(),
            Missing::Any
        )],
        "partial_at evidence preserved from reads! macro",
    );
    assert_eq!(
        answer.consulted.len(),
        3_usize,
        "consulted dependencies sorted and collected"
    );
    assert_eq!(
        *seen_one.read().expect("lock seen_one"),
        vec![b"note-for-primary".to_vec(), Vec::new(), Vec::new()],
        "primary sees only language 0 notes",
    );
    assert_eq!(
        *seen_two.read().expect("lock seen_two"),
        vec![Vec::new(), b"note-for-secondary".to_vec(), Vec::new()],
        "secondary sees only language 1 notes",
    );
}

#[test]
fn project_refused_and_readable_manifests_across_languages() {
    let kit = PointLog::default();
    let proj_one = FixtureProject::primary(ProjectMode::Normal);
    let proj_two = FixtureProject::secondary(ProjectMode::Normal);
    let seen_one = proj_one.notes_log();
    let seen_two = proj_two.notes_log();

    let first = crate::subject::link!(
        "primary",
        walk: FixtureWalk::factory(kit.clone(),crate::fixture_symbols::new(kit.clone())),
        project: proj_one,
        dictionaries: crate::fixture_symbols::new(kit.clone()),
        cells:crate::connection_factory::cells(),
        catalog:crate::fixture_terms::catalog(kit.clone()),description:crate::numbering::description(kit.clone()),
        instruments: kit.clone(),
        route: crate::connection_factory::Choice::First,
        register: &mut ryo_language::walk::concepts::registrar::factory::new(crate::subject::author::concepts::token_words::factory::new(author_fixture::table(),Off),crate::fixture_trees::new(Off),kit.clone()),
    )
    .expect("primary links");
    let second = crate::subject::link!(
        "secondary",
        walk: SecondWalk::factory(kit.clone()),
        project: proj_two,
        dictionaries: crate::fixture_symbols::new(kit.clone()),
        cells:crate::connection_factory::cells(),
        catalog:crate::fixture_terms::catalog(kit.clone()),description:crate::numbering::description(kit.clone()),
        instruments: kit.clone(),
        route: crate::connection_factory::Choice::Second,
        register: &mut ryo_language::walk::concepts::registrar::factory::new(crate::subject::author::concepts::token_words::factory::new(author_fixture::table(),Off),crate::fixture_trees::new(Off),kit.clone()),
    )
    .expect("secondary links");

    let port = language_port::factory::new(
        languages::factory::new(
            Languages(vec![first, second]),
            vocabulary::factory::new(kit.clone()),
            kit.clone(),
        ),
        project_rows::factory::new(kit.clone()),
        kit,
    );
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let inventory = GivenProjectInventory::empty();
    let observed = ObservedEntries::empty();
    let manifests = mixed_manifests();
    let files = [
        FilePath::from("a.fx".to_owned()),
        FilePath::from("b.sec".to_owned()),
        FilePath::from("c.txt".to_owned()),
    ];
    let notes = mixed_notes();
    let wanted = [Relation::WorkspaceMember];
    let to_read = ProjectToRead {
        root: &root,
        repository: Repository::Given,
        search_scope: &scope,
        given_inventory: &inventory,
        observed_entries: &observed,
        manifests: &manifests,
        files: &files,
        notes: &notes,
        wanted: &wanted,
    };

    let entries = port.project_entries(&to_read);
    assert_eq!(
        entries.0,
        vec![
            FilePath::from("fixture.toml".to_owned()),
            FilePath::from("second.toml".to_owned()),
            FilePath::from("shared-entry.lock".to_owned()),
        ],
        "project_entries sorts and deduplicates entries across languages",
    );

    let mut symbols = Symbols::empty();
    let mut rows = ProjectFileRows::empty();
    let answer = port
        .project(
            &to_read,
            project_rows::types::ProjectOutput {
                symbols: &mut symbols,
                rows: &mut rows,
            },
        )
        .expect("project succeeds with one refused manifest and two readable manifests");

    let mut sink = ProjectRowSink::default();
    let _delivered = Delivery::from((&mut rows, &mut sink));
    assert_mixed_project_outcome(&answer, &sink, &seen_one, &seen_two);
}

#[test]
fn project_rejects_conflicting_and_unlisted_receipts() {
    let kit = PointLog::default();
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let inventory = GivenProjectInventory::empty();
    let observed = ObservedEntries::empty();
    let to_read = ProjectToRead {
        root: &root,
        repository: Repository::Given,
        search_scope: &scope,
        given_inventory: &inventory,
        observed_entries: &observed,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[Relation::WorkspaceMember],
    };
    let mut symbols = Symbols::empty();
    let mut rows = ProjectFileRows::empty();
    let reg = || {
        ryo_language::walk::concepts::registrar::factory::new(
            crate::subject::author::concepts::token_words::factory::new(
                author_fixture::table(),
                Off,
            ),
            crate::fixture_trees::new(Off),
            kit.clone(),
        )
    };
    let lang_a = crate::subject::link!(
        "a",
        walk: FixtureWalk::factory(kit.clone(), crate::fixture_symbols::new(kit.clone())),
        project: FixtureProject::primary(ProjectMode::Unlisted(FilePath::from("a.toml".to_owned()))),
        dictionaries: crate::fixture_symbols::new(kit.clone()),
        cells: crate::connection_factory::cells(),
        catalog: crate::fixture_terms::catalog(kit.clone()),
        description: crate::numbering::description(kit.clone()),
        instruments: kit.clone(),
        route: crate::connection_factory::Choice::First,
        register: &mut reg(),
    )
    .expect("a links");
    let lang_b = crate::subject::link!(
        "b",
        walk: SecondWalk::factory(kit.clone()),
        project: FixtureProject::secondary(ProjectMode::Unlisted(FilePath::from("b.toml".to_owned()))),
        dictionaries: crate::fixture_symbols::new(kit.clone()),
        cells: crate::connection_factory::cells(),
        catalog: crate::fixture_terms::catalog(kit.clone()),
        description: crate::numbering::description(kit.clone()),
        instruments: kit.clone(),
        route: crate::connection_factory::Choice::Second,
        register: &mut reg(),
    )
    .expect("b links");
    let conflict_port = language_port::factory::new(
        languages::factory::new(
            Languages(vec![lang_a, lang_b]),
            vocabulary::factory::new(kit.clone()),
            kit.clone(),
        ),
        project_rows::factory::new(kit.clone()),
        kit.clone(),
    );
    let conflict_out = project_rows::types::ProjectOutput {
        symbols: &mut symbols,
        rows: &mut rows,
    };
    assert!(
        matches!(
            conflict_port.project(&to_read, conflict_out),
            Err(LanguageError::Manifest { reason }) if reason.as_ref() == "two languages name different manifests the run does not list"
        ),
        "expected conflicting unlisted manifest error"
    );
    assert_eq!(rows, ProjectFileRows::empty());
    assert_rejects_mutated_receipt(&kit, &to_read, &mut symbols, &mut rows);
}

fn assert_rejects_mutated_receipt(
    kit: &PointLog,
    to_read: &ProjectToRead<'_>,
    symbols: &mut Symbols,
    rows: &mut ProjectFileRows,
) {
    let receipt_lang = crate::subject::link!(
        "tamper",
        walk: FixtureWalk::factory(kit.clone(), crate::fixture_symbols::new(kit.clone())),
        project: FixtureProject::primary(ProjectMode::MutateReceipt),
        dictionaries: crate::fixture_symbols::new(kit.clone()),
        cells: crate::connection_factory::cells(),
        catalog: crate::fixture_terms::catalog(kit.clone()),
        description: crate::numbering::description(kit.clone()),
        instruments: kit.clone(),
        register: &mut ryo_language::walk::concepts::registrar::factory::new(
            crate::subject::author::concepts::token_words::factory::new(
                author_fixture::table(),
                Off,
            ),
            crate::fixture_trees::new(Off),
            kit.clone(),
        ),
    )
    .expect("tamper links");
    let receipt_port = language_port::factory::new(
        languages::factory::new(
            Languages(vec![receipt_lang]),
            vocabulary::factory::new(kit.clone()),
            kit.clone(),
        ),
        project_rows::factory::new(kit.clone()),
        kit.clone(),
    );
    let receipt_out = project_rows::types::ProjectOutput { symbols, rows };
    assert!(
        matches!(
            receipt_port.project(to_read, receipt_out),
            Err(LanguageError::Manifest { reason }) if reason.as_ref() == "project observation receipt differs from the engine's batch"
        ),
        "expected observation receipt error"
    );
    assert_eq!(*rows, ProjectFileRows::empty());
}

#[test]
fn project_errors_discard_buffered_rows() {
    let kit = PointLog::default();
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let inventory = GivenProjectInventory::empty();
    let observed = ObservedEntries::empty();
    let to_read = ProjectToRead {
        root: &root,
        repository: Repository::Given,
        search_scope: &scope,
        given_inventory: &inventory,
        observed_entries: &observed,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[Relation::WorkspaceMember],
    };
    let mut symbols = Symbols::empty();
    let mut rows = ProjectFileRows::empty();

    let err_lang = crate::subject::link!(
        "failing",
        walk: FixtureWalk::factory(kit.clone(),crate::fixture_symbols::new(kit.clone())),
        project: FixtureProject::primary(ProjectMode::FailManifest),
        dictionaries: crate::fixture_symbols::new(kit.clone()),
        cells:crate::connection_factory::cells(),
        catalog:crate::fixture_terms::catalog(kit.clone()),description:crate::numbering::description(kit.clone()),
        instruments: kit.clone(),
        register: &mut ryo_language::walk::concepts::registrar::factory::new(crate::subject::author::concepts::token_words::factory::new(author_fixture::table(),Off),crate::fixture_trees::new(Off),kit.clone()),
    )
    .expect("failing links");
    let err_port = language_port::factory::new(
        languages::factory::new(
            Languages(vec![err_lang]),
            vocabulary::factory::new(kit.clone()),
            kit.clone(),
        ),
        project_rows::factory::new(kit.clone()),
        kit,
    );
    match err_port.project(
        &to_read,
        project_rows::types::ProjectOutput {
            symbols: &mut symbols,
            rows: &mut rows,
        },
    ) {
        Err(LanguageError::Manifest { reason }) => {
            assert!(reason.as_ref().contains("forced manifest failure"));
        }
        other => panic!("expected manifest error, got {other:?}"),
    }
    assert_eq!(rows, ProjectFileRows::empty());
}
