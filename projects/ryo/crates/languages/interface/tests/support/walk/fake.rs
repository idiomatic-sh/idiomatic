//! Primary local walk language double and `FileProject` double for `ryo_language` contract suites.
use crate::recorder::PointLog;
use crate::subject::author::concepts::decoded::constants::FLOAT_TEXT_BYTES;
use crate::subject::author::types::{
    ByteSlice, Bytes, FilePath, FixedNames, FixedWord, ObservedEntries, ObservedEntryState,
    ProjectSearchScope, SourcePath, SyntaxCompleteness, ToolMessage,
};
use crate::subject::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use crate::subject::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::subject::connection::concepts::fixed::interface::FixedServicePort as _;
use crate::subject::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use crate::subject::connection::concepts::parsed_file_visit::types::ParsedFile;
use crate::subject::connection::concepts::source_words::types::SourceWords;
use crate::subject::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary, WordForm,
};
use crate::subject::connection::errors::WalkError;
use crate::subject::connection::types::{
    Coverage, FileColumn, FileCompleteness, FileRelation, FileRows, Fill, FillCompleteness,
    FillExtent, ProjectUse, Recognition, WalkRequest,
};
use crate::subject::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use crate::subject::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use crate::subject::walk::concepts::walk_provider::interface::WalkServicePort;
use instrumentation::Off;
use ryo_language::Demand;
use ryo_language::TextCarriage;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort;
use ryo_language::connection::concepts::fillers::interface::NamedFills;
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::walk::concepts::walk_provider::types::EmptyScratchReader;
use ryo_relations::catalog::schema::{
    Function, FunctionRow, SyntaxErrorRow, TokenLink, TokenLinkColumn, TokenLinkRow,
};
use ryo_relations::catalog::types::{Column, Expansions, NameRef, OptionalCapability, Relation};
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::{FileId, NodeId};
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{AbsenceCause, ReasonName, Symbol, UnknownName, UnknownReason};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ShapeColumn;
use ryo_table::table::types::{CellKind, CellWord, Count, NameText, Offset, Position};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::tree_read::types::{Element, FieldCode, FileColumns, FileSummary};
use std::path::Path;
use std::sync::OnceLock;

/// Grammar kind for the file root node.
const KIND_ROOT: u16 = 1;
/// Grammar kind for a function token.
const KIND_WORD: u16 = 2;
/// Shared skip directory declared by both `FixtureWalk` and `SecondWalk`.
pub(crate) const SHARED_SKIP: SkippedDirectory = SkippedDirectory::literal(b".cache");
/// Skip directory declared only by `FixtureWalk`.
pub(crate) const FIXTURE_SKIP: SkippedDirectory = SkippedDirectory::literal(b"target");
/// Skip directory declared only by `SecondWalk`.
pub(crate) const SECOND_SKIP: SkippedDirectory = SkippedDirectory::literal(b"dist");

/// Returns the static `fixture_tag` named file-scope relation schema.
pub(crate) fn fixture_tag() -> &'static FileRelation {
    &fixture_named_declarations()[0]
}

/// Returns the static slice of named file-scope relations declared by `FixtureWalk`.
fn fixture_named_declarations() -> &'static [FileRelation] {
    static COLS: OnceLock<[FileColumn; 2]> = OnceLock::new();
    static DECLS: OnceLock<[FileRelation; 1]> = OnceLock::new();
    DECLS.get_or_init(|| {
        let cols = COLS.get_or_init(|| {
            [
                FileColumn {
                    name: NameRef::from("node"),
                    kind: CellKind::Node,
                },
                FileColumn {
                    name: NameRef::from("label"),
                    kind: CellKind::Symbol,
                },
            ]
        });
        [FileRelation {
            name: NameRef::from("fixture_tag"),
            columns: cols,
        }]
    })
}

