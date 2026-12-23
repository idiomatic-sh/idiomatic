//! Captured connection adapter for language interface replays.
use crate::connection_factory::{self, Choice};
use crate::language_capture;
use crate::language_capture::FixtureEvent;
use crate::numbered_fake::BatchWalkFactory;
use core::marker::PhantomData;
use instrumentation::Instruments;
use instrumentation::Off;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::facts::interface::FactsServicePort;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::concepts::fillers::types::SyntaxRendering;
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::typed_reader::interface::ConsumeServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_relations::cells::interface::CellsServicePort as _;

use ryo_language::author::concepts::token_words;
use ryo_language::author::types::{
    EntryObservation, FilePath, ManifestName, ObservedEntries, PrimaryFileRole, SourcePath,
};
use ryo_language::connection as language_connection;
use ryo_language::connection::concepts::fillers::interface::SyntaxRenderer;
use ryo_language::connection::concepts::fillers::interface::SyntaxWriter;
use ryo_language::connection::concepts::languages::types::Languages;
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::manifest::types::{ProjectRequest, Resolved, Support};
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as WalkEngine;
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::interface::ConnectionServicePort as _;
use ryo_language::connection::types::LanguageBuild;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::{
    FileColumn, FileRelation, ProjectUse, Recognition, WalkRequest,
};
use ryo_language::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use ryo_language::project::concepts::project_entry::interface::ProjectEntrySource;
use ryo_language::project::concepts::provider::interface::PerFileHandle;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_language::project::concepts::provider::types::NoPerFileReader;
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort;
use ryo_language::walk::concepts::walk_provider::types::EmptyScratchReader;
use ryo_language::{RenderOutcome, RenderReason};
use ryo_relations::catalog::schema::{
    AnalyzedSource, FilePackage, ManifestDiagnostic, ModuleIdentity, PackageDependency,
    ProjectNamespaceMembership, SourceDependency, SyntaxErrorRow, TokenLink, TokenLinkColumn,
    TokenLinkRow, WorkspaceMember,
};
use ryo_relations::catalog::types::NameRef;
use ryo_relations::catalog::types::{Column, Expansions, OptionalCapability, Relation};

use ryo_relations::cells::types::{FileId, NodeId};
use ryo_relations::description::types::LanguageName;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{AbsenceCause, Symbol, UnknownName};
use ryo_replay::{Capture, ComponentKit, Preparation, ReplayError};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, NameText, Offset, Position};
use ryo_table::table::types::{Count, ShapeColumn};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, FieldCode, KindBits, TreeImpact,
};
use ryo_tree::trees::interface::TreesServicePort as FileTrees;
use std::collections::HashMap;
use std::sync::Arc;

/// Declared columns for the benchmark named file-scope relation.
static NAMED_COLUMNS: &[FileColumn] = &[
    FileColumn {
        name: NameRef::literal("label"),
        kind: CellKind::Symbol,
    },
    FileColumn {
        name: NameRef::literal("file"),
        kind: CellKind::File,
    },
    FileColumn {
        name: NameRef::literal("rank"),
        kind: CellKind::Number,
    },
];

/// Benchmark named file-scope relation schema.
pub(crate) static NAMED_SCHEMA: FileRelation = FileRelation {
    name: NameRef::literal("bench_items"),
    columns: NAMED_COLUMNS,
};

/// Manifest basename recognized by the connection benchmark's linked language.
pub(crate) static MANIFEST_NAMES: &[ManifestName] = &[
    ManifestName::literal(b"pyproject.toml"),
    ManifestName::literal(b"package.json"),
    ManifestName::literal(b"Cargo.toml"),
];

/// Per-file state lent to `ConnectionService::file_source` during connection benchmarks.
pub(crate) struct ConnFileState {
    /// Numeric file identifier.
    pub(crate) file: FileId,
    /// Token-link `(source, target)` position pairs to emit.
    pub(crate) links: Vec<(u32, u32)>,
    /// Number of named relation rows to write per schema.
    pub(crate) named_rows: usize,
}

