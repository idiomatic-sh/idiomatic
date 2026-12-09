//! Unit tests for `ConnectionService`, `FactSource`, `fixed`, `syntax_error_rows`,
//! `filled`, `filled_keyed`, `render`, and `named`.

use super::{
    concepts::{file_project::interface::FileProject, vocabulary::types::WalkVocabulary},
    errors::WalkError,
    interface::{Connection as _, FactSource as _, Fillers},
    service::ConnectionService,
    types::{
        Coverage, FactAnswer, FieldRequest, FileColumn, FileCompleteness, FileRelation, FileRows,
        Fill, FillCompleteness, FillExtent, LanguageNaming, NamedRequest, NoteRequest, WalkRequest,
    },
};
use crate::author::{
    concepts::{diagnostics::types::SyntaxCompleteness, symbol_table::types::Symbols},
    types::{
        ByteSlice, Bytes, FilePath, FixedNames, FixedWord, ObservedEntries, ObservedEntryState,
        ProjectSearchScope, SourcePath, ToolMessage,
    },
};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName, point_literal};
use ryo_operators::{
    ColumnSet, Demand, RenderContext, RenderOutcome, RenderReason, RenderRequest, TextCarriage,
};
use ryo_relations::{
    AbsenceCause, Cells as _, CellsService, Column, FileId, Missing, Relation, ReportText, Rows,
    Symbol,
    syntax_error::SyntaxErrorRow,
    token_link::{TokenLink, TokenLinkColumn, TokenLinkRow},
};
use ryo_store::{ColumnPoolService, Stores};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, Lookup as _, TextBytes, TextId};
use ryo_table::{
    ByteSpan, CellKind, CellWord, ColumnNumber, Count, NameText, Offset, Position, Shape,
    ShapeColumn, StoreFactory as _, StoredRead as _, TableFill, Tables as _, WorkerShare,
};
use ryo_tree::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, FileTree, KindBits, TreeImpact,
    TreeWrite as _, tree_write,
};
use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

