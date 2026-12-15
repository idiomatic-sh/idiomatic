//! Captured connection adapter for language interface replays.

use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory,
};
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase};
use ryo_language::{
    AbsenceCause, CellKind, Cells as _, CellsService, Column, FileColumn, FileId, FilePath,
    FileRelation, FileTreeWriter, ManifestName, ManifestReader, NodeId, Offset, OptionalCapability,
    ParsedVisitServicePort, Position, PrimaryFileRole, ProjectError, ProjectRequest, ProjectUse,
    Recognition, Relation, RenderOutcome, RenderReason, RenderRequest, Resolved, SourcePath,
    SourceWords, Support, TokenLink, TokenLinkColumn, TokenLinkRow, UnknownName, WalkError,
    WalkRequest, absent,
};
use ryo_language::{Expansions, Symbol};
use ryo_language::{FileTreeFactory, FileTrees as _};
use ryo_symbols::{intern::types::Dictionary, lookup::types::TextBytes};
use ryo_table::Count;

/// Declared columns for the benchmark named file-scope relation.
static NAMED_COLUMNS: &[FileColumn] = &[
    FileColumn {
        name: ryo_relations::catalog::service::name_ref_literal(b"label"),
        kind: CellKind::Symbol,
    },
    FileColumn {
        name: ryo_relations::catalog::service::name_ref_literal(b"file"),
        kind: CellKind::File,
    },
    FileColumn {
        name: ryo_relations::catalog::service::name_ref_literal(b"rank"),
        kind: CellKind::Number,
    },
];

/// Benchmark named file-scope relation schema.
pub(crate) static NAMED_SCHEMA: FileRelation = FileRelation {
    name: ryo_relations::catalog::service::name_ref_literal(b"bench_items"),
    columns: NAMED_COLUMNS,
};

/// Manifest basename recognized by the connection benchmark's linked language.
pub(crate) static MANIFEST_NAMES: &[ManifestName] = &[
    ManifestName::literal(b"pyproject.toml"),
    ManifestName::literal(b"package.json"),
    ManifestName::literal(b"Cargo.toml"),
];

/// Per-file state lent to `ConnectionService::file_source` during connection benchmarks.
pub(crate) struct ConnFileState<D> {
    /// Worker-owned spelling operations.
    pub(crate) dictionaries: D,
    /// Numeric file identifier.
    pub(crate) file: FileId,
    /// Token-link `(source, target)` position pairs to emit.
    pub(crate) links: Vec<(u32, u32)>,
    /// Number of named relation rows to write per schema.
    pub(crate) named_rows: usize,
}

/// Benchmark `Fillers` + `WalkUseCase` exercising `fills!`, `named`, `render`, and `link!`.
pub(crate) struct ConnWalk<I, D>(pub(crate) I, pub(crate) D);

/// Binds the same kit for metadata and each replay worker.
pub(crate) struct ConnFactory<I, D>(pub(crate) I, pub(crate) D);

impl<I: instrumentation::Instruments, D: ryo_language::Dictionaries>
    ryo_language::WalkFactoryServicePort for ConnFactory<I, D>
{
    type Worker = ConnWalk<I, D>;
    fn worker(&self) -> Self::Worker {
        ConnWalk(self.0.clone(), self.1.clone())
    }
}

/// Keyed `TokenLink` filler declared via `ryo_language::fills!`.
pub(crate) struct ConnTokenLinkFill<'a, I, D> {
    /// Select the same file model as the worker.
    pub(crate) words: std::marker::PhantomData<D>,
    /// Recorder borrowed from this connection's worker.
    pub(crate) instruments: &'a I,
}

