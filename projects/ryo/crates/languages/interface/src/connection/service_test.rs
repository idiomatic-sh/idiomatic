//! Unit tests for `ConnectionService`, `FactSource`, `fixed`, `syntax_error_rows`,
//! `filled`, `filled_keyed`, `render`, and `named`.

#[cfg(test)]
#[path = "../../tests/support/tables/fake.rs"]
pub(crate) mod test_tables;

use super::{
    concepts::vocabulary::types::WalkVocabulary,
    constants::UNRENDERED_LANGUAGE_REASON,
    errors::WalkError,
    interface::{Connection as _, Fillers, NoSyntaxRenderer, SyntaxRenderer},
    service::ConnectionService,
    types::{
        Coverage, FactAnswer, FileColumn, FileCompleteness, FileRelation, FileRows, Fill,
        FillCompleteness, FillExtent, NamedRequest, RenderSupport,
    },
};
use crate::author::{
    concepts::diagnostics::types::SyntaxCompleteness,
    types::{ByteSlice, Bytes, FixedNames, FixedWord, ToolMessage},
};
use crate::{Dictionaries as _, DictionaryFactory};
use crate::{FactSource as _, FileSources as _, WalkFiles};
use crate::{FileTreeFactory, FileTrees as _};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName, point_literal};
use ryo_operators::{
    ColumnSet, Demand, RenderContext, RenderOutcome, RenderReason, RenderRequest, TextCarriage,
};
use ryo_relations::{
    AbsenceCause, Catalog as _, CatalogService, Cells as _, CellsService, Column, FileId, Missing,
    Relation, RelationsItem as _, ReportText, Rows, Symbol,
    syntax_error::SyntaxErrorRow,
    token_link::{TokenLink, TokenLinkColumn, TokenLinkRow},
};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, Lookup as _, TextBytes, TextId};
use ryo_table::{
    ByteSpan, CellKind, CellWord, ColumnNumber, ColumnRead as _, Count, NameText, Offset, Position,
    RowNumber, Shape, ShapeColumn, StoredRead as _, TableColumns as _, Tables as _,
};
use ryo_tree::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, KindBits, TreeImpact, TreeWrite as _,
    tree_write,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

macro_rules! compact_methods {
    ($(fn $name:ident($($params:tt)*) $(-> $ret:ty)? { $($body:tt)* })*) => {
        $(fn $name($($params)*) $(-> $ret)? { $($body)* })*
    };
}

macro_rules! static_items {
    ($($item:item)*) => { $($item)* };
}

fn catalog_shape(relation: Relation) -> Shape {
    let cols: Vec<ShapeColumn> = CatalogService
        .columns(relation)
        .iter()
        .map(|&column| ShapeColumn {
            name: <&str>::from(CatalogService.column_name(column))
                .to_owned()
                .into(),
            kind: CatalogService.kind(column),
        })
        .collect();
    Shape::from(cols)
}

#[derive(Clone, Default)]
struct FillProbe {
    takes: Arc<AtomicUsize>,
    columns: Arc<AtomicUsize>,
}
impl FillProbe {
    compact_methods! {
        fn counts(&self) -> (usize, usize) { (self.takes.load(Ordering::SeqCst), self.columns.load(Ordering::SeqCst)) }
        fn reset(&self) { self.takes.store(0_usize, Ordering::SeqCst); self.columns.store(0_usize, Ordering::SeqCst); }
    }
}
impl Instruments for FillProbe {
    type Start = ();
    compact_methods! {
        fn enter(&self, point: PointName) -> Self::Start {
            if point == point_literal(b"store.fill.take") { let _prev = self.takes.fetch_add(1_usize, Ordering::SeqCst); }
            if point == point_literal(b"store.fill.column") { let _prev = self.columns.fetch_add(1_usize, Ordering::SeqCst); }
        }
        fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}
        fn outcome(&self, _: PointName, _: OutcomeName) {}
    }
}