macro_rules! compact_methods {
    ($(fn $name:ident($($params:tt)*) $(-> $ret:ty)? { $($body:tt)* })*) => {
        $(fn $name($($params)*) $(-> $ret)? { $($body)* })*
    };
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

struct NoProject(ProjectSearchScope);
impl FileProject for NoProject {
    compact_methods! {
        fn entry(&self, _: &Path) -> ObservedEntryState { ObservedEntryState::Unknown }
        fn entries(&self, _: &[FilePath]) -> ObservedEntries { ObservedEntries::default() }
        fn search_scope(&self) -> &ProjectSearchScope { &self.0 }
    }
}

compact_methods! {
    fn shape_for(columns: &[(&str, CellKind)]) -> Shape {
        Shape::from(columns.iter().map(|&(name, kind)| ShapeColumn { name: name.to_owned().into(), kind }).collect::<Vec<_>>())
    }
    fn link_row(file: FileId, pos: u32) -> TokenLinkRow {
        let span = ByteSpan { start: Offset::from(pos), end: Offset::from(pos + 1_u32) };
        TokenLinkRow {
            source: CellsService.node_id(file, Position::from(pos)),
            target: CellsService.node_id(file, Position::from(pos + 1_u32)),
            link_kind: Symbol::from(1_u32),
            file,
            span,
        }
    }
    fn key_of(col: u32, raw: u64) -> Demand {
        Demand::Key { column: ColumnNumber::from(col), key: CellWord::from(raw) }
    }
}

macro_rules! static_items {
    ($($item:item)*) => { $($item)* };
}

struct MockWalk;
struct MockState {
    file: FileId,
    short_named: bool,
    seen_renders: Vec<Position>,
}
impl MockState {
    compact_methods! {
        fn new(file: u32) -> Self { Self { file: FileId::from(file), short_named: false, seen_renders: Vec::new() } }
    }
}

struct TokenLinkFill;
crate::fills! {
    TokenLinkFill => TokenLink, walk(MockWalk) |file, _words, rows| {
        for index in 0_u32..3_u32 { rows.write(link_row(file.file, index)); }
    }
    key(Column::TokenLink(TokenLinkColumn::Source)) |file, _words, key, rows| {
        let pos = u32::from(CellsService.node_position(ryo_relations::NodeId::from(u64::from(key))));
        if pos < 3_u32 { rows.write(link_row(file.file, pos)); }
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

impl Fillers for MockWalk {
    type File<'f> = MockState;
    ryo_relations::each_relation!(no_fillers_except_token_link_group);

    compact_methods! {
        fn token_link(file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<TokenLinkRow>) -> Fill {
            ConnectionService.filled_keyed::<TokenLinkFill>(file, words, demand, rows)
        }
        fn completeness(_: &Self::File<'_>) -> FileCompleteness {
            FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
        }
        fn coverage(relation: Relation) -> Coverage {
            if relation == Relation::TokenLink { Coverage::Answers } else { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        }
        fn fills_are_complete(_: &mut Self::File<'_>) -> FillCompleteness { FillCompleteness::Complete }
        fn notes(_: &mut Self::File<'_>, _: &FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}
        fn spells(_: KindBits) -> TextCarriage { TextCarriage::Omitted }
        fn vocabulary() -> WalkVocabulary { WalkVocabulary::default() }
        fn render(file: &mut Self::File<'_>, request: RenderRequest<'_>, words: &mut Dictionary) -> Result<RenderOutcome, WalkError> {
            file.seen_renders.push(request.node);
            match u32::from(request.node) {
                0_u32 => Ok(RenderOutcome::Rendered(words.intern(TextBytes::from(&b"rendered"[..])))),
                1_u32 => Ok(RenderOutcome::NotApplicable),
                2_u32 => Ok(RenderOutcome::Unsupported(RenderReason::from(7_u8))),
                _ => Err(WalkError::Library),
            }
        }
        fn named(file: &mut Self::File<'_>, request: NamedRequest<'_, '_>, out: &mut [&mut dyn TableFill]) -> Vec<Result<FileRows, WalkError>> {
            if file.short_named { return vec![Ok(FileRows::Complete)]; }
            request.relations.iter().zip(out.iter_mut()).enumerate().map(|(idx, (schema, sink))| {
                let word = request.words.intern(TextBytes::from(<&str>::from(schema.name).as_bytes()));
                for column in schema.columns {
                    let mut cells = sink.take();
                    cells.clear();
                    cells.push(match column.kind {
                        CellKind::Symbol => CellWord::from(u64::from(u32::from(word))),
                        CellKind::File => CellWord::from(u64::from(u32::from(request.request.file))),
                        CellKind::Number | CellKind::Node | CellKind::Span | CellKind::Flag => CellWord::from(u64::try_from(idx).unwrap_or(0_u64)),
                    });
                    sink.column(cells);
                }
                if idx == 1_usize { Ok(FileRows::Partial(ToolMessage::from("incomplete named".to_owned()))) } else { Ok(FileRows::Complete) }
            }).collect()
        }
    }
}

#[test]
fn a_fixed_word_is_its_place_in_each_languages_own_words() {
    let names = FixedNames(vec![NameText::from("next-token"), NameText::from("other")]);
    let mut base = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let _empty = base.intern(TextBytes::from(&b""[..]));
    for &entry in &names.0 {
        let _id = base.intern(TextBytes::from(<&str>::from(entry).as_bytes()));
    }
    let frozen = ryo_symbols::intern::service::freeze(base);
    let mut words = ryo_symbols::intern::service::layer(&frozen);

    let first = ConnectionService.fixed(&names, FixedWord::from(0_u32));
    assert_eq!(first, TextId::from(1_u32), "first fixed word is place 1");
    let got = words.intern(TextBytes::from(&b"next-token"[..]));
    assert_eq!(got, first, "interning matches fixed id");
    ryo_symbols::intern::service::clear(&mut words);
    let again = ConnectionService.fixed(&names, FixedWord::from(0_u32));
    assert_eq!(again, first, "fixed word survives clear");
}

#[test]
#[should_panic(expected = "is past the 1 fixed names")]
fn a_handle_past_the_fixed_names_panics_the_assertion_of_a_test_build() {
    let names = FixedNames(vec![NameText::from("only-one")]);
    let _id = ConnectionService.fixed(&names, FixedWord::from(1_u32));
}

#[test]
fn syntax_error_rows_writes_tree_diagnostics() {
    let mut tree = FileTree::default();
    let mut writer = tree_write::service::writer(&mut tree, Count::from(2_usize));
    writer.enter_node(
        KindBits::from(1_u16),
        ryo_tree::NO_FIELD,
        Offset::from(0_u32),
    );
    let meta = DiagnosticMetadata {
        phase: DiagnosticPhase::Validation,
        impact: TreeImpact::Preserved,
        code: DiagnosticCode::from("E001"),
    };
    let (start, end) = (Offset::from(2_u32), Offset::from(5_u32));
    writer.diagnose_with_metadata(start, end, NameText::from("bad token"), meta);
    writer.leave_node(end);
    let finished = tree_write::service::finished(&mut writer);

    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut kept = KeptDiagnostics::default();
    ConnectionService.syntax_error_rows(finished, FileId::from(3_u32), &mut words, &mut kept);
    assert_eq!(kept.0.len(), 1_usize, "emits one row per tree diagnostic");
    if let Some(row) = kept.0.first() {
        assert_eq!(row.file, FileId::from(3_u32), "preserves file id");
        for (sym, text) in [
            (row.message, &b"bad token"[..]),
            (row.phase, &b"validation"[..]),
            (row.impact, &b"preserved"[..]),
            (row.code, &b"E001"[..]),
        ] {
            let got = words.text(TextId::from(u32::from(sym)));
            assert_eq!(got, TextBytes::from(text), "diag text");
        }
    }
}

#[test]
fn a_fill_crosses_once_per_column_and_writes_every_column() {
    let probe = FillProbe::default();
    let stores = Stores::new(ColumnPoolService::new(probe.clone()), probe.clone());
    let mut store = stores.worker(WorkerShare(Count::from(1_usize)));
    let prepared = store.prepare(&shape_for(&[
        ("source", CellKind::Node),
        ("target", CellKind::Node),
        ("link_kind", CellKind::Symbol),
        ("file", CellKind::File),
        ("span", CellKind::Span),
    ]));
    let mut state = MockState::new(4_u32);
    let mut source = ConnectionService.file_source::<MockWalk, Off>(&mut state, &Off);
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut expect = |rel: Relation, demand: &Demand, want: (FactAnswer, usize)| {
        let mut sink = store.write_filled(&prepared);
        let answer = source.fill(rel, demand, &mut words, &mut sink);
        let rows = if matches!(answer, FactAnswer::Answered(_) | FactAnswer::Partial(_)) {
            let Ok(slot) = store.filled(sink) else {
                panic!("filled failed");
            };
            let table = store.bound(&slot);
            usize::from(store.read(&table).rows())
        } else {
            0_usize
        };
        assert_eq!((answer, rows), want, "fill result for {rel:?}");
    };

    let subset = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
    let asked = FactAnswer::Answered(FillExtent::Asked);
    expect(Relation::TokenLink, &subset, (asked.clone(), 3_usize));
    assert_eq!(probe.counts(), (5_usize, 5_usize), "5 takes and 5 cols");

    probe.reset();
    let node = u64::from(CellsService.node_id(FileId::from(4_u32), Position::from(1_u32)));
    let keyed = key_of(0_u32, node);
    expect(Relation::TokenLink, &keyed, (asked, 1_usize));
    let whole = FactAnswer::Answered(FillExtent::Whole);
    expect(Relation::TokenLink, &key_of(2_u32, 1_u64), (whole, 3_usize));

    probe.reset();
    let refused = FactAnswer::Refused(AbsenceCause::NoSuchConstruct);
    expect(Relation::SyntaxTree, &Demand::Exists, (refused, 0_usize));
    assert_eq!(probe.counts().0, 0_usize, "refused touches no sink");
}

#[test]
fn file_source_forwards_render_outcomes() {
    let mut state = MockState::new(0_u32);
    let mut source = ConnectionService.file_source::<MockWalk, Off>(&mut state, &Off);
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let context = RenderContext::from("expr".to_owned());
    let mut render = |node: u32| {
        let req = RenderRequest {
            node: Position::from(node),
            context: &context,
        };
        source.render(req, &mut words)
    };
    let (res0, res1, res2, res3) = (render(0_u32), render(1_u32), render(2_u32), render(3_u32));
    assert!(matches!(res0, Ok(RenderOutcome::Rendered(_))), "rendered");
    assert!(matches!(res1, Ok(RenderOutcome::NotApplicable)), "na");
    assert!(matches!(res2, Ok(RenderOutcome::Unsupported(_))), "unsup");
    assert_eq!(res3.err(), Some(WalkError::Library), "library error");
    drop(source);
    assert_eq!(state.seen_renders.len(), 4_usize, "observed four");
}

#[test]
fn a_named_relation_writes_its_declared_columns_in_order() {
    static_items! {
        use ryo_relations::catalog::service::name_ref_literal as lit;
        static COLS: &[FileColumn] = &[FileColumn { name: lit(b"label"), kind: CellKind::Symbol }, FileColumn { name: lit(b"file"), kind: CellKind::File }, FileColumn { name: lit(b"rank"), kind: CellKind::Number }];
        static SCHEMA_A: FileRelation = FileRelation { name: lit(b"alpha"), columns: COLS };
        static SCHEMA_B: FileRelation = FileRelation { name: lit(b"beta"), columns: COLS };
    }

    let probe = FillProbe::default();
    let stores = Stores::new(ColumnPoolService::new(probe.clone()), probe.clone());
    let mut store = stores.worker(WorkerShare(Count::from(1_usize)));
    let prepared = store.prepare(&shape_for(&[
        ("label", CellKind::Symbol),
        ("file", CellKind::File),
        ("rank", CellKind::Number),
    ]));
    let (tree, project) = (
        FileTree::default(),
        NoProject(ProjectSearchScope::Undeclared),
    );
    let (mut state, mut symbols) = (MockState::new(2_u32), Symbols::default());
    let mut named_words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut run_named = |mock: &mut MockState, path: &'static str, file: u32| {
        let mut source = ConnectionService.file_source::<MockWalk, Off>(mock, &Off);
        let (mut sink_a, mut sink_b) =
            (store.write_filled(&prepared), store.write_filled(&prepared));
        let request = WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(file),
            source: ByteSlice::from(&b""[..]),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Unwanted,
        };
        let req = NamedRequest {
            tree: &tree,
            relations: &[&SCHEMA_A, &SCHEMA_B],
            request,
            project: &project,
            words: &mut named_words,
            symbols: &mut symbols,
        };
        source.named(req, &mut [&mut sink_a, &mut sink_b])
    };

    let replies = run_named(&mut state, "a.src", 2_u32);
    assert_eq!(replies.len(), 2_usize, "one reply per schema");
    assert_eq!(replies.first(), Some(&Ok(FileRows::Complete)), "first");
    let want = Ok(FileRows::Partial(ToolMessage::from(
        "incomplete named".to_owned(),
    )));
    assert_eq!(replies.get(1_usize), Some(&want), "second partial");
    assert_eq!(probe.counts(), (6_usize, 6_usize), "3 takes and 3 cols");

    state.short_named = true;
    let short = run_named(&mut state, "b.src", 3_u32);
    assert_ne!(short.len(), 2_usize, "short reply mismatch detected");
}