ryo_language::fills! {
    ConnTokenLinkFill<'_, I,D:ryo_language::Dictionaries> => TokenLink, file<'f>(<ConnWalk<I,D> as ryo_language::Fillers>::File<'f>) |file, _words, rows| {
        for &(src, dst) in &file.links {
            rows.write(TokenLinkRow {
                source: CellsService.node_id(file.file, Position::from(src)),
                target: CellsService.node_id(file.file, Position::from(dst)),
                link_kind: Symbol::from(1_u32),
                file: file.file,
                span: ryo_language::ByteSpan {
                    start: Offset::from(src),
                    end: Offset::from(dst),
                },
            });
        }
    }
    key(Column::TokenLink(TokenLinkColumn::Source)) |file, _words, key, rows| {
        let wanted = u32::from(CellsService.node_position(NodeId::from(u64::from(key))));
        for &(src, dst) in &file.links {
            if src == wanted {
                rows.write(TokenLinkRow {
                    source: CellsService.node_id(file.file, Position::from(src)),
                    target: CellsService.node_id(file.file, Position::from(dst)),
                    link_kind: Symbol::from(1_u32),
                    file: file.file,
                    span: ryo_language::ByteSpan {
                        start: Offset::from(src),
                        end: Offset::from(dst),
                    },
                });
            }
        }
    }
}

impl<I: instrumentation::Instruments, D: ryo_language::Dictionaries>
    ryo_language::SyntaxRenderer<ConnWalk<I, D>> for ConnWalk<I, D>
{
    const SUPPORT: ryo_language::RenderSupport = ryo_language::RenderSupport::Supported;

    fn render(
        file: &mut ConnFileState<D>,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        if u32::from(request.node).is_multiple_of(2_u32) {
            let text = file
                .dictionaries
                .intern(words, TextBytes::from(&b"rendered-expr"[..]));
            Ok(RenderOutcome::Rendered(text))
        } else {
            Ok(RenderOutcome::Unsupported(RenderReason::from(1_u8)))
        }
    }
}

/// Scoped fixture binding for one provider, writer, scratch buffer and visitor.
pub(crate) struct WalkUseCaseImpl<T>(
    /// Dependencies borrowed for this operation.
    T,
);

impl<T> From<T> for WalkUseCaseImpl<T> {
    fn from(parts: T) -> Self {
        Self(parts)
    }
}

impl<I: instrumentation::Instruments, D: ryo_language::Dictionaries> WalkProviderServicePort
    for ConnWalk<I, D>
{
    type UseCase<'a, 'tree: 'a, V: ParsedVisitServicePort<Self> + 'a> = WalkUseCaseImpl<(
        &'a Self,
        &'a mut FileTreeWriter<'tree, Self::Instruments>,
        &'a mut Self::Scratch,
        &'a mut V,
    )>;

    type Scratch = ();

    const KIND_COUNT: Count = ryo_table::table::service::count_from_le_bytes(4_usize.to_le_bytes());

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("")
    }

    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        std::slice::from_ref(&NAMED_SCHEMA)
    }

    fn recognizes(&self, _path: SourcePath<'_>) -> Recognition {
        Recognition::Reads
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<
    I: instrumentation::Instruments,
    D: ryo_language::Dictionaries,
    V: ParsedVisitServicePort<ConnWalk<I, D>>,
> WalkUseCase for WalkUseCaseImpl<(&ConnWalk<I, D>, &mut FileTreeWriter<'_, I>, &mut (), &mut V)>
{
    fn walk(&mut self, _request: WalkRequest<'_>) -> Result<(), WalkError> {
        Ok(())
    }
}

/// The connection fixture examines each supplied file during its fill pass.
struct ConnAnalyzedSource;

ryo_language::reads! {
    ConnAnalyzedSource => ryo_language::AnalyzedSource, manifests(()) |input, _symbols|
    model files: &[FilePath] = (Some(input.request.files)) {
        each (0_usize..files.len()) as index {
            row { path: value(FileId::from(u32::try_from(index).ok()?)) }
        }
    }
}

/// Minimal `ProjectUseCase` linked alongside `ConnWalk` to exercise `LanguagePort` dispatch.
pub(crate) struct ConnProject;

impl ProjectUseCase for ConnProject {
    type Derived = ();
    type PerFile = ryo_language::NoPerFileProject;

    fn receipt<'a>(
        &'a self,
        observed: &'a ryo_language::ObservedEntries,
    ) -> &'a [ryo_language::EntryObservation] {
        observed.as_slice()
    }

    fn per_file(&self) -> ryo_language::PerFileHandle<'_, Self::PerFile> {
        ryo_language::PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        MANIFEST_NAMES
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        if MANIFEST_NAMES
            .iter()
            .any(|name| path.as_ref().ends_with(<&str>::from(*name)))
        {
            PrimaryFileRole::Configuration
        } else {
            PrimaryFileRole::Source
        }
    }

    fn entry_source(&self) -> ryo_language::ProjectEntrySource<'_, Self> {
        ryo_language::ProjectEntrySource::Provider(self, |_project, request, out| {
            for manifest in request.manifests {
                out.0.push(manifest.path.clone());
            }
        })
    }

    fn resolve(
        &self,
        request: &ProjectRequest<'_>,
    ) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: request.observed_entries.as_slice().to_vec(),
            derived: (),
        })
    }

    fn package_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::PackageDependency, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::WorkspaceMember, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }

    fn source_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::SourceDependency, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::AnalyzedSource, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        ryo_language::reads_manifests::<ConnAnalyzedSource, _>()
    }

    fn file_package<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::FilePackage, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }

    fn module_identity<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::ModuleIdentity, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::ProjectNamespaceMembership, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::ManifestDiagnostic, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }
}

