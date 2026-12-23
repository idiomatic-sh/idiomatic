//! Declaration resolution with explicit and linked schemas.
use super::interface::ValidationLanguagesServicePort;
use instrumentation::{Instruments, Off};
use ryo_language::KindBits;
use ryo_language::TokenDemand;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use ryo_language::connection as language_connection;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::languages::types::Languages;
use ryo_language::connection::concepts::manifest::types::{
    PerFileSupport, ProjectRequest, Resolved,
};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, VisitServicePort,
};
use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::connection::concepts::walk_engine::types::OptionalCapabilities;
use ryo_language::connection::concepts::{language_port, languages, project_rows, vocabulary};
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::interface::ConnectionServicePort as _;
use ryo_language::connection::types::FillDemand;
use ryo_language::connection::types::{
    Coverage, FileColumn, FileRelation, LanguageBuild, LanguageConnection, ProjectUse, Recognition,
    RenderSupport, VisitRequest,
};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::types::{Expansions, NameRef, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{
    KindVocabularies, KindVocabulary, LanguageName, RelationName,
};
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_ryoql::check::types::NamedRelationSchema;
use ryo_table::table::types::{CellKind, ColumnName, Count, NameText, ShapeColumn};
use std::sync::LazyLock;

pub(crate) struct StubReader;
pub(crate) struct StubSession;
impl NumberedReaderServicePort for StubReader {
    type Session<'a, C>
        = StubSession
    where
        C: NumberedConsumerServicePort + 'a;
    fn release_tree(&mut self) {}
}
impl<C: NumberedConsumerServicePort> From<(&mut StubReader, &mut C)> for StubSession {
    fn from(_: (&mut StubReader, &mut C)) -> Self {
        Self
    }
}
impl VisitServicePort for StubSession {
    fn visit(&mut self, _: VisitRequest<'_>, _: &mut Symbols) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

pub(crate) struct DeclaringWalk(&'static [FileRelation]);
impl WalkEngineServicePort for DeclaringWalk {
    type Reader<'a> = StubReader;
    fn capabilities(&self) -> OptionalCapabilities {
        OptionalCapabilities::default()
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("test-walk")
    }
    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn includes_expansions(&self, _: Relation) -> Expansions {
        Expansions::Excluded
    }
    fn kind_count(&self) -> Count {
        Count::from(0_usize)
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        self.0
    }
    fn open(&self) -> Self::Reader<'_> {
        StubReader
    }
    fn fill_demand(&self, _: Relation) -> FillDemand {
        FillDemand::Unwanted
    }
    fn node_id_demand(&self) -> TokenDemand {
        TokenDemand::NodesOnly
    }
    fn projections(&self) -> &'static [Relation] {
        &[]
    }
    fn recognizes(&self, _: SourcePath<'_>) -> Recognition {
        Recognition::Declines
    }
    fn render_support(&self) -> RenderSupport {
        RenderSupport::Unsupported
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }
    fn spells(&self, _: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

pub(crate) struct StubProject;
impl LinkedServicePort for StubProject {
    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoManifests)
    }
    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }
    fn file_entries(&self, _: &ProjectRequest<'_>, _: FileId, _: &Bytes, _: &mut ProjectEntries) {}
    fn file_rows(
        &self,
        _: &ProjectRequest<'_>,
        _: FileId,
        _: &Bytes,
        _: &ObservedEntries,
        _: &mut Symbols,
        _: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }
    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
    fn project(
        &self,
        _: &ProjectRequest<'_>,
        _: &mut Symbols,
        _: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }
    fn project_entries(&self, _: &ProjectRequest<'_>, _: &mut ProjectEntries) {}
}

pub(crate) fn connection_declaring(
    name: &str,
    declarations: &'static [FileRelation],
) -> LanguageConnection<DeclaringWalk, StubProject> {
    language_connection::factory::new(DeclaringWalk(declarations), StubProject, Off).connect(
        LanguageName::from(name.to_owned()),
        LanguageBuild::from(String::from("0.1.0")),
    )
}

pub(crate) fn language_port<I>(
    languages: Languages<DeclaringWalk, StubProject>,
    kit: I,
) -> impl LanguagePortServicePort<Walk = DeclaringWalk, Project = StubProject, Instruments = I>
where
    I: Instruments,
{
    language_port::factory::new(
        languages::factory::new(
            languages,
            vocabulary::factory::new(kit.clone()),
            kit.clone(),
        ),
        project_rows::factory::new(kit.clone()),
        kit,
    )
}

pub(crate) fn file_col(name: &'static str, kind: CellKind) -> FileColumn {
    FileColumn {
        name: NameRef::from(name),
        kind,
    }
}

pub(crate) fn file_rel(name: &'static str, columns: &'static [FileColumn]) -> FileRelation {
    FileRelation {
        name: NameRef::from(name),
        columns,
    }
}

pub(crate) fn named_schema(name: &str, cols: &[(&str, CellKind)]) -> NamedRelationSchema {
    NamedRelationSchema {
        name: RelationName::from(name.to_owned()),
        columns: cols
            .iter()
            .map(|&(col, kind)| ShapeColumn {
                name: ColumnName::from(col.to_owned()),
                kind,
            })
            .collect(),
    }
}

#[test]
fn merge_named_declarations_preserves_order_kinds_and_first_match() {
    static ALPHA_SHARED: LazyLock<[FileColumn; 1]> =
        LazyLock::new(|| [file_col("alpha_col", CellKind::Symbol)]);
    static ALPHA_DUP: LazyLock<[FileColumn; 2]> = LazyLock::new(|| {
        [
            file_col("first_id", CellKind::Node),
            file_col("first_span", CellKind::Span),
        ]
    });
    static ALPHA_DECLS: LazyLock<[FileRelation; 2]> = LazyLock::new(|| {
        [
            file_rel("shared", &*ALPHA_SHARED),
            file_rel("linked_dup", &*ALPHA_DUP),
        ]
    });
    static BETA_DUP: LazyLock<[FileColumn; 1]> =
        LazyLock::new(|| [file_col("second_num", CellKind::Number)]);
    static BETA_ALL: LazyLock<[FileColumn; 5]> = LazyLock::new(|| {
        [
            file_col("node_col", CellKind::Node),
            file_col("sym_col", CellKind::Symbol),
            file_col("num_col", CellKind::Number),
            file_col("file_col", CellKind::File),
            file_col("span_col", CellKind::Span),
        ]
    });
    static BETA_DECLS: LazyLock<[FileRelation; 2]> = LazyLock::new(|| {
        [
            file_rel("linked_dup", &*BETA_DUP),
            file_rel("all_kinds", &*BETA_ALL),
        ]
    });

    let languages = Languages(vec![
        connection_declaring("alpha", &*ALPHA_DECLS),
        connection_declaring("beta", &*BETA_DECLS),
    ]);
    check(&super::factory::new(language_port(languages, Off), Off));
}

fn check(service: &impl ValidationLanguagesServicePort) {
    let vocabularies = KindVocabularies(
        ["alpha", "beta"]
            .into_iter()
            .map(|name| KindVocabulary {
                grammar: Vec::new(),
                roots: Vec::new(),
                language: LanguageName::from(name.to_owned()),
                kinds: Vec::new(),
                fields: Vec::new(),
                fixed: Vec::new(),
            })
            .collect(),
    );
    assert_eq!(service.kind_vocabularies(), vocabularies);

    let explicit_shared = named_schema("shared", &[("explicit_num", CellKind::Number)]);
    let explicit_only = named_schema("explicit_only", &[("site", CellKind::Span)]);
    let expected = vec![
        explicit_shared.clone(),
        explicit_only.clone(),
        named_schema(
            "linked_dup",
            &[("first_id", CellKind::Node), ("first_span", CellKind::Span)],
        ),
        named_schema(
            "all_kinds",
            &[
                ("node_col", CellKind::Node),
                ("sym_col", CellKind::Symbol),
                ("num_col", CellKind::Number),
                ("file_col", CellKind::File),
                ("span_col", CellKind::Span),
            ],
        ),
    ];
    assert_eq!(
        service.declarations(super::types::NamedDeclarations(vec![
            explicit_shared,
            explicit_only,
        ])),
        expected
    );
}