/// Benchmark `Fillers` + `WalkServicePort` exercising `fills!`, `named`, `render`, and `link!`.
pub(crate) struct ConnWalk<I, D>(pub(crate) ConnTokenLinkFill<I>, pub(crate) D);
impl<I, D> ConnWalk<I, D> {
    /// Pair the worker recorder with its dictionaries.
    pub(crate) fn new(instruments: I, dictionaries: D) -> Self {
        Self(ConnTokenLinkFill { instruments }, dictionaries)
    }
}

/// Binds the same kit for metadata and each replay worker.
pub(crate) struct ConnFactory<I, D>(pub(crate) I, pub(crate) D);

impl<I: Instruments, D: Dictionaries> WalkFactoryServicePort for ConnFactory<I, D> {
    type Worker = ConnWalk<I, D>;
    fn worker(&self) -> Self::Worker {
        ConnWalk::new(self.0.clone(), self.1.clone())
    }
}

/// Keyed `TokenLink` filler declared via `ryo_language::fills!`.
pub(crate) struct ConnTokenLinkFill<I> {
    /// Recorder selected for this connection's worker.
    pub(crate) instruments: I,
}

ryo_language::fills! {
    ConnTokenLinkFill<I> => TokenLink, file<'f>(ConnFileState) |file, _words, rows| {
        for &(src, dst) in &file.links {
            rows.write(TokenLinkRow {
                source: connection_factory::cells().node_id(file.file, Position::from(src)),
                target: connection_factory::cells().node_id(file.file, Position::from(dst)),
                link_kind: Symbol::from(1_u32),
                file: file.file,
                span: ryo_table::table::types::ByteSpan {
                    start: Offset::from(src),
                    end: Offset::from(dst),
                },
            });
        }
    }
    key(Column::TokenLink(TokenLinkColumn::Source)) |file, _words, key, rows| {
        let wanted = u32::from(connection_factory::cells().node_position(NodeId::from(u64::from(key))));
        for &(src, dst) in &file.links {
            if src == wanted {
                rows.write(TokenLinkRow {
                    source: connection_factory::cells().node_id(file.file, Position::from(src)),
                    target: connection_factory::cells().node_id(file.file, Position::from(dst)),
                    link_kind: Symbol::from(1_u32),
                    file: file.file,
                    span: ryo_table::table::types::ByteSpan {
                        start: Offset::from(src),
                        end: Offset::from(dst),
                    },
                });
            }
        }
    }
}

impl<I: Instruments, D: Dictionaries> SyntaxRenderer<ConnWalk<I, D>> for ConnWalk<I, D> {
    type Callback = SyntaxWriter<Self>;
    const RENDER: SyntaxRendering<SyntaxWriter<Self>> =
        SyntaxRendering::Supported(|worker, _file, request, words| {
            if u32::from(request.node).is_multiple_of(2_u32) {
                let text = worker
                    .1
                    .intern(words, TextBytes::from(&b"rendered-expr"[..]));
                Ok(RenderOutcome::Rendered(text))
            } else {
                Ok(RenderOutcome::Unsupported(RenderReason::from(1_u8)))
            }
        });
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

impl<I: Instruments, D: Dictionaries> WalkProviderServicePort for ConnWalk<I, D> {
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;

    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }

    const KIND_COUNT: Count = Count(4_usize);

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

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<Tree: TreeRead, I: Instruments, D: Dictionaries, V: ParsedVisitServicePort<ConnWalk<I, D>>>
    WalkServicePort
    for WalkUseCaseImpl<(&ConnWalk<I, D>, &mut Tree, &mut EmptyScratchReader, &mut V)>
{
    fn walk(&mut self, _request: WalkRequest<'_>) -> Result<(), WalkError> {
        Ok(())
    }
}

/// The connection fixture examines each supplied file during its fill pass.
struct ConnAnalyzedSource;

ryo_language::reads! {
    ConnAnalyzedSource => AnalyzedSource, manifests(()) |input, _symbols|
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
    type PerFile = NoPerFileReader;

    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
        observed.as_ref()
    }

    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile> {
        PerFileHandle::Unsupported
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

    fn entry_source(&self) -> ProjectEntrySource<'_, Self> {
        ProjectEntrySource::Provider(self, |_project, request, out| {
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
            observed_entries: request.observed_entries.as_ref().to_vec(),
            derived: (),
        })
    }