/// Static fixed vocabulary spellings exercised through `ConnectionService::fixed`.
pub(crate) const STATIC_FIXED_NAMES: [&str; 32] = [
    "self",
    "cls",
    "super",
    "return",
    "yield",
    "import",
    "from",
    "class",
    "def",
    "async",
    "await",
    "try",
    "except",
    "finally",
    "with",
    "raise",
    "match",
    "case",
    "type",
    "interface",
    "export",
    "const",
    "let",
    "var",
    "function",
    "struct",
    "enum",
    "trait",
    "impl",
    "pub",
    "mod",
    "use",
];

use crate::language_capture::FixtureEvent;
use ryo_language::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, FileTree, KindBits, Missing, NO_FIELD,
    NameText, ReportText, Rows, SyntaxErrorRow, TreeImpact, TreeWrite as _,
};
use ryo_table::{Shape, ShapeColumn};
use ryo_tree::tree_write;
/// Sink counting `SyntaxErrorRow` emissions from `ConnectionService::syntax_error_rows`.
#[derive(Default)]
pub(crate) struct SyntaxErrorCounter {
    /// Total diagnostic rows written.
    pub(crate) count: u64,
}

impl Rows<SyntaxErrorRow> for SyntaxErrorCounter {
    fn write(&mut self, _row: SyntaxErrorRow) {
        self.count = self.count.saturating_add(1_u64);
    }

    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}

    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
}

/// Build the owned shape once from the ordered field declarations.
fn columns(fields: &[(&str, CellKind)]) -> Shape {
    Shape::from(
        fields
            .iter()
            .map(|&(name, kind)| ShapeColumn {
                name: name.to_owned().into(),
                kind,
            })
            .collect::<Vec<_>>(),
    )
}
/// Builds the 5-column shape matching `TokenLinkRow`.
pub(crate) fn token_link_shape() -> Shape {
    columns(&[
        ("source", CellKind::Node),
        ("target", CellKind::Node),
        ("link_kind", CellKind::Symbol),
        ("file", CellKind::File),
        ("span", CellKind::Span),
    ])
}
/// Builds the 3-column shape matching `NAMED_SCHEMA`.
pub(crate) fn named_shape() -> Shape {
    columns(&[
        ("label", CellKind::Symbol),
        ("file", CellKind::File),
        ("rank", CellKind::Number),
    ])
}

/// Builds a `FileTree` holding all diagnostics recorded in `events`.
pub(crate) fn build_diagnostic_tree<I>(
    kit: &I,
    events: &[FixtureEvent],
    vocab_kinds: u16,
) -> FileTree<I>
where
    I: instrumentation::Instruments,
{
    let mut tree = FileTreeFactory::new(kit.clone()).empty();
    let kind_count = usize::from(vocab_kinds).max(2_usize);
    let mut writer = tree_write::service::writer(&mut tree, Count::from(kind_count));
    writer.enter_node(KindBits::from(0_u16), NO_FIELD, Offset::from(0_u32));
    for event in events {
        if let FixtureEvent::Diagnose {
            start,
            end,
            message,
        } = event
        {
            writer.diagnose_with_metadata(
                Offset::from(*start),
                Offset::from(*end),
                NameText::from(message.as_str()),
                DiagnosticMetadata {
                    phase: DiagnosticPhase::Parse,
                    impact: TreeImpact::Incomplete,
                    code: DiagnosticCode::from("P001"),
                },
            );
        }
    }
    writer.leave_node(Offset::from(1_u32));
    let _finished = tree_write::service::finished(&mut writer);
    tree
}

