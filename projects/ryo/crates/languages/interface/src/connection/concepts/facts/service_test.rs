//! Unit tests for `ConnectionService`, `FactSource`, `fixed`, `syntax_error_rows`,
//! `filled`, `filled_keyed`, `render`, and `named`.
use super::interface::{
    CatalogFillServicePort as _, FileFactsServicePort, NamedFillServicePort as _,
    WorkerFactsServicePort,
};
use crate::author::concepts::diagnostics;
use crate::author::concepts::diagnostics::interface::DiagnosticsServicePort as _;
use crate::author::types::SyntaxCompleteness;
use crate::author::types::{ByteSlice, Bytes, FixedNames, FixedWord, ToolMessage};
use crate::author::types_test::fixture_terms as terms;
use crate::connection::concepts::facts;
use crate::connection::concepts::facts::interface::FactsServicePort;
use crate::connection::concepts::filler_writer::interface::{
    BatchServicePort, FillerWriterServicePort, ProducerServicePort,
};
use crate::connection::concepts::filler_writer::types::FillResult;
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::fillers::interface::SyntaxRenderer;
use crate::connection::concepts::fillers::interface::{NamedFills, SyntaxWriter};
use crate::connection::concepts::fillers::types::NoSyntaxRenderer;
use crate::connection::concepts::fillers::types::SyntaxRendering;
use crate::connection::concepts::fixed;
use crate::connection::concepts::fixed::interface::FixedServicePort as _;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::connection::constants::UNRENDERED_LANGUAGE_REASON;
use crate::connection::errors::WalkError;
use crate::connection::types::{
    Coverage, FactAnswer, FileColumn, FileCompleteness, FileRelation, FileRows, Fill,
    FillCompleteness, FillExtent, NamedRequest,
};
use crate::connection::types_test::test_tables;
use core::marker::PhantomData;
use instrumentation::CountAmount;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName, point_literal};
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::schema::{SyntaxErrorRow, TokenLink, TokenLinkColumn, TokenLinkRow};
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::catalog::types::{Column, Relation};
use ryo_relations::cells;
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::cells::types::FileId;
use ryo_relations::cells::types::NodeId;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::rows::types::{
    ColumnSet, Demand, RenderContext, RenderOutcome, RenderReason, RenderRequest, TextCarriage,
};
use ryo_relations::terms::types::{AbsenceCause, Symbol};
use ryo_relations::{description, form, row_writer};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    ByteSpan, CellKind, CellWord, Count, NameText, Offset, Position, RowNumber, ShapeColumn,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::FieldCode;
use ryo_tree::tree_read::types::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, KindBits, TreeImpact,
};
use ryo_tree::trees::interface::TreesServicePort as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

macro_rules! compact_methods {
    ($(fn $name:ident($($params:tt)*) $(-> $ret:ty)? { $($body:tt)* })*) => {
        $(fn $name($($params)*) $(-> $ret)? { $($body)* })*
    };
}

macro_rules! static_items {
    ($($item:item)*) => { $($item)* };
}

