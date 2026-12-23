//! Local `WalkProviderServicePort`, `Fillers`, `LanguageConnection`, and `FileProject` doubles.
use crate::screen_fixture::DEMO_IDENTIFIERS;
use crate::subject::source_read::interface::SourceReadServicePort as CrossFileSource;
use crate::subject::source_read::types::ProjectSource;
use crate::{fake_store, graph, workers};
use instrumentation::{Instruments, OutcomeName, PointName};
use ryo_language::AbsenceCause;
use ryo_language::CellsServicePort;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Expansions;
use ryo_language::FileColumns;
use ryo_language::Function;
use ryo_language::FunctionRow;
use ryo_language::KindBits;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::OptionalCapability;
use ryo_language::Position;
use ryo_language::Relation;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::Symbol;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::TextBytes;
use ryo_language::TextCarriage;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::UnknownName;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::FixedNames;
use ryo_language::author::types::ManifestName;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::ProjectEntries;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort as FillDispatch;
use ryo_language::connection::concepts::fillers::interface::FileNotes;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use ryo_language::connection::concepts::fillers::interface::NamedFills;
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::manifest::types::PerFileSupport;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::manifest::types::Resolved;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort as _;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::concepts::vocabulary::types::ParseConfigurationIdentity;
use ryo_language::connection::concepts::vocabulary::types::SkippedDirectory;
use ryo_language::connection::concepts::vocabulary::types::WalkKinds;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::ProjectError;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::interface::ConnectionServicePort as _;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FileCompleteness;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::connection::types::LanguageBuild;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::ProjectUse;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{Fill, FillDemand};
use ryo_language::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::numbered::schema::{CheckedVocabulary, ReaderParts};
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as WalkUseCase;
use ryo_language::walk::concepts::walk_provider::types::EmptyScratchReader;

use ryo_relations::catalog::types::Provenance;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::description::types::LanguageName;
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_table::table::types::{ByteSpan, Count};
use ryo_tree::tree_read::types::FieldCode;
use ryo_tree::trees::interface::TreesServicePort;
use std::path::Path;

/// Grammar kind for the file root.
pub(crate) const KIND_ROOT: u16 = 1;
/// Grammar kind for a function token.
pub(crate) const KIND_FUNC: u16 = 2;
/// Grammar kind for a call token.
pub(crate) const KIND_CALL: u16 = 3;
/// Field code for token name.
pub(crate) const FIELD_NAME: u16 = 1;

/// Local language walk double supporting complete, syntax-recovered, partial, duplicate, and faulted files.
pub(crate) struct DemoWalk<I, D, C, A>(DemoFunctionItem<I, D, C>, A);

/// Creates a demo walk for each scan worker with the shared instrument type.
pub(crate) struct DemoWalkFactory<I, D, C, A>(I, D, C, A);

impl<
    I: Instruments,
    C: CellsServicePort + Clone + Send + Sync + 'static,
    A: DescriptionServicePort + Clone + Send + Sync + 'static,
    D: Words,
> WalkFactoryServicePort for DemoWalkFactory<I, D, C, A>
{
    type Worker = DemoWalk<I, D, C, A>;

    fn worker(&self) -> Self::Worker {
        DemoWalk(
            DemoFunctionItem {
                instruments: self.0.clone(),
                dictionaries: self.1.clone(),
                cells: self.2.clone(),
            },
            self.3.clone(),
        )
    }
}

/// Per-file state lent to `DemoWalk`'s fillers.
pub(crate) struct DemoFileState<'f> {
    tree: &'f FileColumns,
    file: FileId,
    source: &'f [u8],
    path: &'f str,
}

/// Filler writing `FunctionRow`s from `KIND_FUNC` tokens, plus scenario overrides by path.
struct DemoFunctionItem<I, D, C> {
    cells: C,
    dictionaries: D,
    instruments: I,
}