/// Returns the static unknown reasons declared by `FixtureWalk`.
fn fixture_reasons() -> &'static [UnknownName] {
    static REASONS: OnceLock<[UnknownName; 2]> = OnceLock::new();
    REASONS.get_or_init(|| {
        [
            UnknownName {
                reason: UnknownReason::from(1_u8),
                text: ReasonName::from("unresolved-symbol"),
            },
            UnknownName {
                reason: UnknownReason::from(2_u8),
                text: ReasonName::from("shared-reason"),
            },
        ]
    })
}

/// Builds a `Shape` matching every declared column of `relation`.
pub(crate) fn named_shape(relation: &FileRelation) -> Shape {
    let cols = relation.columns.iter().map(|col| ShapeColumn {
        name: <&str>::from(col.name).to_owned().into(),
        kind: col.kind,
    });
    Shape::from(cols.collect::<Vec<_>>())
}

/// Primary local fixture language walk supporting `Function`, keyed `TokenLink`, `SyntaxError`, and `fixture_tag`.
#[derive(Clone)]
pub(crate) struct FixtureWalk<D, Q> {
    /// Function reader bound to the selected dictionary implementation.
    functions: FixtureFunction<PointLog, D>,
    /// Diagnostic writer recording on this worker.
    diagnostics: Q,
    /// Selected recorder shared with the worker.
    kit: PointLog,
    /// Optional forced refusal returned from `walk`.
    force_error: Option<WalkError>,
}

impl<D: Dictionaries> FixtureWalk<D, ()> {
    /// Builds a fresh fixture worker.
    pub(crate) fn factory(
        kit: PointLog,
        dictionaries: D,
    ) -> impl WalkFactoryServicePort<
        Worker = FixtureWalk<D, impl DiagnosticsServicePort + Clone + Send + Sync + 'static>,
    > + Clone {
        move || Self::new(kit.clone(), dictionaries.clone())
    }

    /// Creates a healthy fixture worker.
    pub(crate) fn new(
        kit: PointLog,
        dictionaries: D,
    ) -> FixtureWalk<D, impl DiagnosticsServicePort + Clone> {
        FixtureWalk {
            diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                kit.clone(),
                dictionaries.clone(),
                ryo_relations::cells::factory::new(Off),
            ),
            functions: FixtureFunction {
                dictionaries,
                instruments: kit.clone(),
            },
            kit,
            force_error: None,
        }
    }
    /// Creates workers that refuse every file with `error`.
    pub(crate) fn refusing(
        error: WalkError,
        kit: PointLog,
        dictionaries: D,
    ) -> impl WalkFactoryServicePort<
        Worker = FixtureWalk<D, impl DiagnosticsServicePort + Clone + Send + Sync + 'static>,
    > + Clone {
        move || FixtureWalk {
            force_error: Some(error),
            ..Self::new(kit.clone(), dictionaries.clone())
        }
    }
}

/// Per-file state lent to `FixtureWalk`'s fillers.
pub(crate) struct FixtureFile<'f> {
    /// Finished syntax tree lent for this file.
    tree: &'f FileColumns,
    /// Raw source bytes of this file.
    source: ByteSlice<'f>,
    /// File identifier of this file.
    file: FileId,
    /// Path of this file.
    path: SourcePath<'f>,
    /// Whether `Function` should also emit partial evidence.
    mark_partial: bool,
}

/// Collects token positions in preorder for `FixtureFile`.
fn token_positions(tree: &FileColumns) -> Vec<Position> {
    (0..usize::from(FileSummary::from(tree).elements))
        .map(|index| Position::from(u32::try_from(index).unwrap_or(u32::MAX)))
        .filter(|&at| Element::from((tree, at)).kind == KindBits::from(KIND_WORD))
        .collect()
}

/// Fixed words shared by the fixture file model and its walk.
fn fixture_fixed_names() -> FixedNames {
    FixedNames(vec![NameText::from("pub"), NameText::from("fn")])
}