fn catalog_shape(relation: Relation) -> Shape {
    let encoder = cells::factory::new(Off);
    let reports = row_writer::factory::new(Off);
    let catalog = ryo_relations::factory::new(
        description::factory::new(Off),
        terms::new(Off),
        encoder.clone(),
        reports.clone(),
        form::factory::new(encoder, reports, Off),
        Off,
    );
    let cols: Vec<ShapeColumn> = catalog
        .columns(relation)
        .iter()
        .map(|&column| ShapeColumn {
            name: <&str>::from(catalog.column_name(column)).to_owned().into(),
            kind: catalog.kind(column),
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
        TokenLinkRow { source: cells::factory::new(Off).node_id(file, Position::from(pos)), target: cells::factory::new(Off).node_id(file, Position::from(pos + 1_u32)), link_kind: Symbol::from(1_u32), file, span }
    }
    fn key_of(col: u32, raw: u64) -> Demand {
        Demand::Key { column: ColumnNumber::from(col), key: CellWord::from(raw) }
    }
    fn fixed_setup(items: &[&'static str]) -> (FixedNames, FrozenDictionary) {
        let dictionaries=crate::author::types_test::fixture_symbols::new(Off);
        let names = FixedNames(items.iter().map(|&text| NameText::from(text)).collect());
        let mut base = dictionaries.layer(&FrozenDictionary::empty());
        let _empty = dictionaries.intern(&mut base,TextBytes::from(&b""[..]));
        for &entry in &names.0 { let _id = dictionaries.intern(&mut base,TextBytes::from(<&str>::from(entry).as_bytes())); }
        (names, dictionaries.freeze(base))
    }
    fn verify_fixed_in_own_words() {
        let dictionaries=crate::author::types_test::fixture_symbols::new(Off);
        let (names, frozen) = fixed_setup(&["next-token", "other"]);
        let mut words = dictionaries.layer(&frozen);
        let first = fixed::factory::new(Off).fixed(&names, FixedWord::from(0_u32));
        assert_eq!(first, TextId::from(1_u32), "first fixed word is place 1");
        assert_eq!(dictionaries.intern(&mut words,TextBytes::from(&b"next-token"[..])), first, "interning matches fixed id");
        dictionaries.clear(&mut words);
        assert_eq!(fixed::factory::new(Off).fixed(&names, FixedWord::from(0_u32)), first, "fixed word survives clear");
    }
    fn verify_fixed_after_empty() {
        let dictionaries=crate::author::types_test::fixture_symbols::new(Off);
        let (names, frozen) = fixed_setup(&["alpha", "beta", "gamma"]);
        let mut words = dictionaries.layer(&frozen);
        assert_eq!(dictionaries.intern(&mut words,TextBytes::from(&b""[..])), TextId::from(0_u32), "empty at 0");
        for place in 0_u32..3_u32 { assert_eq!(fixed::factory::new(Off).fixed(&names, FixedWord::from(place)), TextId::from(place + 1_u32), "place + 1"); }
    }
    fn verify_fixed_same_cell_every_file() {
        let dictionaries=crate::author::types_test::fixture_symbols::new(Off);
        let (names, frozen) = fixed_setup(&["next-token", "tail"]);
        let (mut file_a, mut file_b) = (dictionaries.layer(&frozen), dictionaries.layer(&frozen));
        let (_a, _b) = (dictionaries.intern(&mut file_a,TextBytes::from(&b"only-in-a"[..])), dictionaries.intern(&mut file_b,TextBytes::from(&b"only-in-b"[..])));
        let (expected, tail) = (fixed::factory::new(Off).fixed(&names, FixedWord::from(1_u32)), TextBytes::from(&b"tail"[..]));
        assert_eq!((dictionaries.intern(&mut file_a,tail), dictionaries.intern(&mut file_b,tail)), (expected, expected), "same fixed cell in every file");
        dictionaries.clear(&mut file_a);
        let _after = dictionaries.intern(&mut file_a,TextBytes::from(&b"file-c-word"[..]));
        assert_eq!(dictionaries.intern(&mut file_a,tail), expected, "cleared layer keeps fixed cell");
    }
    fn verify_fixed_interns_to_text() {
        let dictionaries=crate::author::types_test::fixture_symbols::new(Off);
        let (names, frozen) = fixed_setup(&["first", "second"]);
        let mut words = dictionaries.layer(&frozen);
        for (idx, &entry) in names.0.iter().enumerate() {
            let fixed_id = fixed::factory::new(Off).fixed(&names, FixedWord::from(u32::try_from(idx).unwrap_or(0_u32)));
            let bytes = TextBytes::from(<&str>::from(entry).as_bytes());
            assert_eq!((dictionaries.intern(&mut words,bytes), dictionaries.text(&words,fixed_id)), (fixed_id, bytes), "fixed matches intern and spelling");
        }
    }
    fn verify_syntax_error_rows() {
        let dictionaries=crate::author::types_test::fixture_symbols::new(Off);
        let mut tree = crate::author::types_test::fixture_trees::new(Off).empty();
        let writer = tree.writer(Count::from(2_usize));
        writer.enter_node(KindBits::from(1_u16), FieldCode::NO_FIELD, Offset::from(0_u32));
        let meta = DiagnosticMetadata { phase: DiagnosticPhase::Validation, impact: TreeImpact::Preserved, code: DiagnosticCode::from("E001") };
        let (start, end) = (Offset::from(2_u32), Offset::from(5_u32));
        writer.diagnose_with_metadata(start, end, NameText::from("bad token"), meta);
        writer.leave_node(end);
        let finished = writer.finished().as_ref();
        let (mut words, mut kept) = (dictionaries.layer(&FrozenDictionary::empty()), KeptDiagnostics::default());
        kept.0.extend(diagnostics::factory::new(Off,dictionaries.clone(),cells::factory::new(Off)).syntax_error_rows(ryo_tree::tree_read::types::DiagnosticRows::from(finished), FileId::from(3_u32), &mut words));
        assert_eq!(kept.0.len(), 1_usize, "emits one row per tree diagnostic");
        if let Some(row) = kept.0.first() {
            assert_eq!(row.file, FileId::from(3_u32), "preserves file id");
            for (sym, text) in [(row.message, &b"bad token"[..]), (row.phase, &b"validation"[..]), (row.impact, &b"preserved"[..]), (row.code, &b"E001"[..])] {
                assert_eq!(dictionaries.text(&words,TextId::from(u32::from(sym))), TextBytes::from(text), "diag text");
            }
        }
    }
    fn verify_render_outcomes() {
        let (mut state, mut words, context) = (MockState::new(0_u32), crate::author::types_test::fixture_symbols::new(Off).layer(&FrozenDictionary::empty()), RenderContext::from("expr".to_owned()));
        let selected = MockWalk::new(Off,crate::author::types_test::fixture_symbols::new(Off));
        let encoder=cells::factory::new(Off);
let policy=facts::factory::new(crate::connection::concepts::filler_writer::factory::new(encoder,*selected.instruments()),*selected.instruments());let provider=bind_facts(&policy,&selected);
let mut source=provider.open(&mut state);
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
        let (mut state, mut words) = (MockState::new(7_u32), crate::author::types_test::fixture_symbols::new(Off).layer(&FrozenDictionary::empty()));
        let selected = MockWalk::new(Off,crate::author::types_test::fixture_symbols::new(Off));
        let encoder=cells::factory::new(Off);
let policy=facts::factory::new(crate::connection::concepts::filler_writer::factory::new(encoder,*selected.instruments()),*selected.instruments());let provider=bind_facts(&policy,&selected);
let mut source=provider.open(&mut state);
        for demand in demands {
            probe.reset();
            let mut sink = store.write_filled(&prepared);
            let answer = fill(&mut source,Relation::TokenLink, demand, &mut words, &mut sink);
            assert_eq!((answer, probe.counts()), (FactAnswer::Answered(FillExtent::Asked), (5_usize, 5_usize)), "asked + 5 cols");
            let Ok(slot) = sink.filled() else { panic!("filled failed"); };
            let reader = store.raw(&slot);
            assert_eq!(usize::from(reader.rows()), 3_usize, "writes every row");
            for row_idx in 0_u32..3_u32 {
                for (col_idx, &want) in cells::factory::new(Off).encode_row::<TokenLink>(link_row(FileId::from(7_u32), row_idx)).iter().enumerate() {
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
        let storage = instrumentation::recording::Recorder::default();
        let (mut state, mut words) = (MockState::new(4_u32), crate::author::types_test::fixture_symbols::new(storage.clone()).layer(&FrozenDictionary::empty()));
        let selected = MockWalk::new(kit.clone(),crate::author::types_test::fixture_symbols::new(storage.clone()));
        let encoder=cells::factory::new(Off);
let policy=facts::factory::new(crate::connection::concepts::filler_writer::factory::new(encoder,selected.instruments().clone()),selected.instruments().clone());let provider=bind_facts(&policy,&selected);
let mut source=provider.open(&mut state);
        let mut expect = |rel: Relation, demand: &Demand, want: (FactAnswer, usize)| {
            let mut sink = store.write_filled(&prepared);
            let answer = fill(&mut source,rel, demand, &mut words, &mut sink);
            let rows = if matches!(answer, FactAnswer::Answered(_) | FactAnswer::Partial(_)) {
                let Ok(slot) = sink.filled() else { panic!("filled failed"); };
                usize::from(store.raw(&slot).rows())
            } else { 0_usize };
            assert_eq!((answer, rows), want, "fill result for {rel:?}");
        };
        let subset = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
        let asked = FactAnswer::Answered(FillExtent::Asked);
        expect(Relation::TokenLink, &subset, (asked.clone(), 3_usize));
        assert_eq!(probe.counts(), (5_usize, 5_usize), "5 takes and 5 cols");
        probe.reset();
        let node = u64::from(cells::factory::new(Off).node_id(FileId::from(4_u32), Position::from(1_u32)));
        expect(Relation::TokenLink, &key_of(0_u32, node), (asked, 1_usize));
        expect(Relation::TokenLink, &key_of(2_u32, 1_u64), (FactAnswer::Answered(FillExtent::Whole), 3_usize));
        probe.reset();
        expect(Relation::SyntaxTree, &Demand::Exists, (FactAnswer::Refused(AbsenceCause::NoSuchConstruct), 0_usize));
        assert_eq!(probe.counts().0, 0_usize, "refused touches no sink");
        let snapshot = kit.snapshot().expect("all dispatches completed");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        let fill = &points["language.fill.token_link"];
        assert_eq!(fill.calls, 3);
        let whole = concat!(module_path!(), "::TokenLinkFill.fill");
        let keyed = concat!(module_path!(), "::TokenLinkFill.fill_key");
        assert_eq!(points[whole].calls, 2);
        assert_eq!(points[keyed].calls, 1);
        let dictionary = storage.snapshot().expect("dictionary measurements closed");
        for name in [whole, keyed, "language.fill.token_link"] {
            assert!(dictionary.threads.values().all(|log| !log.points.contains_key(name)));
        }
        assert_eq!(fill.counts["rows"], 7);
        assert_eq!(fill.outcomes["written"], 3);
        let refused = &points["language.fill.syntax_tree"];
        assert_eq!(refused.counts["rows"], 0);
        assert_eq!(refused.outcomes["absent"], 1);
    }
    fn verify_named_relations() {
        static_items! {
            use ryo_relations::catalog::types::NameRef;
            static COLS: &[FileColumn] = &[FileColumn { name: NameRef::literal("label"), kind: CellKind::Symbol }, FileColumn { name: NameRef::literal("file"), kind: CellKind::File }, FileColumn { name: NameRef::literal("rank"), kind: CellKind::Number }];
            static SCHEMA_A: FileRelation = FileRelation { name: NameRef::literal("alpha"), columns: COLS };
            static SCHEMA_B: FileRelation = FileRelation { name: NameRef::literal("beta"), columns: COLS };
        }
        let probe = FillProbe::default();
        let mut store = test_tables::open_worker(probe.clone());
        let prepared = store.prepare(&shape_for(&[("label", CellKind::Symbol), ("file", CellKind::File), ("rank", CellKind::Number)]));
        let mut state = MockState::new(2_u32);
        let mut named_words = crate::author::types_test::fixture_symbols::new(Off).layer(&FrozenDictionary::empty());
        let named_worker = MockWalk::new(Off,crate::author::types_test::fixture_symbols::new(Off));
        let mut run_named = |mock: &mut MockState| {
            let encoder=cells::factory::new(Off);
let policy=facts::factory::new(crate::connection::concepts::filler_writer::factory::new(encoder,*named_worker.instruments()),*named_worker.instruments());let provider=bind_facts(&policy,&named_worker);
let mut source=provider.open(mock);
            let (mut sink_a, mut sink_b) = (store.write_filled(&prepared), store.write_filled(&prepared));
            let req = NamedRequest { relations: &[&SCHEMA_A, &SCHEMA_B], words: &mut named_words };
            named(&mut source,req,&mut [&mut sink_a, &mut sink_b])
        };
        let replies = run_named(&mut state);
        assert_eq!(replies, vec![Ok(FileRows::Complete), Ok(FileRows::Partial(ToolMessage::from("incomplete named".to_owned())))], "named replies");
        assert_eq!(probe.counts(), (6_usize, 6_usize), "3 takes and 3 cols");
        state.short_named = true;
        assert_eq!(run_named(&mut state), vec![Err(WalkError::Library), Err(WalkError::Library)], "short reply refuses every schema");
        probe.reset();
        {
            let policy=facts::factory::new(crate::connection::concepts::filler_writer::factory::new(cells::factory::new(Off),Off),Off);
            let provider=bind_facts(&policy,&named_worker);
            let mut source=provider.open(&mut state);
            let mut sink=store.write_filled(&prepared);
            let request=NamedRequest{relations:&[&SCHEMA_A,&SCHEMA_B],words:&mut named_words};
            assert_eq!(named(&mut source,request,&mut [&mut sink]),vec![Err(WalkError::Library);2]);
            assert_eq!(probe.counts(),(0,0),"mismatched outputs must not reach the provider");
        }
        let kit = instrumentation::recording::Recorder::default();
        let mut file = ();
        let mut unsupported_words=crate::author::types_test::fixture_symbols::new(kit.clone()).layer(&FrozenDictionary::empty());
        let selected = UnrenderedWalk(kit.clone());
        let encoder=cells::factory::new(Off);
let policy=facts::factory::new(crate::connection::concepts::filler_writer::factory::new(encoder,selected.instruments().clone()),selected.instruments().clone());let provider=bind_facts(&policy,&selected);
let mut unsupported=provider.open(&mut file);
        let mut sink = store.write_filled(&prepared);
        let request = NamedRequest { relations: &[&SCHEMA_A, &SCHEMA_B], words: &mut unsupported_words };
        assert_eq!(named(&mut unsupported,request,&mut [&mut sink]), vec![Err(WalkError::Unsupported), Err(WalkError::Unsupported)]);
        assert_eq!(probe.counts(), (0, 0), "unsupported requests leave sinks untouched");
        let snapshot = kit.snapshot().expect("named dispatch completed");
        let point = &snapshot.threads[&std::thread::current().id()].points["language.named"];
        assert_eq!(point.calls, 1);
        assert_eq!(point.counts["relations"], 2);
        let empty = NamedRequest { relations: &[], words: &mut unsupported_words };
        assert_eq!(named(&mut unsupported,empty,&mut [&mut sink][..0]), Vec::new());
    }
}

struct MockWalk<I, D>(TokenLinkFill<I>, D);
impl<I, D> MockWalk<I, D> {
    fn new(instruments: I, dictionaries: D) -> Self {
        Self(TokenLinkFill { instruments }, dictionaries)
    }
}
struct MockState {
    file: FileId,
    short_named: bool,
    seen_renders: Vec<Position>,
}
impl MockState {
    compact_methods! {
        fn new(file: u32) -> Self { Self {file: FileId::from(file), short_named: false, seen_renders: Vec::new() } }
    }
}

struct TokenLinkFill<I> {
    instruments: I,
}
crate::fills! {
    TokenLinkFill<I> => TokenLink, file<'f>(FileId) |file, _words, rows| {
        for index in 0_u32..3_u32 { rows.write(link_row(*file, index)); }
    }
    key(Column::TokenLink(TokenLinkColumn::Source)) |file, _words, key, rows| {
        let pos = u32::from(cells::factory::new(Off).node_position(NodeId::from(u64::from(key))));
        if pos < 3_u32 { rows.write(link_row(*file, pos)); }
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

impl<I: Instruments, D: Dictionaries> SyntaxRenderer<MockWalk<I, D>> for MockWalk<I, D> {
    type Callback = SyntaxWriter<Self>;
    const RENDER: SyntaxRendering<SyntaxWriter<Self>> =
        SyntaxRendering::Supported(|worker, file, request, words| {
            file.seen_renders.push(request.node);
            match u32::from(request.node) {
                0_u32 => Ok(RenderOutcome::Rendered(
                    worker.1.intern(words, TextBytes::from(&b"rendered"[..])),
                )),
                1_u32 => Ok(RenderOutcome::NotApplicable),
                2_u32 => Ok(RenderOutcome::Unsupported(RenderReason::from(7_u8))),
                _ => Err(WalkError::Library),
            }
        });
}

impl<I: Instruments, D: Dictionaries> Fillers for MockWalk<I, D> {
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.0.instruments
    }
    type File<'f> = MockState;
    type Renderer = Self;
    ryo_relations::each_relation!(no_fillers_except_token_link_group);

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Provider(|worker, file, request, out| {
            if file.short_named {
                return vec![Ok(FileRows::Complete)];
            }
            let mut results = Vec::with_capacity(request.relations.len());
            for (idx, (schema, sink)) in request.relations.iter().zip(out.iter_mut()).enumerate() {
                let word = worker.1.intern(
                    request.words,
                    TextBytes::from(<&str>::from(schema.name).as_bytes()),
                );
                for column in schema.columns {
                    let mut cells = sink.take();
                    cells.0.clear();
                    cells.0.push(match column.kind {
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
        fn token_link(&self,file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<TokenLinkRow>) -> Fill {
            let mut bound = crate::fills!(@bind &self.0, rows,crate::walk::factory::new(self.instruments().clone()));
            match demand {
                Demand::Columns(_) | Demand::Exists => crate::connection::concepts::keyed_fill_dispatch::interface::KeyedFillDispatchServicePort::fill_all(&mut bound, crate::connection::types::FillContext { file: &mut file.file, words }),
                Demand::Key { column, key } => crate::connection::concepts::keyed_fill_dispatch::interface::KeyedFillDispatchServicePort::fill_by_key(&mut bound, crate::connection::types::FillContext { file: &mut file.file, words }, *column, *key),
            }
        }
        fn completeness(&self, _: &Self::File<'_>) -> FileCompleteness {
            FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
        }
        fn coverage(&self, relation: Relation) -> Coverage {
            if relation == Relation::TokenLink { Coverage::Answers } else { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        }
        fn fills_are_complete(&self, _: &Self::File<'_>) -> FillCompleteness { FillCompleteness::Complete }
        fn notes(&self) -> crate::connection::concepts::fillers::interface::FileNotes<Self> {
            crate::connection::concepts::fillers::interface::FileNotes::FromSource(|_, file, tree, bytes, out| {

                assert_eq!(file.file, FileId::from(7_u32));
                assert_eq!(ryo_tree::tree_read::types::FileSummary::from(tree).elements, Count::from(1_usize));
                let mut buffer = Vec::from(core::mem::replace(out, Bytes::empty()));
                buffer.extend_from_slice(<&[u8]>::from(bytes));
                *out = Bytes::from(buffer);
            })
        }
        fn spells(&self, _: KindBits) -> TextCarriage { TextCarriage::Omitted }
        fn vocabulary(&self) -> WalkVocabulary { WalkVocabulary::empty() }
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
    let _id = fixed::factory::new(Off).fixed(&names, FixedWord::from(1_u32));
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

struct UnrenderedWalk<I>(I);

impl<I: Instruments> Fillers for UnrenderedWalk<I> {
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.0
    }
    type File<'f> = ();
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(crate::no_fillers);
    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    compact_methods! {
        fn completeness(&self, (): &()) -> FileCompleteness {
            FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
        }
        fn coverage(&self, _: Relation) -> Coverage { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        fn fills_are_complete(&self, (): &()) -> FillCompleteness { FillCompleteness::Complete }
        fn notes(&self) -> crate::connection::concepts::fillers::interface::FileNotes<Self> {
            crate::connection::concepts::fillers::interface::FileNotes::Absent
        }
        fn spells(&self, _: KindBits) -> TextCarriage { TextCarriage::Omitted }
        fn vocabulary(&self) -> WalkVocabulary { WalkVocabulary::empty() }
    }
}

#[test]
fn unsupported_renderer_returns_canonical_unrendered_outcome() {
    let mut state = ();
    let mut words =
        crate::author::types_test::fixture_symbols::new(Off).layer(&FrozenDictionary::empty());
    let selected = UnrenderedWalk(Off);
    let encoder = cells::factory::new(Off);
    let policy = facts::factory::new(
        crate::connection::concepts::filler_writer::factory::new(encoder, *selected.instruments()),
        *selected.instruments(),
    );
    let provider = bind_facts(&policy, &selected);
    let mut source = provider.open(&mut state);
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
    let mut tree = crate::author::types_test::fixture_trees::new(Off).empty();
    let writer = tree.writer(Count::from(1_usize));
    writer.enter_node(
        KindBits::from(1_u16),
        FieldCode::NO_FIELD,
        Offset::from(0_u32),
    );
    writer.leave_node(Offset::from(5_u32));
    let finished = writer.finished().as_ref();
    let bytes = ByteSlice::from(&b"hello"[..]);
    let mut output = Bytes::from(b"kept:".to_vec());
    let mut empty = ();
    let unrendered = UnrenderedWalk(Off);
    let encoder = cells::factory::new(Off);
    let policy = facts::factory::new(
        crate::connection::concepts::filler_writer::factory::new(
            encoder,
            *unrendered.instruments(),
        ),
        *unrendered.instruments(),
    );
    let provider = bind_facts(&policy, &unrendered);
    let mut absent = provider.open(&mut empty);
    absent.notes(finished, bytes, &mut output);
    assert_eq!(output, Bytes::from(b"kept:".to_vec()));
    let mut state = MockState::new(7);
    let selected = MockWalk::new(Off, crate::author::types_test::fixture_symbols::new(Off));
    let selected_encoder = cells::factory::new(Off);
    let selected_policy = facts::factory::new(
        crate::connection::concepts::filler_writer::factory::new(
            selected_encoder,
            *selected.instruments(),
        ),
        *selected.instruments(),
    );
    let selected_provider = bind_facts(&selected_policy, &selected);
    let mut source = selected_provider.open(&mut state);
    source.notes(finished, bytes, &mut output);
    assert_eq!(output, Bytes::from(b"kept:hello".to_vec()));
}

#[test]
fn checked_file_reports_lexical_and_syntax_completeness() {
    let worker = UnrenderedWalk(Off);
    check(&bind_facts(
        &super::factory::new(
            crate::connection::concepts::filler_writer::factory::new(cells::factory::new(Off), Off),
            Off,
        ),
        &worker,
    ));
}
fn check(service: &impl WorkerFactsServicePort<Worker = UnrenderedWalk<Off>>) {
    let mut file = ();
    let service = service.open(&mut file);
    assert_eq!(
        service.completeness(),
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete
        }
    );
}

fn fill<F, T>(
    facts: &mut F,
    relation: Relation,
    demand: &Demand,
    words: &mut Dictionary,
    writer: &mut T,
) -> FactAnswer
where
    F: FileFactsServicePort,
    T: TableFill,
{
    let bound = F::Fill::from((facts, writer));
    match demand {
        Demand::Columns(columns) => bound.fill_columns(relation, columns, words),
        Demand::Exists => bound.fill_exists(relation, words),
        Demand::Key { column, key } => bound.fill_key(relation, *column, *key, words),
    }
}

fn named<F, T>(
    facts: &mut F,
    request: NamedRequest<'_, '_>,
    output: &mut [&mut T],
) -> Vec<Result<FileRows, WalkError>>
where
    F: FileFactsServicePort,
    T: TableFill,
{
    F::Named::from((facts, output)).named(request).0
}

fn bind_facts<'a, W, F>(factory: &'a F, worker: &'a W) -> F::Session<'a, W>
where
    W: Fillers,
    F: FactsServicePort<W::Instruments>,
{
    F::Session::from((factory, worker))
}

struct Decline;
struct DeclinedBatch<R, P>(PhantomData<fn() -> (R, P)>);
impl FillerWriterServicePort for Decline {
    type Batch<'a, R, F, P>
        = DeclinedBatch<R, P>
    where
        Self: 'a,
        R: RelationsItem + 'a,
        F: TableFill + ?Sized + 'a,
        P: ProducerServicePort<R> + 'a,
        CatalogMembership: From<[R; 0]>;
    fn refused(&self, _: AbsenceCause) -> FillResult {
        panic!("token links have a registered producer")
    }
}
impl<R, P, F: ?Sized> From<(&Decline, &mut F, P)> for DeclinedBatch<R, P> {
    fn from(_: (&Decline, &mut F, P)) -> Self {
        Self(PhantomData)
    }
}
impl<R: RelationsItem, P: ProducerServicePort<R>> BatchServicePort for DeclinedBatch<R, P>
where
    CatalogMembership: From<[R; 0]>,
{
    type Relation = R;
    type Producer = P;
    fn run<const WIDTH: usize>(self) -> FillResult {
        assert_eq!(WIDTH, 5);
        FillResult {
            answer: FactAnswer::Refused(AbsenceCause::NotYetRead),
            rows: CountAmount::from(0_u64),
        }
    }
}

#[test]
fn selected_column_policy_controls_catalog_dispatch() {
    let probe = FillProbe::default();
    let mut store = test_tables::open_worker(probe.clone());
    let prepared = store.prepare(&token_link_shape());
    let dictionaries = crate::author::types_test::fixture_symbols::new(Off);
    let mut words = dictionaries.layer(&FrozenDictionary::empty());
    let worker = MockWalk::new(Off, dictionaries);
    let policy = facts::factory::new(Decline, Off);
    let provider = bind_facts(&policy, &worker);
    let mut state = MockState::new(7);
    let mut source = provider.open(&mut state);
    let mut sink = store.write_filled(&prepared);
    let answer = fill(
        &mut source,
        Relation::TokenLink,
        &Demand::Exists,
        &mut words,
        &mut sink,
    );
    assert_eq!(answer, FactAnswer::Refused(AbsenceCause::NotYetRead));
    assert_eq!(probe.counts(), (0, 0));
}
