//! Numbered walk adapter, whole/keyed/named fills, and walk refusal contract tests (`tests.tsv:60`).

use crate::catalog_shape;
use crate::recorder::PointLog;
use crate::store_table::open_worker;
use crate::subject::{
    ByteSlice, ByteSpan, CellWord, Cells as _, CellsService, ColumnNumber, ColumnRead as _, Demand,
    FactAnswer, FactSource, FieldRequest, FileId, FileRows, FillCompleteness, FillExtent,
    LanguageNaming, Missing, NamedRequest, NoteRequest, NumberedConsumer, NumberedFile,
    NumberedWalk, Offset, Position, Relation, RowNumber, SourcePath, Symbols, TextId, ToolMessage,
    TypedReader, Value, VisitRequest, WalkError, WalkRequest, WordRequest,
};
use crate::walk_fixture::{FixtureWalk, fixture_tag, named_shape};
use instrumentation::{Off, outcome_literal, point_literal};
use ryo_language::{FileTreeFactory, FileTrees as _};
use ryo_language::{PlaceLookup, SymbolTable, SymbolTableService, SymbolText};
use ryo_relations::{
    NO_SYMBOL,
    cells::types::{Name, NamePlace},
    terms::types::Symbol,
};
use ryo_table::NameText;
use ryo_table::{RowCount, StoredRead as _, TableColumns as _, Tables};
use ryo_tree::KindBits;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// Encodes `(file, pos)` as a table `CellWord`.
fn node_word(file: FileId, pos: u32) -> CellWord {
    CellWord::from(u64::from(CellsService.node_id(file, Position::from(pos))))
}

/// Builds a `WalkRequest` with unwanted fields.
fn simple_request<'a>(path: &'a str, file: u32, source: &'a [u8]) -> WalkRequest<'a> {
    WalkRequest {
        path: SourcePath::from(path),
        file: FileId::from(file),
        source: ByteSlice::from(source),
        fields: FieldRequest::Unwanted,
    }
}

/// Runs one typed reader visit with fresh tree/symbols buffers.
fn visit_walk<R, C>(
    kit: &PointLog,
    reader: &mut R,
    req: WalkRequest<'_>,
    consumer: &mut C,
) -> Result<(), WalkError>
where
    R: TypedReader<Instruments = PointLog>,
    C: NumberedConsumer<Instruments = PointLog>,
{
    let (mut tree, mut syms) = (
        FileTreeFactory::new(kit.clone()).empty(),
        Symbols::default(),
    );
    reader.visit(
        VisitRequest {
            request: req,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        },
        &mut tree,
        &mut syms,
        consumer,
    )
}

/// Binds and releases validated slots back to `store`.
fn release_slots<T, const N: usize>(store: &mut T, slots: [T::Validated; N])
where
    T: Tables,
{
    for slot in slots {
        let table = store.bound(&slot);
        store.release(table);
    }
}

/// Fills `fixture_tag` through `named`, asserts `expected`, and returns the validated slot.
fn fill_named_tag<T, F>(
    store: &mut T,
    shape: &T::Prepared,
    file: &mut NumberedFile<'_, PointLog, F>,
    expected: FileRows,
) -> T::Validated
where
    T: Tables,
    F: FactSource<Instruments = PointLog> + ?Sized,
{
    let mut writer = store.write_filled(shape);
    let named_req = NamedRequest {
        relations: &[fixture_tag()],
        words: file.named_words,
    };
    let replies = file.facts.named(named_req, &mut [&mut writer]);
    assert_eq!(replies, vec![Ok(expected)], "named reply");
    store.filled(writer).expect("valid tag fill")
}