/// Writes adjacent token-link rows matching `keep`.
fn emit_token_links(
    file: &FixtureFile<'_>,
    rows: &mut impl Rows<TokenLinkRow>,
    keep: impl Fn(Position, Position) -> bool,
) {
    let link_kind = Symbol::from(u32::from(
        ryo_language::connection::concepts::fixed::factory::new(Off)
            .fixed(&fixture_fixed_names(), FixedWord::from(0_u32)),
    ));
    for pair in token_positions(file.tree).windows(2_usize) {
        if let &[source_pos, target_pos] = pair
            && keep(source_pos, target_pos)
        {
            rows.write(TokenLinkRow {
                source: ryo_relations::cells::factory::new(Off).node_id(file.file, source_pos),
                target: ryo_relations::cells::factory::new(Off).node_id(file.file, target_pos),
                link_kind,
                file: file.file,
                span: Element::from((file.tree, source_pos)).span,
            });
        }
    }
}

/// Whole-relation filler for `Function`.
#[derive(Clone)]
struct FixtureFunction<I, D> {
    /// Word operations selected for this worker.
    dictionaries: D,
    instruments: I,
}
ryo_language::fills! {
    FixtureFunction<I,D:Dictionaries> => Function, file<'f>(FixtureFile<'f>) |file, words, rows,_kit,owner| {
        let raw = <&[u8]>::from(file.source);
        for at in token_positions(file.tree) {
            let span = Element::from((file.tree,at)).span;
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(0_usize);
            let sym = Symbol::from(u32::from(owner.dictionaries.intern(words,TextBytes::from(raw.get(start..end).unwrap_or(&[])))));
            rows.write(FunctionRow { id: ryo_relations::cells::factory::new(Off).node_id(file.file, at), name: sym, file: file.file, span });
        }
        if file.mark_partial {
            rows.partial(ReportText::from("incomplete function scan"), Missing::Any);
        }
    }
}

/// Keyed filler for `TokenLink` keyed by `Source` and `Target`.
struct FixtureTokenLink<I> {
    instruments: I,
}
ryo_language::fills! {
    FixtureTokenLink<I> => TokenLink, file<'f>(FixtureFile<'f>) |file, _words, rows| {
        emit_token_links(file, rows, |_, _| true);
    }
    key(Column::TokenLink(TokenLinkColumn::Source)) |file, _words, key, rows| {
        let wanted = ryo_relations::cells::factory::new(Off).node_position(NodeId::from(u64::from(key)));
        emit_token_links(file, rows, |first, _| first == wanted);
    }
    key(Column::TokenLink(TokenLinkColumn::Target)) |file, _words, key, rows| {
        let wanted = ryo_relations::cells::factory::new(Off).node_position(NodeId::from(u64::from(key)));
        emit_token_links(file, rows, |_, second| second == wanted);
    }
}

macro_rules! fixture_skip_answered {
    (function $($rest:tt)*) => {};
    (token_link $($rest:tt)*) => {};
    (syntax_error $($rest:tt)*) => {};
    ($module:ident $($rest:tt)*) => { ryo_language::no_filler!($module $($rest)*); };
}

macro_rules! fixture_default_fillers {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(fixture_skip_answered, $module); )* )*
    };
}

macro_rules! compact_methods {
    ($(fn $name:ident($($params:tt)*) $(-> $ret:ty)? { $($body:tt)* })*) => {
        $(fn $name($($params)*) $(-> $ret)? { $($body)* })*
    };
}

