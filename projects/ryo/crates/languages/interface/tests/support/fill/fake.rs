//! Synthetic provider for allocation checks.
use crate::subject::author::types::{FixedNames, SourcePath, SyntaxCompleteness};
use crate::subject::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::subject::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use crate::subject::connection::concepts::parsed_file_visit::types::ParsedFile;
use crate::subject::connection::concepts::source_words::types::SourceWords;
use crate::subject::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary, WordForm,
};
use crate::subject::connection::errors::WalkError;
use crate::subject::connection::types::{
    Coverage, FileCompleteness, FileRelation, Fill, FillCompleteness, ProjectUse, Recognition,
    WalkRequest,
};
use crate::subject::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use crate::subject::walk::concepts::walk_provider::interface::WalkServicePort;
use instrumentation::Off;
use ryo_language::Demand;
use ryo_language::TextCarriage;
use ryo_language::connection::concepts::fillers::interface::NamedFills;
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::walk::concepts::walk_provider::types::EmptyScratchReader;
use ryo_relations::catalog::schema::{
    Function, FunctionRow, TokenLink, TokenLinkColumn, TokenLinkRow,
};
use ryo_relations::catalog::types::{Column, Expansions, OptionalCapability, Relation};
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::{FileId, NodeId};
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{AbsenceCause, Symbol, UnknownName};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::{Count, NameText, Offset, Position};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::tree_read::types::{Element, FieldCode, FileColumns};

/// Number of repeated `partial` / `partial_at` calls issued after the first partial report.
const EXTRA_PARTIALS: usize = 16;
/// Grammar kind for the file root.
const KIND_ROOT: u16 = 1;
/// Grammar kind for each function token.
const KIND_FUNC: u16 = 2;

/// Local fixture language double filling whole `Function` and keyed `TokenLink` across files.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PooledFillWalk;

/// Per-file state lent to `Function` and `TokenLink` filling.
pub(crate) struct PooledFillState<'f> {
    /// Finished file tree lent for this visit.
    tree: &'f FileColumns,
    /// Identifier of the visited file.
    file: FileId,
    /// Extra `partial` / `partial_at` calls to emit after the first (`None` = complete).
    extra_partials: Option<usize>,
}

/// Whole-relation filler emitting one `FunctionRow` per `KIND_FUNC` token and optional partial reports.
struct PooledFunctionItem<I> {
    /// Recorder used by the generated fill implementation.
    instruments: I,
}

ryo_language::fills! {
    PooledFunctionItem<I> => Function, file<'f>(<PooledFillWalk as Fillers>::File<'f>) |file, _words, rows| {
        for index in 0..usize::from(ryo_tree::tree_read::types::FileSummary::from(file.tree).elements) {
            let at = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
            if Element::from((file.tree,at)).kind == KindBits::from(KIND_FUNC)
            {
                rows.write(FunctionRow {
                    id: crate::visit_fixture::cells().node_id(file.file, at),
                    name: Symbol::from(1_u32),
                    file: file.file,
                    span: Element::from((file.tree,at)).span,
                });
            }
        }
        if let Some(extra) = file.extra_partials {
            rows.partial(ReportText::from("first partial report"), Missing::Any);
            repeat_partials(rows,file.file,extra);
        }
    }
}

/// Writes one `TokenLinkRow` between adjacent token positions `src` and `dst`.
fn write_link(file: &PooledFillState<'_>, src: u32, dst: u32, rows: &mut impl Rows<TokenLinkRow>) {
    let (start_pos, end_pos) = (Position::from(src), Position::from(dst));
    rows.write(TokenLinkRow {
        source: crate::visit_fixture::cells().node_id(file.file, start_pos),
        target: crate::visit_fixture::cells().node_id(file.file, end_pos),
        link_kind: Symbol::from(1_u32),
        file: file.file,
        span: Element::from((file.tree, start_pos)).span,
    });
}