#[derive(Default)]
struct KeptDiagnostics(Vec<SyntaxErrorRow>);
impl Rows<SyntaxErrorRow> for KeptDiagnostics {
    compact_methods! {
        fn write(&mut self, row: SyntaxErrorRow) { self.0.push(row); }
        fn partial(&mut self, _: ReportText<'_>, _: Missing) {}
        fn partial_at(&mut self, _: FileId, _: ReportText<'_>, _: Missing) {}
    }
}

compact_methods! {
    fn shape_for(columns: &[(&str, CellKind)]) -> Shape {
        Shape::from(columns.iter().map(|&(name, kind)| ShapeColumn { name: name.to_owned().into(), kind }).collect::<Vec<_>>())
    }
    fn token_link_shape() -> Shape {
        catalog_shape(Relation::TokenLink)
    }
    fn link_row(file: FileId, pos: u32) -> TokenLinkRow {
        let span = ByteSpan { start: Offset::from(pos), end: Offset::from(pos + 1_u32) };
        TokenLinkRow { source: CellsService.node_id(file, Position::from(pos)), target: CellsService.node_id(file, Position::from(pos + 1_u32)), link_kind: Symbol::from(1_u32), file, span }
    }
    fn key_of(col: u32, raw: u64) -> Demand {
        Demand::Key { column: ColumnNumber::from(col), key: CellWord::from(raw) }
    }
    fn fixed_setup(items: &[&'static str]) -> (FixedNames, FrozenDictionary) {
        let names = FixedNames(items.iter().map(|&text| NameText::from(text)).collect());
        let mut base = DictionaryFactory::new(Off).layer(&FrozenDictionary::default());
        let _empty = base.intern(TextBytes::from(&b""[..]));
        for &entry in &names.0 { let _id = base.intern(TextBytes::from(<&str>::from(entry).as_bytes())); }
        (names, ryo_symbols::intern::service::freeze(base))
    }
    fn verify_fixed_in_own_words() {
        let (names, frozen) = fixed_setup(&["next-token", "other"]);
        let mut words = DictionaryFactory::new(Off).layer(&frozen);
        let first = ConnectionService.fixed(&names, FixedWord::from(0_u32));
        assert_eq!(first, TextId::from(1_u32), "first fixed word is place 1");
        assert_eq!(words.intern(TextBytes::from(&b"next-token"[..])), first, "interning matches fixed id");
        ryo_symbols::intern::service::clear(&mut words);
        assert_eq!(ConnectionService.fixed(&names, FixedWord::from(0_u32)), first, "fixed word survives clear");
    }
    fn verify_fixed_after_empty() {
        let (names, frozen) = fixed_setup(&["alpha", "beta", "gamma"]);
        let mut words = DictionaryFactory::new(Off).layer(&frozen);
        assert_eq!(words.intern(TextBytes::from(&b""[..])), TextId::from(0_u32), "empty at 0");
        for place in 0_u32..3_u32 { assert_eq!(ConnectionService.fixed(&names, FixedWord::from(place)), TextId::from(place + 1_u32), "place + 1"); }
    }
    fn verify_fixed_same_cell_every_file() {
        let (names, frozen) = fixed_setup(&["next-token", "tail"]);
        let (mut file_a, mut file_b) = (DictionaryFactory::new(Off).layer(&frozen), DictionaryFactory::new(Off).layer(&frozen));
        let (_a, _b) = (file_a.intern(TextBytes::from(&b"only-in-a"[..])), file_b.intern(TextBytes::from(&b"only-in-b"[..])));
        let (expected, tail) = (ConnectionService.fixed(&names, FixedWord::from(1_u32)), TextBytes::from(&b"tail"[..]));
        assert_eq!((file_a.intern(tail), file_b.intern(tail)), (expected, expected), "same fixed cell in every file");
        ryo_symbols::intern::service::clear(&mut file_a);
        let _after = file_a.intern(TextBytes::from(&b"file-c-word"[..]));
        assert_eq!(file_a.intern(tail), expected, "cleared layer keeps fixed cell");
    }
    fn verify_fixed_interns_to_text() {
        let (names, frozen) = fixed_setup(&["first", "second"]);
        let mut words = DictionaryFactory::new(Off).layer(&frozen);
        for (idx, &entry) in names.0.iter().enumerate() {
            let fixed_id = ConnectionService.fixed(&names, FixedWord::from(u32::try_from(idx).unwrap_or(0_u32)));
            let bytes = TextBytes::from(<&str>::from(entry).as_bytes());
            assert_eq!((words.intern(bytes), words.text(fixed_id)), (fixed_id, bytes), "fixed matches intern and spelling");
        }
    }
    fn verify_syntax_error_rows() {
        let mut tree = FileTreeFactory::new(Off).empty();
        let mut writer = tree_write::service::writer(&mut tree, Count::from(2_usize));
        writer.enter_node(KindBits::from(1_u16), ryo_tree::NO_FIELD, Offset::from(0_u32));
        let meta = DiagnosticMetadata { phase: DiagnosticPhase::Validation, impact: TreeImpact::Preserved, code: DiagnosticCode::from("E001") };
        let (start, end) = (Offset::from(2_u32), Offset::from(5_u32));
        writer.diagnose_with_metadata(start, end, NameText::from("bad token"), meta);
        writer.leave_node(end);
        let finished = tree_write::service::finished(&mut writer);
        let (mut words, mut kept) = (DictionaryFactory::new(Off).layer(&FrozenDictionary::default()), KeptDiagnostics::default());
        use crate::DiagnosticRows as _;
        crate::DiagnosticRowsService::new(CellsService, Off).write_diagnostics(finished, FileId::from(3_u32), &mut words, &mut kept);
        assert_eq!(kept.0.len(), 1_usize, "emits one row per tree diagnostic");
        if let Some(row) = kept.0.first() {
            assert_eq!(row.file, FileId::from(3_u32), "preserves file id");
            for (sym, text) in [(row.message, &b"bad token"[..]), (row.phase, &b"validation"[..]), (row.impact, &b"preserved"[..]), (row.code, &b"E001"[..])] {
                assert_eq!(words.text(TextId::from(u32::from(sym))), TextBytes::from(text), "diag text");
            }
        }
    }
    fn verify_render_outcomes() {
        let (mut state, mut words, context) = (MockState::new(0_u32), DictionaryFactory::new(Off).layer(&FrozenDictionary::default()), RenderContext::from("expr".to_owned()));
        let walk = MockWalk::new(Off, 3); let sources = WalkFiles::new(&walk, &Off);
        let mut source = sources.file_source(&mut state);
        let mut render = |node: u32| source.render(RenderRequest { node: Position::from(node), context: &context }, &mut words);
        assert!(matches!(render(0_u32), Ok(RenderOutcome::Rendered(_))), "rendered");
        assert!(matches!(render(1_u32), Ok(RenderOutcome::NotApplicable)), "na");
        assert!(matches!(render(2_u32), Ok(RenderOutcome::Unsupported(_))), "unsup");
        assert_eq!(render(3_u32).err(), Some(WalkError::Library), "library error");
        drop(source);
        assert_eq!(state.seen_renders.len(), 4_usize, "observed four");
    }
    fn verify_every_cell_for_demands(demands: &[Demand]) {
        let probe = FillProbe::default();
        let mut store = test_tables::open_worker(probe.clone());
        let prepared = store.prepare(&token_link_shape());
        let (mut state, mut words) = (MockState::new(7_u32), DictionaryFactory::new(Off).layer(&FrozenDictionary::default()));
        let walk = MockWalk::new(Off, 3); let sources = WalkFiles::new(&walk, &Off);
        let mut source = sources.file_source(&mut state);
        for demand in demands {
            probe.reset();
            let mut sink = store.write_filled(&prepared);
            let answer = source.fill(Relation::TokenLink, demand, &mut words, &mut sink);
            assert_eq!((answer, probe.counts()), (FactAnswer::Answered(FillExtent::Asked), (5_usize, 5_usize)), "asked + 5 cols");
            let Ok(slot) = store.filled(sink) else { panic!("filled failed"); };
            let reader = store.raw(&slot);
            assert_eq!(usize::from(reader.rows()), 3_usize, "writes every row");
            for row_idx in 0_u32..3_u32 {
                for (col_idx, &want) in TokenLink::words(link_row(FileId::from(7_u32), row_idx)).iter().enumerate() {
                    let col = ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
                    assert_eq!(reader.column(col).at(RowNumber::from(row_idx)), want, "col {col_idx} row {row_idx}");
                }
            }
        }
    }
    fn verify_crossing_and_keyed_fills() {
        let probe = FillProbe::default();
        let mut store = test_tables::open_worker(probe.clone());
        let prepared = store.prepare(&token_link_shape());
        let kit = instrumentation::recording::Recorder::default();
        let (mut state, mut words) = (MockState::new(4_u32), DictionaryFactory::new(kit.clone()).layer(&FrozenDictionary::default()));
        let walk = MockWalk::new(kit.clone(), 3); let sources = WalkFiles::new(&walk, &kit);
        let mut source = sources.file_source(&mut state);
        let mut expect = |rel: Relation, demand: &Demand, want: (FactAnswer, usize)| {
            let mut sink = store.write_filled(&prepared);
            let answer = source.fill(rel, demand, &mut words, &mut sink);
            let rows = if matches!(answer, FactAnswer::Answered(_) | FactAnswer::Partial(_)) {
                let Ok(slot) = store.filled(sink) else { panic!("filled failed"); };
                usize::from(store.raw(&slot).rows())
            } else { 0_usize };
            assert_eq!((answer, rows), want, "fill result for {rel:?}");
        };
        let subset = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
        let asked = FactAnswer::Answered(FillExtent::Asked);
        expect(Relation::TokenLink, &subset, (asked.clone(), 3_usize));
        assert_eq!(probe.counts(), (5_usize, 5_usize), "5 takes and 5 cols");
        probe.reset();
        let node = u64::from(CellsService.node_id(FileId::from(4_u32), Position::from(1_u32)));
        expect(Relation::TokenLink, &key_of(0_u32, node), (asked, 1_usize));
        expect(Relation::TokenLink, &key_of(2_u32, 1_u64), (FactAnswer::Answered(FillExtent::Whole), 3_usize));
        probe.reset();
        expect(Relation::SyntaxTree, &Demand::Exists, (FactAnswer::Refused(AbsenceCause::NoSuchConstruct), 0_usize));
        assert_eq!(probe.counts().0, 0_usize, "refused touches no sink");
        let snapshot = kit.snapshot().expect("all dispatches completed");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        let fill = &points["language.fill.token_link"];
        assert_eq!(fill.calls, 3);
        assert_eq!(fill.counts["rows"], 7);
        assert_eq!(fill.outcomes["written"], 3);
        let refused = &points["language.fill.syntax_tree"];
        assert_eq!(refused.counts["rows"], 0);
        assert_eq!(refused.outcomes["absent"], 1);
    }
    fn verify_named_relations() {
        static_items! {
            use ryo_relations::catalog::service::name_ref_literal as lit;
            static COLS: &[FileColumn] = &[FileColumn { name: lit(b"label"), kind: CellKind::Symbol }, FileColumn { name: lit(b"file"), kind: CellKind::File }, FileColumn { name: lit(b"rank"), kind: CellKind::Number }];
            static SCHEMA_A: FileRelation = FileRelation { name: lit(b"alpha"), columns: COLS };
            static SCHEMA_B: FileRelation = FileRelation { name: lit(b"beta"), columns: COLS };
        }
        let probe = FillProbe::default();
        let mut store = test_tables::open_worker(probe.clone());
        let prepared = store.prepare(&shape_for(&[("label", CellKind::Symbol), ("file", CellKind::File), ("rank", CellKind::Number)]));
        let mut state = MockState::new(2_u32);
        let mut named_words = DictionaryFactory::new(Off).layer(&FrozenDictionary::default());
        let mut run_named = |mock: &mut MockState| {
            let walk = MockWalk::new(Off, 3); let sources = WalkFiles::new(&walk, &Off);
            let mut source = sources.file_source(mock);
            let (mut sink_a, mut sink_b) = (store.write_filled(&prepared), store.write_filled(&prepared));
            let req = NamedRequest { relations: &[&SCHEMA_A, &SCHEMA_B], words: &mut named_words };
            source.named(req, &mut [&mut sink_a, &mut sink_b])
        };
        let replies = run_named(&mut state);
        assert_eq!(replies, vec![Ok(FileRows::Complete), Ok(FileRows::Partial(ToolMessage::from("incomplete named".to_owned())))], "named replies");
        assert_eq!(probe.counts(), (6_usize, 6_usize), "3 takes and 3 cols");
        state.short_named = true;
        assert_eq!(run_named(&mut state), vec![Err(WalkError::Library), Err(WalkError::Library)], "short reply refuses every schema");
        probe.reset();
        let kit = instrumentation::recording::Recorder::default();
        let mut file = ();
        let mut unsupported_words=DictionaryFactory::new(kit.clone()).layer(&FrozenDictionary::default());
        let sources = WalkFiles::new(&UnrenderedWalk(std::marker::PhantomData), &kit);
        let mut unsupported = sources.file_source(&mut file);
        let mut sink = store.write_filled(&prepared);
        let request = NamedRequest { relations: &[&SCHEMA_A, &SCHEMA_B], words: &mut unsupported_words };
        assert_eq!(unsupported.named(request, &mut [&mut sink]), vec![Err(WalkError::Unsupported), Err(WalkError::Unsupported)]);
        assert_eq!(probe.counts(), (0, 0), "unsupported requests leave sinks untouched");
        let snapshot = kit.snapshot().expect("named dispatch completed");
        let point = &snapshot.threads[&std::thread::current().id()].points["language.named"];
        assert_eq!(point.calls, 1);
        assert_eq!(point.counts["relations"], 2);
        let empty = NamedRequest { relations: &[], words: &mut unsupported_words };
        assert_eq!(unsupported.named(empty, &mut []), Vec::new());
    }
}

struct MockWalk<I> {
    fills: crate::FillService<I, CatalogService>,
    link_count: u32,
}

impl<I: Instruments> MockWalk<I> {
    fn new(kit: I, link_count: u32) -> Self {
        Self {
            fills: crate::FillService::new(CatalogService, kit),
            link_count,
        }
    }
}
struct MockState {
    link_count: u32,
    file: FileId,
    short_named: bool,
    seen_renders: Vec<Position>,
}
impl MockState {
    compact_methods! {
        fn new(file: u32) -> Self { Self { link_count: 0, file: FileId::from(file), short_named: false, seen_renders: Vec::new() } }
    }
}

struct TokenLinkFill<I>(std::marker::PhantomData<I>);
crate::fills! {
    TokenLinkFill<I> => TokenLink, walk(MockWalk<I>) |file, _words, rows| {
        for index in 0_u32..file.link_count { rows.write(link_row(file.file, index)); }
    }
    key(Column::TokenLink(TokenLinkColumn::Source)) |file, _words, key, rows| {
        let pos = u32::from(CellsService.node_position(ryo_relations::NodeId::from(u64::from(key))));
        if pos < file.link_count { rows.write(link_row(file.file, pos)); }
    }
}

macro_rules! no_filler_unless_token_link {
    (token_link $($rest:tt)*) => {};
    ($module:ident $($rest:tt)*) => { $crate::no_filler!($module $($rest)*); };
}
macro_rules! no_fillers_except_token_link_group {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(no_filler_unless_token_link, $module); )* )*
    };
}