/// Retain exact diagnostic rows and detect unexpected partial reports.
#[derive(Default)]
pub(crate) struct DiagnosticBatch {
    /// Ordered parser rows.
    pub(crate) rows: Vec<SyntaxErrorRow>,
    /// A partial report was emitted.
    pub(crate) incomplete: bool,
}

impl Rows<SyntaxErrorRow> for DiagnosticBatch {
    fn write(&mut self, row: SyntaxErrorRow) {
        self.rows.push(row);
    }
    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {
        self.incomplete = true;
    }
    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {
        self.incomplete = true;
    }
}

impl DiagnosticBatch {
    /// Decode all referenced symbol IDs before comparing the complete ordered row sequence.
    pub(crate) fn decoded(&self, words: &Dictionary) -> Result<Vec<String>, ReplayError> {
        use ryo_symbols::lookup::types::TextId;
        let text = |id: Symbol| {
            let bytes = &words[TextId::from(u32::from(id))];
            str::from_utf8(bytes).map_err(|error| ReplayError::new(error.to_string()))
        };
        self.rows
            .iter()
            .map(|row| {
                Ok(format!(
                    "{} {} {} {} {:?} {:?} {:?} {:?}",
                    u64::from(row.id),
                    u32::from(row.file),
                    u32::from(row.span.start),
                    u32::from(row.span.end),
                    text(row.message)?,
                    text(row.phase)?,
                    text(row.impact)?,
                    text(row.code)?
                ))
            })
            .collect()
    }
}