/// Keyed filler for `TokenLink` answering whole, source-keyed, and target-keyed demands.
struct PooledTokenLinkItem<I> {
    /// Recorder used by the generated fill implementation.
    instruments: I,
}

ryo_language::fills! {
    PooledTokenLinkItem<I> => TokenLink, file<'f>(<PooledFillWalk as Fillers>::File<'f>) |file, _words, rows| {
        write_link(file, 1_u32, 2_u32, rows);
        write_link(file, 2_u32, 3_u32, rows);
    }
    key(Column::TokenLink(TokenLinkColumn::Source)) |file, _words, key, rows| {
        let at = u32::from(crate::visit_fixture::cells().node_position(NodeId::from(u64::from(key))));
        if at == 1_u32 || at == 2_u32 {
            write_link(file, at, at + 1_u32, rows);
        }
    }
    key(Column::TokenLink(TokenLinkColumn::Target)) |file, _words, key, rows| {
        let at = u32::from(crate::visit_fixture::cells().node_position(NodeId::from(u64::from(key))));
        if at == 2_u32 || at == 3_u32 {
            write_link(file, at - 1_u32, at, rows);
        }
    }
}

/// Emit an absent filler for a relation unless this fixture serves it.
macro_rules! all_but_pooled_entry {
    (function $row:ident) => {};
    (token_link $row:ident) => {};
    ($module:ident $row:ident) => { ryo_language::no_fillers!(@entry $module $row); };
}

/// Apply the pooled fixture’s exclusions to the complete relation catalog.
macro_rules! all_but_pooled {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( all_but_pooled_entry!($module $row); )* )*
    };
}

/// Expand the fixture’s compact method declarations into ordinary trait methods.
macro_rules! compact_methods {
    ($(fn $name:ident($($params:tt)*) $(-> $ret:ty)? { $($body:tt)* })*) => {
        $(fn $name($($params)*) $(-> $ret)? { $($body)* })*
    };
}