/// Consumer filling whole, keyed, diagnostic, and named relations into independent stores in one visit.
struct OrderedRowVerifier<'s, T>
where
    T: Tables,
{
    /// Pooled worker store holding all independent relation tables.
    store: &'s mut T,
    /// Prepared shapes `(Function, TokenLink, SyntaxError, fixture_tag)`.
    shapes: [&'s T::Prepared; 4],
    /// Original walk request.
    request: WalkRequest<'s>,
    /// Instrumentation recorder verifying `fills_are_complete` triggers zero fills.
    kit: &'s PointLog,
    /// Whether consumption ran.
    verified: bool,
}

impl<T> OrderedRowVerifier<'_, T>
where
    T: Tables,
{
    /// Fills `relation` using `self.shapes[shape_idx]`, asserts `expected`, and returns the validated slot.
    fn fill_slot<F>(
        &mut self,
        file: &mut NumberedFile<'_, PointLog, F>,
        relation: Relation,
        shape_idx: usize,
        demand: &Demand,
        expected: &FactAnswer,
    ) -> T::Validated
    where
        F: FactSource<Instruments = PointLog> + ?Sized,
    {
        let mut writer = self.store.write_filled(self.shapes[shape_idx]);
        let ans = file
            .facts
            .fill(relation, demand, file.fact_words, &mut writer);
        assert_eq!(&ans, expected, "fill answer for {relation:?}");
        self.store.filled(writer).expect("validated fill")
    }

    /// Fills `TokenLink` with `demand`, asserts `expected`, and returns the validated slot.
    fn fill_link<F>(
        &mut self,
        file: &mut NumberedFile<'_, PointLog, F>,
        demand: &Demand,
        expected: &FactAnswer,
    ) -> T::Validated
    where
        F: FactSource<Instruments = PointLog> + ?Sized,
    {
        self.fill_slot(file, Relation::TokenLink, 1_usize, demand, expected)
    }

    /// Asserts row count and selected `(column, row, expected_word)` cells on a raw validated slot.
    fn check_slot(&self, slot: &T::Validated, rows: usize, cells: &[(u32, u32, CellWord)]) {
        let view = self.store.raw(slot);
        assert_eq!(view.rows(), RowCount::from(rows), "expected {rows} rows");
        for &(col, row, expected) in cells {
            let got = view
                .column(ColumnNumber::from(col))
                .at(RowNumber::from(row));
            assert_eq!(got, expected, "cell ({col}, {row}) mismatch");
        }
    }

    /// Checks `Function`, `SyntaxError`, and `fixture_tag` rows through borrowed raw column cursors.
    fn verify_primary_relations<F>(&mut self, file: &mut NumberedFile<'_, PointLog, F>)
    where
        F: FactSource<Instruments = PointLog> + ?Sized,
    {
        let fid = self.request.file;
        let asked = FactAnswer::Answered(FillExtent::Asked);
        let func = self.fill_slot(file, Relation::Function, 0_usize, &Demand::Exists, &asked);
        let diag = self.fill_slot(
            file,
            Relation::SyntaxError,
            2_usize,
            &Demand::Exists,
            &asked,
        );
        let tag = fill_named_tag(self.store, self.shapes[3_usize], file, FileRows::Complete);

        let view = self.store.raw(&func);
        assert_eq!(view.rows(), RowCount::from(3_usize), "3 function rows");
        let id_col = view.column(ColumnNumber::from(0_u32));
        let name_col = view.column(ColumnNumber::from(1_u32));
        for (idx, &(pos, expected_text)) in [(1_u32, "one"), (2_u32, "two"), (3_u32, "three")]
            .iter()
            .enumerate()
        {
            let row = RowNumber::from(u32::try_from(idx).expect("row fits u32"));
            assert_eq!(id_col.at(row), node_word(fid, pos), "function node id");
            let raw = u32::try_from(u64::from(name_col.at(row))).expect("text id fits u32");
            let got = &file.fact_words[TextId::from(raw)];
            assert_eq!(got, expected_text.as_bytes(), "function spelling");
        }

        let span = ByteSpan {
            start: Offset::from(8_u32),
            end: Offset::from(9_u32),
        };
        let span_word = CellsService.to_bits(Value::Span(span));
        self.check_slot(&diag, 1_usize, &[(6_u32, 0_u32, span_word)]);
        self.check_slot(&tag, 3_usize, &[(0_u32, 2_u32, node_word(fid, 3_u32))]);
        release_slots(self.store, [tag, diag, func]);
    }

    /// Checks whole, source-keyed, target-keyed, and fallback `TokenLink` fills in independent stores.
    fn verify_token_link_modes<F>(&mut self, file: &mut NumberedFile<'_, PointLog, F>)
    where
        F: FactSource<Instruments = PointLog> + ?Sized,
    {
        let (fid, pivot) = (self.request.file, node_word(self.request.file, 2_u32));
        let asked = FactAnswer::Answered(FillExtent::Asked);
        let whole_ans = FactAnswer::Answered(FillExtent::Whole);
        let key_of = |col: u32, key: CellWord| Demand::Key {
            column: ColumnNumber::from(col),
            key,
        };

        let whole = self.fill_link(file, &Demand::Exists, &asked);
        let src = self.fill_link(file, &key_of(0_u32, pivot), &asked);
        let dst = self.fill_link(file, &key_of(1_u32, pivot), &asked);
        let fallback = self.fill_link(file, &key_of(2_u32, CellWord::from(1_u64)), &whole_ans);

        let (n1, n3) = (node_word(fid, 1_u32), node_word(fid, 3_u32));
        self.check_slot(&whole, 2_usize, &[(0_u32, 0_u32, n1), (1_u32, 1_u32, n3)]);
        self.check_slot(&src, 1_usize, &[(0_u32, 0_u32, pivot), (1_u32, 0_u32, n3)]);
        self.check_slot(&dst, 1_usize, &[(0_u32, 0_u32, n1)]);
        self.check_slot(&fallback, 2_usize, &[]);
        release_slots(self.store, [fallback, dst, src, whole]);
    }
}

impl<T> NumberedConsumer for OrderedRowVerifier<'_, T>
where
    T: Tables,
{
    type Instruments = PointLog;
    fn consume<'file, F>(
        &mut self,
        mut file: NumberedFile<'file, PointLog, F>,
        _symbols: &mut Symbols,
    ) where
        F: FactSource<Instruments = PointLog> + ?Sized + 'file,
    {
        assert_eq!(
            file.facts.fills_are_complete(),
            FillCompleteness::Complete,
            "clean syntax-complete file must report FillCompleteness::Complete"
        );
        assert!(
            self.kit
                .outcomes(point_literal(b"language.fill"))
                .is_empty(),
            "fills_are_complete must never eagerly trigger relation fills"
        );
        self.verify_primary_relations(&mut file);
        self.verify_token_link_modes(&mut file);
        self.verified = true;
    }
}

/// No-op consumer for refusal visits that must never invoke `consume`.
struct NeverConsume;
impl NumberedConsumer for NeverConsume {
    type Instruments = PointLog;
    fn consume<'file, F>(&mut self, _: NumberedFile<'file, PointLog, F>, _: &mut Symbols)
    where
        F: FactSource<Instruments = PointLog> + ?Sized + 'file,
    {
        panic!("refused walk must not invoke consumer");
    }
}

/// Consumer asserting partial evidence on both catalog and named fills.
struct PartialCheck<'s, T>
where
    T: Tables,
{
    /// Pooled worker store.
    store: &'s mut T,
    /// Prepared shapes `(Function, fixture_tag)`.
    shapes: [&'s T::Prepared; 2],
    /// Whether partial evidence was observed.
    saw_partial: bool,
}

impl<T> NumberedConsumer for PartialCheck<'_, T>
where
    T: Tables,
{
    type Instruments = PointLog;
    fn consume<'file, F>(
        &mut self,
        mut file: NumberedFile<'file, PointLog, F>,
        _symbols: &mut Symbols,
    ) where
        F: FactSource<Instruments = PointLog> + ?Sized + 'file,
    {
        let complete = file.facts.fills_are_complete();
        assert_eq!(complete, FillCompleteness::Incomplete, "marks incomplete");
        let mut writer = self.store.write_filled(self.shapes[0_usize]);
        let ans = file.facts.fill(
            Relation::Function,
            &Demand::Exists,
            file.fact_words,
            &mut writer,
        );
        match ans {
            FactAnswer::Partial(partial) => {
                assert_eq!(partial.cause.as_ref(), "incomplete function scan", "cause");
                assert_eq!(partial.missing, Missing::Any, "partial missing");
            }
            FactAnswer::Answered(_) | FactAnswer::Refused(_) => {
                panic!("expected FactAnswer::Partial, got {ans:?}");
            }
        }
        let slot = self.store.filled(writer).expect("partial fill validates");
        let tbl = self.store.bound(&slot);
        let rows = self.store.read(&tbl).rows();
        assert_eq!(rows, RowCount::from(2_usize), "partial rows kept");
        self.store.release(tbl);

        let partial = FileRows::Partial(ToolMessage::from("partial tag".to_owned()));
        let tag_slot = fill_named_tag(self.store, self.shapes[1_usize], &mut file, partial);
        release_slots(self.store, [tag_slot]);
        self.saw_partial = true;
    }
}

#[test]
fn numbered_adapter_matches_local_expected_rows() {
    let kit = PointLog::default();
    let numbered = NumberedWalk::try_from((
        FixtureWalk::factory(kit.clone(), ryo_symbols::factory::new(kit.clone())),
        ryo_symbols::factory::new(kit.clone()),
        || SymbolTableService,
        kit.clone(),
    ))
    .expect("fixture");
    let (mut reader, mut store) = (numbered.open_typed(), open_worker(Off));

    let fn_shape = store.prepare(&catalog_shape(Relation::Function));
    let link_shape = store.prepare(&catalog_shape(Relation::TokenLink));
    let diag_shape = store.prepare(&catalog_shape(Relation::SyntaxError));
    let tag = fixture_tag();
    let tag_shape = store.prepare(&named_shape(tag));

    let req = simple_request("ordered.fx", 7_u32, b"one two ! three");
    let mut verifier = OrderedRowVerifier {
        store: &mut store,
        shapes: [&fn_shape, &link_shape, &diag_shape, &tag_shape],
        request: req,
        kit: &kit,
        verified: false,
    };
    visit_walk(&kit, &mut reader, req, &mut verifier).expect("visit ok");
    assert!(verifier.verified, "consumer verified all ordered rows");
}

#[test]
fn walk_refusals_and_partial_fills() {
    let kit = PointLog::default();
    let req = simple_request("bad.fx", 1_u32, b"one ? two");

    for (error, label) in [
        (WalkError::Library, "library propagates intact"),
        (WalkError::Unsupported, "unsupported stays Unsupported"),
    ] {
        let walk = NumberedWalk::try_from((
            FixtureWalk::refusing(error, kit.clone(), ryo_symbols::factory::new(kit.clone())),
            ryo_symbols::factory::new(kit.clone()),
            || SymbolTableService,
            kit.clone(),
        ))
        .expect("refusing walk links");
        let mut reader = walk.open_typed();
        let res = visit_walk(&kit, &mut reader, req, &mut NeverConsume);
        assert_eq!(res, Err(error), "{label}");
    }
    let want = vec![outcome_literal(b"library"), outcome_literal(b"unsupported")];
    let got = kit.outcomes(point_literal(b"language.walk"));
    assert_eq!(got, want, "walk outcomes distinguish failure modes");

    let partial = NumberedWalk::try_from((
        FixtureWalk::factory(kit.clone(), ryo_symbols::factory::new(kit.clone())),
        ryo_symbols::factory::new(kit.clone()),
        || SymbolTableService,
        kit.clone(),
    ))
    .expect("partial");
    let mut store = open_worker(Off);
    let fn_shape = store.prepare(&catalog_shape(Relation::Function));
    let tag = fixture_tag();
    let tag_shape = store.prepare(&named_shape(tag));
    let mut reader = partial.open_typed();
    let mut check = PartialCheck {
        store: &mut store,
        shapes: [&fn_shape, &tag_shape],
        saw_partial: false,
    };
    visit_walk(&kit, &mut reader, req, &mut check).expect("partial ok");
    assert!(check.saw_partial, "partial consumer executed");
}

/// Observe the actual interning path selected by an external registrar.
#[derive(Clone)]
struct RecordingTable(Arc<AtomicUsize>);

impl SymbolTable for RecordingTable {
    fn clear_symbols(&self, symbols: &mut Symbols) {
        SymbolTableService.clear_symbols(symbols);
    }

    fn intern_derived(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        text: NameText<'_>,
    ) -> Symbol {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        SymbolTableService.intern_derived(symbols, source, text)
    }

    fn place_of(&self, name: Name, places: &[NamePlace], across: &Symbols) -> PlaceLookup {
        SymbolTableService.place_of(name, places, across)
    }

    fn text_of<'a>(
        &self,
        symbols: &'a Symbols,
        source: ByteSlice<'a>,
        symbol: Symbol,
    ) -> SymbolText<'a> {
        SymbolTableService.text_of(symbols, source, symbol)
    }

    fn vocabulary_symbol(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        number: KindBits,
        text: NameText<'_>,
    ) -> Symbol {
        SymbolTableService.vocabulary_symbol(symbols, source, number, text)
    }
}