    fn package_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<PackageDependency, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<WorkspaceMember, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn source_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<SourceDependency, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn analyzed_source<Worker>(
        &self,
    ) -> Support<ManifestReader<AnalyzedSource, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(ConnAnalyzedSource, _)>)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn module_identity<Worker>(
        &self,
    ) -> Support<ManifestReader<ModuleIdentity, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ManifestDiagnostic, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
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
pub(crate) fn build_diagnostic_tree<T>(
    trees: &T,
    events: &[FixtureEvent],
    vocab_kinds: u16,
) -> T::File
where
    T: FileTrees,
{
    let mut tree = trees.empty();
    let kind_count = usize::from(vocab_kinds).max(2_usize);
    let writer = tree.writer(Count::from(kind_count));
    writer.enter_node(
        KindBits::from(0_u16),
        FieldCode::NO_FIELD,
        Offset::from(0_u32),
    );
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
    let _finished = writer.finished().as_ref();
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
pub(crate) fn diagnostic_input<T>(
    trees: &T,
    capture: &Capture,
) -> Result<(T::File, FileId, Vec<String>), ReplayError>
where
    T: FileTrees,
{
    let fixture = language_capture::decode_capture(capture)?;
    let (index, file) = fixture
        .files
        .iter()
        .enumerate()
        .next_back()
        .ok_or_else(|| ReplayError::new("missing diagnostic file"))?;
    let tree = build_diagnostic_tree(trees, &file.events, fixture.vocab_kinds);
    let id =
        FileId::from(u32::try_from(index).map_err(|error| ReplayError::new(error.to_string()))?);
    let expected = str::from_utf8(capture.file("diagnostics.capture")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .lines()
        .map(str::to_owned)
        .collect();
    Ok((tree, id, expected))
}

/// Check the tree grammar before the vocabulary projection starts.
pub(crate) fn grammar_walk<D>(
    kit: ComponentKit,
    dictionaries: D,
    trees: impl FileTrees,
) -> Result<impl WalkEngine, ReplayError>
where
    D: Dictionaries<Instruments = ComponentKit>,
{
    let cells = ryo_relations::cells::factory::new(kit.clone());
    crate::numbering::new(
        BatchWalkFactory::new(kit.clone(), HashMap::new()).with_cells(cells.clone()),
        dictionaries,
        || token_words::factory::new(crate::author_fixture::table(), Off),
        kit,
        trees,
        cells,
    )
    .map_err(|error| ReplayError::new(error.to_string()))
}
/// Check the fact grammar independently from registration.
pub(crate) fn fact_walk<D>(
    kit: ComponentKit,
    dictionaries: D,
    trees: impl FileTrees,
) -> Result<impl WalkEngine, ReplayError>
where
    D: Dictionaries<Instruments = ComponentKit>,
{
    crate::numbering::new(
        ConnFactory(kit.clone(), dictionaries.clone()),
        dictionaries,
        || token_words::factory::new(crate::author_fixture::table(), Off),
        kit,
        trees,
        connection_factory::cells(),
    )
    .map_err(|error| ReplayError::new(error.to_string()))
}
/// Two grammar alternatives with one project type.
type Registry<T, W, P> = Languages<Choice<T, W>, P>;
/// Validated grammar registry and measurement kit.
type GrammarInput<T, W, P> = (Registry<T, W, P>, ComponentKit);
/// Restore the tree alone for one projection or both registrations for the complete export.
pub(crate) fn linked_grammars<const SINGLE: bool, T, W, P>(
    capture: &Capture,
    (kit, tree_walk, fact_walk, select): (
        ComponentKit,
        impl FnOnce() -> Result<T, ReplayError>,
        impl FnOnce() -> Result<W, ReplayError>,
        impl Fn() -> P,
    ),
) -> Result<Preparation<GrammarInput<T, W, P>, String>, ReplayError>
where
    T: WalkEngine,
    W: WalkEngine,
    P: ProjectEngine,
{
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
    let tree_walk = tree_walk()?;
    let build = || LanguageBuild::from(env!("CARGO_PKG_VERSION").to_owned());
    let numbered =
        language_connection::factory::new(Choice::First(tree_walk), select(), kit.clone())
            .connect(LanguageName::from((*tree).to_owned()), build());
    let languages = if let Some(facts) = facts {
        let walk = fact_walk()?;
        let connection =
            language_connection::factory::new(Choice::Second(walk), select(), kit.clone())
                .connect(LanguageName::from((*facts).to_owned()), build());
        Languages(vec![numbered, connection])
    } else {
        Languages(vec![numbered])
    };
    let expected = str::from_utf8(capture.file("grammar.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .to_owned();
    Ok(Preparation {
        prepared: (languages, kit),
        expected,
    })
}

/// Checked inputs consumed once by the ordinary registration boundary.
pub(crate) type Registration<W, P> = (ComponentKit, LanguageName, LanguageBuild, W, P);
/// Prepare the checked engines before timing their shared registration.
pub(crate) fn registration<W, P>(
    capture: &Capture,
    (kit, fact_walk, select): (
        ComponentKit,
        impl FnOnce() -> Result<W, ReplayError>,
        impl Fn() -> P,
    ),
) -> Result<Preparation<Option<Registration<W, P>>, String>, ReplayError>
where
    W: WalkEngine,
    P: ProjectEngine,
{
    let request = str::from_utf8(capture.file("request.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let mut fields = request.lines();
    let (Some(name), Some(build), None) = (fields.next(), fields.next(), fields.next()) else {
        return Err(ReplayError::new("expected registration name and build"));
    };
    let walk = fact_walk()?;
    let project = select();
    let expected = str::from_utf8(capture.file("connection.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .to_owned();
    Ok(Preparation {
        prepared: Some((
            kit,
            LanguageName::from(name.to_owned()),
            LanguageBuild::from(build.to_owned()),
            walk,
            project,
        )),
        expected,
    })
}

/// Read both typed engines through a clone and compare their exact registration.
pub(crate) fn verify_registration<W, P>(
    expected: &str,
    actual: Option<LanguageConnection<W, P>>,
) -> Result<(), ReplayError>
where
    W: WalkEngine,
    P: ProjectEngine,
{
    let original = actual.ok_or_else(|| ReplayError::new("missing language registration"))?;
    let linked = original.clone();
    let mut lines = vec![
        linked.as_ref().identity.name.as_ref().to_owned(),
        linked.as_ref().identity.build.as_ref().to_owned(),
        usize::from(linked.as_ref().walk.kind_count()).to_string(),
    ];
    lines.extend(
        linked
            .as_ref()
            .project
            .manifest_names()
            .iter()
            .map(|name| <&str>::from(*name).to_owned()),
    );
    lines.push(format!(
        "shared walk {}",
        Arc::ptr_eq(&original.as_ref().walk, &linked.as_ref().walk)
    ));
    lines.push(format!(
        "shared project {}",
        Arc::ptr_eq(&original.as_ref().project, &linked.as_ref().project)
    ));
    lines
        .iter()
        .map(String::as_str)
        .eq(expected.lines())
        .then_some(())
        .ok_or_else(|| ReplayError::new(format!("registration differs: {lines:?}")))
}

/// Bind the chosen fact policy to a worker.
pub(crate) fn bind_facts<'a, W, F>(factory: &'a F, worker: &'a W) -> F::Session<'a, W>
where
    W: FillersServicePort,
    F: FactsServicePort<W::Instruments>,
{
    F::Session::from((factory, worker))
}

/// Verify the metadata transferred to each deferred consumer against its originating provider.
pub(crate) struct FileMetadata<'a, F>(pub(crate) &'a F, pub(crate) &'a mut usize);
impl<F: FileFactsServicePort> ConsumeServicePort for FileMetadata<'_, F> {
    fn consume(self, file: NumberedFile<'_>, _symbols: &mut Symbols) {
        *self.1 += 1;
        assert_eq!(
            file.completeness,
            self.0.completeness(),
            "consumer sees the supplied file completeness"
        );
        assert_eq!(
            ByteSlice::from(file.notes),
            ByteSlice::from(&b""[..]),
            "this replay has no project notes"
        );
    }
}