impl<D: Dictionaries, Q: DiagnosticsServicePort + Clone + Send + Sync + 'static> Fillers
    for FixtureWalk<D, Q>
{
    type Instruments = PointLog;
    fn instruments(&self) -> &Self::Instruments {
        &self.kit
    }
    type File<'f> = FixtureFile<'f>;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(fixture_default_fillers);

    compact_methods! {
        fn function(&self,file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<FunctionRow>) -> Fill {
            let mut bound = ryo_language::fills!(@bind &self.functions,rows);
            match demand {
                Demand::Columns(_) | Demand::Exists => ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort::fill_all(&mut bound, ryo_language::connection::types::FillContext { file, words }),
                Demand::Key { .. } => ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort::fill_for_key(&mut bound, ryo_language::connection::types::FillContext { file, words }),
            }
        }
        fn token_link(&self,file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<TokenLinkRow>) -> Fill {
            let link=FixtureTokenLink{instruments:self.kit.clone()};
            let mut bound = ryo_language::fills!(@bind &link,rows,ryo_language::walk::factory::new(self.instruments().clone()));
            match demand {
                Demand::Columns(_) | Demand::Exists => ryo_language::connection::concepts::keyed_fill_dispatch::interface::KeyedFillDispatchServicePort::fill_all(&mut bound, ryo_language::connection::types::FillContext { file, words }),
                Demand::Key { column, key } => ryo_language::connection::concepts::keyed_fill_dispatch::interface::KeyedFillDispatchServicePort::fill_by_key(&mut bound, ryo_language::connection::types::FillContext { file, words }, *column, *key),
            }
        }
        fn syntax_error(&self,file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<SyntaxErrorRow>) -> Fill {
            for row in self.diagnostics.syntax_error_rows(ryo_tree::tree_read::types::DiagnosticRows::from(file.tree), file.file, words){rows.write(row);}
            Fill::Written(match demand { Demand::Columns(_) | Demand::Exists => FillExtent::Asked, Demand::Key { .. } => FillExtent::Whole })
        }
        fn completeness(&self,_: &Self::File<'_>) -> FileCompleteness {
            FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
        }
        fn coverage(&self, relation: Relation) -> Coverage {
            if matches!(relation, Relation::Function | Relation::TokenLink | Relation::SyntaxError) { Coverage::Answers }
            else if relation == Relation::Scope { Coverage::Absent(AbsenceCause::NotYetRead) }
            else { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        }
        fn fills_are_complete(&self,file: &Self::File<'_>) -> FillCompleteness {
            if file.mark_partial { FillCompleteness::Incomplete } else { FillCompleteness::Complete }
        }
        fn notes(&self) -> ryo_language::connection::concepts::fillers::interface::FileNotes<Self> {
            ryo_language::connection::concepts::fillers::interface::FileNotes::FromFile(|_, file, out| {
            let mut buf = Vec::from(core::mem::replace(out, Bytes::empty()));
            buf.extend_from_slice(b"fixture:");
            buf.extend_from_slice(file.path.as_ref().as_bytes());
            *out = Bytes::from(buf);
        })
        }
        fn spells(&self, kind: KindBits) -> TextCarriage {
            if kind == KindBits::from(KIND_WORD) { TextCarriage::Carries } else { TextCarriage::Omitted }
        }
        fn vocabulary(&self) -> WalkVocabulary {
            WalkVocabulary {
                grammar: Vec::new(),
                roots: Vec::new(),
                node_kinds: 0_usize.into(),
                kinds: WalkKinds(vec![NameText::from("blank"), NameText::from("root"), NameText::from("word")]),
                fields: FieldNames(vec![NameText::from(""), NameText::from("name")]),
                fixed: fixture_fixed_names(),
            }
        }
    }
    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Provider(|worker, file, request, out| {
            let (tokens, expected_name) = (token_positions(file.tree), fixture_tag().name);
            let mut replies = Vec::with_capacity(request.relations.len());
            for (index, schema) in request.relations.iter().enumerate() {
                let Some(sink) = out.get_mut(index).filter(|_| schema.name == expected_name) else {
                    replies.push(Err(WalkError::Unsupported));
                    continue;
                };
                let (mut col_nodes, mut col_labels) = (sink.take(), sink.take());
                let label = worker
                    .functions
                    .dictionaries
                    .intern(request.words, TextBytes::from(&b"tag"[..]));
                for &at in &tokens {
                    col_nodes.0.push(CellWord::from(u64::from(
                        ryo_relations::cells::factory::new(Off).node_id(file.file, at),
                    )));
                    col_labels
                        .0
                        .push(CellWord::from(u64::from(u32::from(label))));
                }
                sink.column(col_nodes);
                sink.column(col_labels);
                if file.mark_partial {
                    replies.push(Ok(FileRows::Partial(ToolMessage::from(
                        "partial tag".to_owned(),
                    ))));
                } else {
                    replies.push(Ok(FileRows::Complete));
                }
            }
            replies
        })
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

impl<D: Dictionaries, Q: DiagnosticsServicePort + Clone + Send + Sync + 'static>
    WalkProviderServicePort for FixtureWalk<D, Q>
{
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;

    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }
    const KIND_COUNT: Count = FLOAT_TEXT_BYTES;

    compact_methods! {
        fn capabilities(&self) -> &'static [OptionalCapability] { &[] }
        fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> { ParseConfigurationIdentity::literal(b"fixture-walk-v1") }
        fn includes_expansions(&self, _: Relation) -> Expansions { Expansions::Excluded }
        fn named_declarations(&self) -> &'static [FileRelation] { fixture_named_declarations() }
        fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
            if Path::new(path.as_ref()).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("fx")) {
                Recognition::Reads
            } else {
                Recognition::Declines
            }
        }
        fn skips(&self) -> &'static [SkippedDirectory] { &[FIXTURE_SKIP, SHARED_SKIP] }
        fn source_words(&self) -> SourceWords { SourceWords::Undeclared }
        fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
            for (_, slot) in texts.iter().zip(out) {
                *slot = WordForm::NotIdentifier;
            }
        }
        fn unknown_reasons(&self) -> &'static [UnknownName] { fixture_reasons() }
        fn uses_project(&self) -> ProjectUse { ProjectUse::Ignores }
    }
}