ryo_language::fills! {
    DemoFunctionItem<I,D:Words,C:CellsServicePort> => Function, file<'f>(DemoFileState<'f>) |file, words, rows, _kit, owner| {
        if file.path == "src/fault_span.ext" {
            let sym = Symbol::from(u32::from(owner.dictionaries.intern(words,TextBytes::from(&b"bad_span"[..]))));
            rows.write(FunctionRow {
                id: owner.cells.node_id(file.file, Position::from(1_u32)),
                name: sym,
                file: file.file,
                span: ByteSpan { start: Offset::from(0_u32), end: Offset::from(9_999_u32) },
            });
            return;
        }
        if file.path == "src/fault_file.ext" {
            let sym = Symbol::from(u32::from(owner.dictionaries.intern(words,TextBytes::from(&b"bad_file"[..]))));
            rows.write(FunctionRow {
                id: owner.cells.node_id(file.file, Position::from(1_u32)),
                name: sym,
                file: FileId::from(999_u32),
                span: ryo_language::Element::from((file.tree,Position::from(1_u32))).span,
            });
            return;
        }
        if file.path == "src/dup_funcs.ext" {
            let pos = Position::from(1_u32);
            let (id, span) = (owner.cells.node_id(file.file, pos), ryo_language::Element::from((file.tree,pos)).span);
            for label in [&b"first_fn"[..], &b"second_fn"[..]] {
                let sym = Symbol::from(u32::from(owner.dictionaries.intern(words,TextBytes::from(label))));
                rows.write(FunctionRow { id, name: sym, file: file.file, span });
            }
            return;
        }
        // This fixture has a single root and no embedded trees.
        let summary=ryo_language::FileSummary::from(file.tree);
        for idx in usize::from(summary.nodes)..usize::from(summary.elements) {
            let at = Position::from(u32::try_from(idx).unwrap_or(u32::MAX));
            if ryo_language::Element::from((file.tree,at)).kind == KindBits::from(KIND_FUNC)
            {
                let span = ryo_language::Element::from((file.tree,at)).span;
                let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(start);
                let text = file.source.get(start..end).unwrap_or(&[]);
                let sym = Symbol::from(u32::from(owner.dictionaries.intern(words,TextBytes::from(text))));
                rows.write(FunctionRow {
                    id: owner.cells.node_id(file.file, at),
                    name: sym,
                    file: file.file,
                    span,
                });
            }
        }
        if file.path == "src/partial_fill.ext" {
            rows.partial(ReportText::from("incomplete function fill"), Missing::Any);
        }
    }
}

macro_rules! all_but_demo_entry {
    (function $row:ident) => {};
    ($module:ident $row:ident) => {
        ryo_language::no_fillers!(@entry $module $row);
    };
}
macro_rules! all_but_demo {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( all_but_demo_entry!($module $row); )* )*
    };
}

impl<
    I: Instruments,
    C: CellsServicePort + Clone + Send + Sync + 'static,
    A: DescriptionServicePort + Clone + Send + Sync + 'static,
    D: Words,
> Fillers for DemoWalk<I, D, C, A>
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.0.instruments
    }
    type File<'f> = DemoFileState<'f>;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(all_but_demo);

    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        self.instruments().outcome(
            PointName::from("demo.function"),
            OutcomeName::from("filled"),
        );
        FillDispatch::filled(
            &mut ryo_language::fills!(@bind &self.0,rows),
            file,
            words,
            demand,
        )
    }

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        let syntax = if file.path == "src/syntax_err.ext" {
            SyntaxCompleteness::Incomplete
        } else {
            SyntaxCompleteness::Complete
        };
        FileCompleteness {
            syntax,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::Function || self.1.provenance_of(relation) == Provenance::Engine {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(&self, file: &Self::File<'_>) -> FillCompleteness {
        if file.path == "src/partial_fill.ext" {
            FillCompleteness::Incomplete
        } else {
            FillCompleteness::Complete
        }
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::FromFile(|_, _, out| {
            *out = Bytes::from(b"demo-notes".to_vec());
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        if kind == KindBits::from(KIND_FUNC) || kind == KindBits::from(KIND_CALL) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: 2_usize.into(),
            kinds: WalkKinds(vec![
                NameText::from("blank"),
                NameText::from("root"),
                NameText::from("function"),
                NameText::from("call"),
            ]),
            fields: FieldNames(vec![NameText::from(""), NameText::from("name")]),
            fixed: FixedNames(vec![NameText::from("fn")]),
        }
    }
}

/// Borrows the provider, tree writer, scratch and visitor for one file.
pub(crate) struct WalkUseCaseImpl<T>(
    /// Dependencies supplied by the walk factory.
    T,
);

impl<T> From<T> for WalkUseCaseImpl<T> {
    fn from(dependencies: T) -> Self {
        Self(dependencies)
    }
}

impl<
    I: Instruments,
    C: CellsServicePort + Clone + Send + Sync + 'static,
    A: DescriptionServicePort + Clone + Send + Sync + 'static,
    D: Words,
> WalkProviderServicePort for DemoWalk<I, D, C, A>
{
    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;
    const KIND_COUNT: Count = Count(4_usize);

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::literal(b"demo-walk-v1")
    }
    const FILL_DEMAND: fn(Relation) -> FillDemand = |relation| {
        if relation == Relation::Function {
            FillDemand::Wanted
        } else {
            FillDemand::Unwanted
        }
    };
    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }
    fn recognizes(&self, _path: SourcePath<'_>) -> Recognition {
        Recognition::Reads
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Declared { columns: &[] }
    }
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        DEMO_IDENTIFIERS.classify(texts, out);
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<
    I: Instruments,
    C: CellsServicePort + Clone + Send + Sync + 'static,
    A: DescriptionServicePort + Clone + Send + Sync + 'static,
    D: Words,
    Tree: TreeRead,
    V: ParsedVisitServicePort<DemoWalk<I, D, C, A>>,
> WalkUseCase
    for WalkUseCaseImpl<(
        &DemoWalk<I, D, C, A>,
        &mut Tree,
        &mut EmptyScratchReader,
        &mut V,
    )>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (worker, tree, _, visit) = &mut self.0;
        worker.instruments().outcome(
            PointName::from("demo.analysis"),
            OutcomeName::from(match request.fills {
                FillDemand::Unwanted => "skipped",
                FillDemand::Wanted => "requested",
            }),
        );
        let raw: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
        tree.enter_node(
            KindBits::from(KIND_ROOT),
            FieldCode::NO_FIELD,
            Offset::from(0_u32),
        );
        let mut idx = 0_usize;
        while idx < raw.len() {
            while idx < raw.len() && raw[idx].is_ascii_whitespace() {
                idx += 1_usize;
            }
            let start = idx;
            while idx < raw.len() && !raw[idx].is_ascii_whitespace() {
                idx += 1_usize;
            }
            if start < idx {
                let (kind, field) = if raw[start..idx].starts_with(b"call_") {
                    (KIND_CALL, FieldCode::NO_FIELD)
                } else {
                    (KIND_FUNC, FieldCode::from(FIELD_NAME))
                };
                // Deliberately lend an out-of-bounds spelling for fault-parity tests.
                let token_end = if &raw[start..idx] == b"<invalid-span>" {
                    raw.len() + 1
                } else {
                    idx
                };
                tree.token(
                    KindBits::from(kind),
                    field,
                    Offset::from(u32::try_from(start).unwrap_or(u32::MAX)),
                    Offset::from(u32::try_from(token_end).unwrap_or(u32::MAX)),
                );
            }
        }
        tree.leave_node(end);
        let finished = tree.finished().as_ref();
        let mut state = DemoFileState {
            tree: finished,
            file: request.file,
            source: raw,
            path: request.path.as_ref(),
        };
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// No-op `ProjectEngine` paired with `DemoWalk` inside `LanguageConnection`.
struct NoopProjectEngine;

impl ProjectEngine for NoopProjectEngine {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }
    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }
    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }
    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
    fn project(
        &self,
        _request: &ProjectRequest<'_>,
        _symbols: &mut Symbols,
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }
    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