/// Decode the captured diagnostic input and the separately pinned decoded rows.
pub(crate) fn diagnostic_input(
    kit: &ComponentKit,
    capture: &Capture,
) -> Result<(FileTree<ComponentKit>, FileId, Vec<String>), ReplayError> {
    use crate::language_capture::decode_capture;
    let fixture = decode_capture(capture)?;
    let (index, file) = fixture
        .files
        .iter()
        .enumerate()
        .next_back()
        .ok_or_else(|| ReplayError::new("missing diagnostic file"))?;
    let tree = build_diagnostic_tree(kit, &file.events, fixture.vocab_kinds);
    let id =
        FileId::from(u32::try_from(index).map_err(|error| ReplayError::new(error.to_string()))?);
    let expected = str::from_utf8(capture.file("diagnostics.capture")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .lines()
        .map(str::to_owned)
        .collect();
    Ok((tree, id, expected))
}

use ryo_language::{
    LanguageBuild, LanguageConnection, LanguageName, LanguagePortService, Languages, LinkedProject,
    NumberedWalk, link,
};
use ryo_replay::{Capture, ComponentKit, Preparation, RecordingKit, ReplayError};

/// Restore the tree alone for one projection or both registrations for the complete export.
pub(crate) fn linked_grammars<const SINGLE: bool>(
    capture: &Capture,
    kit: &RecordingKit,
) -> Result<Preparation<LanguagePortService<ComponentKit>, String>, ReplayError> {
    let names = str::from_utf8(capture.file("registrations.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .lines()
        .collect::<Vec<_>>();
    let (tree, facts) = match names.as_slice() {
        [tree] if SINGLE => (tree, None),
        [tree, facts] if !SINGLE => (tree, Some(facts)),
        _ => {
            return Err(ReplayError::new(
                "wrong registration count for vocabulary replay",
            ));
        }
    };
    let kit = kit.at_point(if SINGLE {
        "ryo_language::connection::concepts::vocabulary::service::VocabularyExport.project"
    } else {
        "language.linked_vocabularies"
    });
    let dictionaries = ryo_symbols::factory::new(kit.clone());
    let numbered = link!(
        tree,
        walk: crate::numbered_fake::BatchWalkFactory::new(kit.clone(),
            std::collections::HashMap::new()),
        project: ConnProject,
        dictionaries: dictionaries.clone(),
        instruments: kit.clone(),
        register: &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService),
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    let mut languages = vec![numbered];
    if let Some(facts) = facts {
        let connection = link!(
            facts,
            walk: ConnFactory(kit.clone(),dictionaries),
            project: ConnProject,
            dictionaries: dictionaries.clone(),
            instruments: kit.clone(),
            register: &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        languages.push(connection);
    }
    let expected = str::from_utf8(capture.file("grammar.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .to_owned();
    Ok(Preparation {
        prepared: LanguagePortService::new(Languages(languages), kit),
        expected,
    })
}

/// Decode the ordered grammar slots after the measured projection.
pub(crate) fn grammar_lines(
    actual: ryo_relations::description::types::KindVocabularies,
) -> Vec<String> {
    let mut lines = Vec::new();
    for grammar in actual.0 {
        lines.push(format!("language {:?}", String::from(grammar.language)));
        for kind in grammar.kinds {
            lines.push(format!("kind {:?}", String::from(kind)));
        }
        for field in grammar.fields {
            lines.push(format!("field {:?}", String::from(field)));
        }
        for fixed in grammar.fixed {
            lines.push(format!("fixed {:?}", String::from(fixed)));
        }
    }

    lines
}

/// Checked inputs consumed once by the ordinary registration boundary.
pub(crate) type Registration<D> = (
    LanguageName,
    LanguageBuild,
    NumberedWalk<ConnFactory<ComponentKit, D>, ComponentKit, D, ryo_language::SymbolTableService>,
    LinkedProject<ConnProject, ComponentKit>,
);

/// Prepare the checked engines before timing their shared registration.
pub(crate) fn registration<D>(
    capture: &Capture,
    kit: ComponentKit,
    dictionaries: D,
) -> Result<Preparation<Option<Registration<D>>, String>, ReplayError>
where
    D: ryo_language::Dictionaries<Instruments = ComponentKit>,
{
    let request = str::from_utf8(capture.file("request.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let mut fields = request.lines();
    let (Some(name), Some(build), None) = (fields.next(), fields.next(), fields.next()) else {
        return Err(ReplayError::new("expected registration name and build"));
    };
    let factory = ConnFactory(kit.clone(), dictionaries.clone());
    let walk = NumberedWalk::try_from((
        factory,
        dictionaries,
        || ryo_language::SymbolTableService,
        kit.clone(),
    ))
    .map_err(|error| ReplayError::new(error.to_string()))?;
    let project = LinkedProject::new(ConnProject, kit);
    let expected = str::from_utf8(capture.file("connection.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .to_owned();
    Ok(Preparation {
        prepared: Some((
            LanguageName::from(name.to_owned()),
            LanguageBuild::from(build.to_owned()),
            walk,
            project,
        )),
        expected,
    })
}

/// Read both erased engines through a clone and compare their exact registration.
pub(crate) fn verify_registration(
    expected: &str,
    actual: Option<LanguageConnection<ComponentKit>>,
) -> Result<(), ReplayError> {
    let original = actual.ok_or_else(|| ReplayError::new("missing language registration"))?;
    let linked = original.clone();
    let mut lines = vec![
        linked.name().as_ref().to_owned(),
        linked.build().as_ref().to_owned(),
        usize::from(linked.walk().kind_count()).to_string(),
    ];
    lines.extend(
        linked
            .project()
            .manifest_names()
            .iter()
            .map(|name| <&str>::from(*name).to_owned()),
    );
    lines.push(format!(
        "shared walk {}",
        std::ptr::eq(original.walk(), linked.walk())
    ));
    lines.push(format!(
        "shared project {}",
        std::ptr::eq(original.project(), linked.project())
    ));
    lines
        .iter()
        .map(String::as_str)
        .eq(expected.lines())
        .then_some(())
        .ok_or_else(|| ReplayError::new(format!("registration differs: {lines:?}")))
}