struct TokenBatch(Vec<Symbol>);

impl NumberedConsumer for TokenBatch {
    type Instruments = PointLog;

    fn consume<'file, F>(&mut self, file: NumberedFile<'file, PointLog, F>, _: &mut Symbols)
    where
        F: FactSource<Instruments = PointLog> + ?Sized + 'file,
    {
        self.0.extend_from_slice(file.words);
    }
}

fn check_registered_table(table: impl SymbolTable + Clone + Send + Sync + 'static) {
    let kit = PointLog::default();
    let registrar = ryo_language::OrdinaryRegistration(table);
    let numbered = NumberedWalk::try_from((
        FixtureWalk::factory(kit.clone(), ryo_symbols::factory::new(kit.clone())),
        ryo_symbols::factory::new(kit.clone()),
        || ryo_language::LanguageRegistration::<PointLog>::symbol_table(&registrar),
        kit.clone(),
    ))
    .expect("fixture");
    let mut reader = numbered.open_typed();
    let mut tree = FileTreeFactory::new(kit).empty();
    for ordinal in [1_u32, 2] {
        let mut batch = TokenBatch(Vec::new());
        reader
            .visit(
                VisitRequest {
                    request: simple_request("words.fx", ordinal, b"one two one"),
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Unwanted,
                    words: WordRequest::Wanted,
                },
                &mut tree,
                &mut Symbols::default(),
                &mut batch,
            )
            .expect("typed visit");
        assert_eq!(
            batch.0,
            [
                NO_SYMBOL,
                Symbol::from(0_u32),
                Symbol::from(1_u32),
                Symbol::from(0_u32)
            ]
        );
    }
}

#[test]
fn typed_reader_uses_the_registered_symbol_table_across_files() {
    check_registered_table(SymbolTableService);
    let calls = Arc::new(AtomicUsize::new(0));
    check_registered_table(RecordingTable(Arc::clone(&calls)));
    assert_eq!(calls.load(Ordering::SeqCst), 6);
}
