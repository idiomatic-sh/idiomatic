//! Declaration resolution with explicit and linked schemas.

use crate::domain::validation_languages::interface::ValidationLanguagesServicePort;
use crate::outbound::check::fixtures::fake::NoopInstruments;
use ryo_language::{
    AbsenceCause, Bytes, Coverage, Expansions, FileColumn, FileId, FileRelation, FileTree,
    KindBits, LanguageBuild, LanguageConnection, ManifestName, NameRef, NumberedFile,
    NumberedReader, ObservedEntries, OptionalCapability, ParseConfigurationIdentity,
    PrimaryFileRole, ProjectEngine, ProjectEntries, ProjectError, ProjectFileRows, ProjectRequest,
    ProjectUse, Recognition, Relation, Resolved, SkippedDirectory, SourcePath, SourceWords,
    Symbols, TextCarriage, UnknownName, VisitRequest, WalkEngine, WalkError, WalkVocabulary,
};
use ryo_language::{LanguagePortService, Languages};
use ryo_relations::description::types::{
    KindVocabularies, KindVocabulary, LanguageName, RelationName,
};
use ryo_table::table::types::{CellKind, ColumnName, Count, ShapeColumn};
use std::sync::LazyLock;

struct StubReader;
impl NumberedReader for StubReader {
    type Instruments = NoopInstruments;
    fn visit(
        &mut self,
        _: VisitRequest<'_>,
        _: &mut FileTree<Self::Instruments>,
        _: &mut Symbols,
        _: &mut dyn FnMut(NumberedFile<'_, Self::Instruments>, &mut Symbols),
    ) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

struct DeclaringWalk(&'static [FileRelation]);
impl WalkEngine for DeclaringWalk {
    type Instruments = NoopInstruments;
    fn capabilities(&self) -> Vec<OptionalCapability> {
        Vec::new()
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
    fn open(&self) -> Box<dyn NumberedReader<Instruments = Self::Instruments> + '_> {
        Box::new(StubReader)
    }
    fn projections(&self) -> &'static [Relation] {
        &[]
    }
    fn recognizes(&self, _: SourcePath<'_>) -> Recognition {
        Recognition::Declines
    }
    fn render_support(&self) -> ryo_language::RenderSupport {
        ryo_language::RenderSupport::Unsupported
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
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

struct StubProject;
impl ProjectEngine for StubProject {
    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoManifests)
    }
    fn per_file_support(&self) -> ryo_language::PerFileSupport {
        ryo_language::PerFileSupport::Unsupported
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
) -> LanguageConnection<NoopInstruments> {
    LanguageConnection::new(
        LanguageName::from(name.to_owned()),
        LanguageBuild::from(String::from("0.1.0")),
        DeclaringWalk(declarations),
        StubProject,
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

pub(crate) fn named_schema(
    name: &str,
    cols: &[(&str, CellKind)],
) -> ryo_ryoql::NamedRelationSchema {
    ryo_ryoql::NamedRelationSchema {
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
    check(&super::factory::new(
        LanguagePortService::new(languages, NoopInstruments),
        NoopInstruments,
    ));
}

fn check(service: &impl ValidationLanguagesServicePort) {
    let vocabularies = KindVocabularies(
        ["alpha", "beta"]
            .into_iter()
            .map(|name| KindVocabulary {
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
        service.declarations(vec![explicit_shared, explicit_only]),
        expected
    );
}