/// Register the fixture grammar with its selected vocabulary and row policies.
pub(crate) fn demo_numbered<I, D>(
    kit: I,
    dictionaries: D,
    trees: impl TreesServicePort,
) -> impl NumberedServicePort
where
    I: Instruments,
    D: Words<Instruments = I>,
{
    let cells = ryo_relations::cells::factory::new(kit.clone());
    let table = ryo_language::author::concepts::symbol_table::factory::new(
        graph::terms(kit.clone()),
        kit.clone(),
    );
    let tokens = ryo_language::author::concepts::token_words::factory::new(table, kit.clone());
    let writers =
        ryo_language::connection::concepts::filler_writer::factory::new(cells.clone(), kit.clone());
    let visits = ryo_language::connection::concepts::parsed_file_visit::factory::new(
        ryo_language::connection::concepts::facts::factory::new(writers, kit.clone()),
        kit.clone(),
    );
    let checked = CheckedVocabulary::try_from((
        DemoWalkFactory(
            kit.clone(),
            dictionaries.clone(),
            cells,
            ryo_relations::description::factory::new(kit.clone()),
        ),
        ryo_language::author::factory::new(dictionaries, kit.clone()),
        &kit,
    ))
    .expect("valid demo grammar");
    let catalog = graph::relations(kit.clone());
    let description = ryo_relations::description::factory::new(kit.clone());
    ryo_language::walk::concepts::numbered::factory::new(
        checked,
        ReaderParts {
            tokens,
            trees,
            visits,
        },
        kit,
        catalog,
        description,
    )
}
/// Connect the checked fixture provider with the empty project reader.
pub(crate) fn demo_connection<I>(
    name: &str,
    kit: I,
) -> LanguageConnection<impl NumberedServicePort, impl ProjectEngine>
where
    I: Instruments,
{
    let walk = demo_numbered(
        kit.clone(),
        workers::dictionaries(kit.clone()),
        fake_store::trees(kit.clone()),
    );
    ryo_language::connection::factory::new(walk, NoopProjectEngine, kit).connect(
        LanguageName::from(name.to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
    )
}
/// Static `FileProject` double observing files as present.
pub(crate) struct DemoFileProject(pub ProjectSearchScope);

impl FileProject for DemoFileProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::File
    }
    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::from(
            paths
                .iter()
                .map(|path| EntryObservation {
                    path: path.clone(),
                    state: ObservedEntryState::File,
                })
                .collect::<Vec<_>>(),
        )
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

impl CrossFileSource for DemoFileProject {
    fn read_bytes(&self, _path: SourcePath<'_>) -> ProjectSource {
        ProjectSource::Unavailable
    }
}