impl<
    Tree: TreeRead,
    D: Dictionaries,
    Q: DiagnosticsServicePort + Clone + Send + Sync + 'static,
    V: ParsedVisitServicePort<FixtureWalk<D, Q>>,
> WalkServicePort
    for WalkUseCaseImpl<(
        &FixtureWalk<D, Q>,
        &mut Tree,
        &mut EmptyScratchReader,
        &mut V,
    )>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, _, visit) = &mut self.0;
        if let Some(error) = provider.force_error {
            return Err(error);
        }
        let raw = <&[u8]>::from(request.source);
        let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
        tree.enter_node(
            KindBits::from(KIND_ROOT),
            FieldCode::NO_FIELD,
            Offset::from(0_u32),
        );
        let mut cursor = 0_usize;
        while cursor < raw.len() {
            while cursor < raw.len() && raw[cursor].is_ascii_whitespace() {
                cursor += 1_usize;
            }
            let start = cursor;
            while cursor < raw.len() && !raw[cursor].is_ascii_whitespace() {
                cursor += 1_usize;
            }
            if start < cursor {
                let start_off = Offset::from(u32::try_from(start).unwrap_or(u32::MAX));
                let end_off = Offset::from(u32::try_from(cursor).unwrap_or(u32::MAX));
                match &raw[start..cursor] {
                    b"!" => tree.diagnose(start_off, end_off, NameText::from("bang-error")),
                    b"?" => {}
                    _ => tree.token(
                        KindBits::from(KIND_WORD),
                        FieldCode::NO_FIELD,
                        start_off,
                        end_off,
                    ),
                }
            }
        }
        tree.leave_node(end);
        let finished = tree.finished().as_ref();
        let mut state = FixtureFile {
            tree: finished,
            source: request.source,
            file: request.file,
            path: request.path,
            mark_partial: raw.contains(&b'?'),
        };
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// No-op `FileProject` double for single-file walks.
pub(crate) struct NoProject(ProjectSearchScope);
impl NoProject {
    /// Creates an undeclared `NoProject` handle.
    pub(crate) const fn undeclared() -> Self {
        Self(ProjectSearchScope::Undeclared)
    }
}
impl FileProject for NoProject {
    compact_methods! {
        fn entry(&self, _: &Path) -> ObservedEntryState { ObservedEntryState::Unknown }
        fn entries(&self, _: &[FilePath]) -> ObservedEntries { ObservedEntries::empty() }
        fn search_scope(&self) -> &ProjectSearchScope { &self.0 }
    }
}