impl Fillers for PooledFillWalk {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = PooledFillState<'f>;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(all_but_pooled);

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    compact_methods! {
        fn function(&self,file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<FunctionRow>) -> Fill {
            let provider=PooledFunctionItem { instruments: Off };
            let mut bound = ryo_language::fills!(@bind &provider,rows);
            match demand {
                Demand::Columns(_) | Demand::Exists => ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort::fill_all(&mut bound, ryo_language::connection::types::FillContext { file, words }),
                Demand::Key { .. } => ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort::fill_for_key(&mut bound, ryo_language::connection::types::FillContext { file, words }),
            }
        }
        fn token_link(&self,file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<TokenLinkRow>) -> Fill {
            let provider=PooledTokenLinkItem { instruments: Off };
            let mut bound = ryo_language::fills!(@bind &provider,rows,ryo_language::walk::factory::new(*self.instruments()));
            match demand {
                Demand::Columns(_) | Demand::Exists => ryo_language::connection::concepts::keyed_fill_dispatch::interface::KeyedFillDispatchServicePort::fill_all(&mut bound, ryo_language::connection::types::FillContext { file, words }),
                Demand::Key { column, key } => ryo_language::connection::concepts::keyed_fill_dispatch::interface::KeyedFillDispatchServicePort::fill_by_key(&mut bound, ryo_language::connection::types::FillContext { file, words }, *column, *key),
            }
        }
        fn completeness(&self,_: &Self::File<'_>) -> FileCompleteness {
            FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
        }
        fn coverage(&self, relation: Relation) -> Coverage {
            if matches!(relation, Relation::Function | Relation::TokenLink) { Coverage::Answers } else { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        }
        fn fills_are_complete(&self,file: &Self::File<'_>) -> FillCompleteness {
            if file.extra_partials.is_some() { FillCompleteness::Incomplete } else { FillCompleteness::Complete }
        }
        fn notes(&self) -> ryo_language::connection::concepts::fillers::interface::FileNotes<Self> {
            ryo_language::connection::concepts::fillers::interface::FileNotes::Absent
        }
        fn spells(&self, kind: KindBits) -> TextCarriage {
            if kind == KindBits::from(KIND_FUNC) { TextCarriage::Carries } else { TextCarriage::Omitted }
        }
        fn vocabulary(&self) -> WalkVocabulary {
            WalkVocabulary {
                grammar: Vec::new(),
                roots: Vec::new(),
                node_kinds: 0_usize.into(),
                kinds: WalkKinds(vec![NameText::from("blank"), NameText::from("root"), NameText::from("function")]),
                fields: FieldNames(vec![NameText::from("")]),
                fixed: FixedNames(vec![NameText::from("fn")]),
            }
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

impl WalkProviderServicePort for PooledFillWalk {
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;

    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }
    const KIND_COUNT: Count = Count(3_usize);

    compact_methods! {
        fn capabilities(&self) -> &'static [OptionalCapability] { &[] }
        fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> { ParseConfigurationIdentity::literal(b"pooled-fill-v1") }
        fn includes_expansions(&self, _: Relation) -> Expansions { Expansions::Excluded }
        fn named_declarations(&self) -> &'static [FileRelation] { &[] }
        fn recognizes(&self, _: SourcePath<'_>) -> Recognition { Recognition::Reads }
        fn skips(&self) -> &'static [SkippedDirectory] { &[] }
        fn source_words(&self) -> SourceWords { SourceWords::Undeclared }
        fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
            for (_, slot) in texts.iter().zip(out) {
                *slot = WordForm::NotIdentifier;
            }
        }
        fn unknown_reasons(&self) -> &'static [UnknownName] { &[] }
        fn uses_project(&self) -> ProjectUse { ProjectUse::Ignores }
    }
}

impl<Tree: TreeRead, V: ParsedVisitServicePort<PooledFillWalk>> WalkServicePort
    for WalkUseCaseImpl<(&PooledFillWalk, &mut Tree, &mut EmptyScratchReader, &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (_, tree, _, visit) = &mut self.0;
        let end =
            Offset::from(u32::try_from(<&[u8]>::from(request.source).len()).unwrap_or(u32::MAX));
        tree.enter_node(
            KindBits::from(KIND_ROOT),
            FieldCode::NO_FIELD,
            Offset::from(0_u32),
        );
        for (start, stop) in [(0_u32, 4_u32), (5_u32, 9_u32), (10_u32, 14_u32)] {
            tree.token(
                KindBits::from(KIND_FUNC),
                FieldCode::NO_FIELD,
                Offset::from(start),
                Offset::from(stop),
            );
        }
        tree.leave_node(end);
        let finished = tree.finished().as_ref();
        let extra_partials = match request.path.as_ref() {
            "partial_once.lang" => Some(0_usize),
            "partial_many.lang" => Some(EXTRA_PARTIALS),
            _ => None,
        };
        let mut state = PooledFillState {
            tree: finished,
            file: request.file,
            extra_partials,
        };
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// Declared key columns in the fixture language.
pub(crate) fn link_keys() -> [Column; 2] {
    [
        Column::TokenLink(TokenLinkColumn::Source),
        Column::TokenLink(TokenLinkColumn::Target),
    ]
}

/// Check repeated partial reports without counting the first stored report.
fn repeat_partials(rows: &mut impl Rows<FunctionRow>, file: FileId, extra: usize) {
    let before = crate::blocks();
    let retained = crate::live_bytes();
    for step in 0..extra {
        if step % 2_usize == 0_usize {
            rows.partial(ReportText::from("repeated partial"), Missing::Any);
        } else {
            rows.partial_at(file, ReportText::from("repeated partial_at"), Missing::Any);
        }
    }
    assert_eq!(crate::live_bytes(), retained);
    assert_eq!(
        crate::blocks() - before,
        0_u64,
        "repeated partial calls must allocate zero heap blocks"
    );
}