impl<I: Instruments> SyntaxRenderer<MockWalk<I>> for MockWalk<I> {
    const SUPPORT: RenderSupport = RenderSupport::Supported;

    fn render(
        &self,
        file: &mut MockState,
        request: RenderRequest<'_>,
        words: &mut Dictionary<I>,
    ) -> Result<RenderOutcome, WalkError> {
        file.seen_renders.push(request.node);
        match u32::from(request.node) {
            0_u32 => Ok(RenderOutcome::Rendered(
                words.intern(TextBytes::from(&b"rendered"[..])),
            )),
            1_u32 => Ok(RenderOutcome::NotApplicable),
            2_u32 => Ok(RenderOutcome::Unsupported(RenderReason::from(7_u8))),
            _ => Err(WalkError::Library),
        }
    }
}

impl<I: Instruments> Fillers for MockWalk<I> {
    type Instruments = I;
    type File<'f> = MockState;
    type Renderer = Self;
    fn renderer(&self) -> &Self::Renderer {
        self
    }
    ryo_relations::each_relation!(no_fillers_except_token_link_group);

    fn named<Sink>(&self) -> crate::NamedFills<Self, Sink>
    where
        Sink: crate::TableFill + ?Sized,
    {
        crate::NamedFills::Provider(|file, request, out| {
            if file.short_named {
                return vec![Ok(FileRows::Complete)];
            }
            let mut results = Vec::with_capacity(request.relations.len());
            for (idx, (schema, sink)) in request.relations.iter().zip(out.iter_mut()).enumerate() {
                let word = request
                    .words
                    .intern(TextBytes::from(<&str>::from(schema.name).as_bytes()));
                for column in schema.columns {
                    let mut cells = sink.take();
                    cells.clear();
                    cells.push(match column.kind {
                        CellKind::Symbol => CellWord::from(u64::from(u32::from(word))),
                        CellKind::File => CellWord::from(u64::from(u32::from(file.file))),
                        CellKind::Number | CellKind::Node | CellKind::Span | CellKind::Flag => {
                            CellWord::from(u64::try_from(idx).unwrap_or(0_u64))
                        }
                    });
                    sink.column(cells);
                }
                results.push(if idx == 1_usize {
                    Ok(FileRows::Partial(ToolMessage::from(
                        "incomplete named".to_owned(),
                    )))
                } else {
                    Ok(FileRows::Complete)
                });
            }
            results
        })
    }

    compact_methods! {
        fn token_link(&self, file: &mut Self::File<'_>, words: &mut Dictionary<I>, demand: &Demand, rows: &mut impl Rows<TokenLinkRow>) -> Fill {
            use crate::FillDispatch as _;
            file.link_count = self.link_count;
            self.fills.filled_keyed::<TokenLinkFill<I>>(file, words, demand, rows)
        }
        fn completeness(&self, _: &Self::File<'_>) -> FileCompleteness {
            FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
        }
        fn coverage(&self, relation: Relation) -> Coverage {
            if relation == Relation::TokenLink { Coverage::Answers } else { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        }
        fn fills_are_complete(&self, _: &Self::File<'_>) -> FillCompleteness { FillCompleteness::Complete }
        fn notes(&self) -> crate::FileNotes<Self> {
            crate::FileNotes::FromSource(|file, tree, bytes, out| {
                use ryo_tree::TreeRead as _;
                assert_eq!(file.file, FileId::from(7_u32));
                assert_eq!(tree.element_count(), Count::from(1_usize));
                let mut buffer = Vec::from(core::mem::take(out));
                buffer.extend_from_slice(<&[u8]>::from(bytes));
                *out = Bytes::from(buffer);
            })
        }
        fn spells(&self, _: KindBits) -> TextCarriage { TextCarriage::Omitted }
        fn vocabulary(&self) -> WalkVocabulary { WalkVocabulary::default() }
    }
}

#[test]
fn a_fixed_word_is_its_place_in_each_languages_own_words() {
    verify_fixed_in_own_words();
}

#[test]
fn a_fixed_word_is_its_place_after_the_empty_text() {
    verify_fixed_after_empty();
}

#[test]
fn a_fixed_word_is_the_same_cell_in_every_file_of_the_run() {
    verify_fixed_same_cell_every_file();
}

#[test]
fn a_fixed_word_is_the_word_its_text_interns_to() {
    verify_fixed_interns_to_text();
}

#[test]
#[should_panic(expected = "is past the 1 fixed names")]
fn a_handle_past_the_fixed_names_panics_the_assertion_of_a_test_build() {
    let names = FixedNames(vec![NameText::from("only-one")]);
    let _id = ConnectionService.fixed(&names, FixedWord::from(1_u32));
}

#[test]
fn syntax_error_rows_writes_tree_diagnostics() {
    verify_syntax_error_rows();
}

#[test]
fn a_fill_writes_every_column_of_every_row() {
    let subset = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
    let all_cols = [0_u32, 1_u32, 2_u32, 3_u32, 4_u32].map(ColumnNumber::from);
    let all = Demand::Columns(ColumnSet(Box::new(all_cols)));
    verify_every_cell_for_demands(&[subset, Demand::Exists, all]);
}

#[test]
fn a_fill_crosses_once_per_column_and_writes_every_column() {
    verify_crossing_and_keyed_fills();
}

#[test]
fn file_source_forwards_render_outcomes() {
    verify_render_outcomes();
}

struct UnrenderedWalk<I>(std::marker::PhantomData<I>);

impl<I: Instruments> Fillers for UnrenderedWalk<I> {
    type Instruments = I;
    type File<'f> = ();
    type Renderer = NoSyntaxRenderer;
    fn renderer(&self) -> &Self::Renderer {
        &NoSyntaxRenderer
    }
    ryo_relations::each_relation!(crate::no_fillers);
    fn named<Sink>(&self) -> crate::NamedFills<Self, Sink>
    where
        Sink: crate::TableFill + ?Sized,
    {
        crate::NamedFills::Unsupported
    }

    compact_methods! {
        fn completeness(&self, (): &()) -> FileCompleteness {
            FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
        }
        fn coverage(&self, _: Relation) -> Coverage { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        fn fills_are_complete(&self, (): &()) -> FillCompleteness { FillCompleteness::Complete }
        fn notes(&self) -> crate::FileNotes<Self> {
            crate::FileNotes::Absent
        }
        fn spells(&self, _: KindBits) -> TextCarriage { TextCarriage::Omitted }
        fn vocabulary(&self) -> WalkVocabulary { WalkVocabulary::default() }
    }
}

#[test]
fn unsupported_renderer_returns_canonical_unrendered_outcome() {
    let mut state = ();
    let mut words = DictionaryFactory::new(Off).layer(&FrozenDictionary::default());
    let sources = WalkFiles::new(&UnrenderedWalk(std::marker::PhantomData), &Off);
    let mut source = sources.file_source(&mut state);
    let context = RenderContext::from("expr".to_owned());
    let outcome = source
        .render(
            RenderRequest {
                node: Position::from(0_u32),
                context: &context,
            },
            &mut words,
        )
        .expect("wrapper answers unsupported without WalkError");
    assert!(
        matches!(outcome, RenderOutcome::Unsupported(reason) if u8::from(reason) == UNRENDERED_LANGUAGE_REASON),
        "non-rendering language must return canonical UNRENDERED_LANGUAGE_REASON"
    );
}

#[test]
fn a_named_relation_writes_its_declared_columns_in_order() {
    verify_named_relations();
}

#[test]
fn note_dispatch_preserves_an_existing_prefix_and_forwards_the_source_once() {
    let mut tree = FileTreeFactory::new(Off).empty();
    let mut writer = tree_write::service::writer(&mut tree, Count::from(1_usize));
    writer.enter_node(
        KindBits::from(1_u16),
        ryo_tree::NO_FIELD,
        Offset::from(0_u32),
    );
    writer.leave_node(Offset::from(5_u32));
    let finished = tree_write::service::finished(&mut writer);
    let bytes = ByteSlice::from(&b"hello"[..]);
    let mut output = Bytes::from(b"kept:".to_vec());
    let mut empty = ();
    let empty_sources = WalkFiles::new(&UnrenderedWalk(std::marker::PhantomData), &Off);
    let mut absent = empty_sources.file_source(&mut empty);
    absent.notes(finished, bytes, &mut output);
    assert_eq!(output, Bytes::from(b"kept:".to_vec()));
    let mut state = MockState::new(7);
    let walk = MockWalk::new(Off, 3);
    let sources = WalkFiles::new(&walk, &Off);
    let mut source = sources.file_source(&mut state);
    source.notes(finished, bytes, &mut output);
    assert_eq!(output, Bytes::from(b"kept:hello".to_vec()));
}

#[test]
fn changing_the_walk_changes_rows_and_only_the_bound_worker_measures_the_item() {
    let mut store = test_tables::open_worker(FillProbe::default());
    let prepared = store.prepare(&token_link_shape());
    let mut state = MockState::new(4);
    for count in [1_u32, 3] {
        let worker = instrumentation::recording::Recorder::default();
        let outer = instrumentation::recording::Recorder::default();
        let mut words = DictionaryFactory::new(worker.clone()).layer(&FrozenDictionary::default());
        let walk = MockWalk::new(worker.clone(), count);
        let binding = WalkFiles::new(&walk, &outer);
        let mut source = binding.file_source(&mut state);
        let node = u64::from(CellsService.node_id(FileId::from(4), Position::from(1)));
        for (demand, extent, expected) in [
            (Demand::Exists, FillExtent::Asked, count),
            (key_of(0, node), FillExtent::Asked, u32::from(count > 1)),
            (key_of(2, 1), FillExtent::Whole, count),
        ] {
            let mut sink = store.write_filled(&prepared);
            assert_eq!(
                source.fill(Relation::TokenLink, &demand, &mut words, &mut sink),
                FactAnswer::Answered(extent)
            );
            let slot = store.filled(sink).expect("typed link table");
            assert_eq!(
                usize::from(store.raw(&slot).rows()),
                usize::try_from(expected).expect("test row count")
            );
        }
        let mut sink = store.write_filled(&prepared);
        assert_eq!(
            source.fill(Relation::Function, &Demand::Exists, &mut words, &mut sink),
            FactAnswer::Refused(AbsenceCause::NoSuchConstruct)
        );
        let inner = worker.snapshot().expect("provider spans closed");
        let caller = outer.snapshot().expect("connection spans closed");
        let id = std::thread::current().id();
        for (point, calls) in [
            (concat!(module_path!(), "::TokenLinkFill.fill"), 2),
            (concat!(module_path!(), "::TokenLinkFill.fill_key"), 1),
        ] {
            assert_eq!(inner.threads[&id].points[point].calls, calls);
            assert!(!caller.threads[&id].points.contains_key(point));
        }
        assert_eq!(
            caller.threads[&id].points["language.fill.token_link"].calls,
            3
        );
    }
}
