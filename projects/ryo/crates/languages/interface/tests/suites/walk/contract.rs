//! Numbered walk adapter, whole/keyed/named fills, and walk refusal contract tests (`tests.tsv:60`).
use crate::author_fixture;
use crate::recorder::PointLog;
use crate::recording_table::RecordingTable;
use crate::subject::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use crate::subject::author::concepts::symbol_table::types::Symbols;
use crate::subject::author::types::{ByteSlice, SourcePath, ToolMessage};
use crate::subject::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use crate::subject::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, TypedReaderServicePort as TypedReader,
};
use crate::subject::connection::concepts::typed_reader::types::NumberedFile;
use crate::subject::connection::errors::WalkError;
use crate::subject::connection::types::{
    FactAnswer, FieldRequest, FileRows, FillCompleteness, FillExtent, LanguageNaming, NamedRequest,
    NoteRequest, VisitRequest, WalkRequest, WordRequest,
};
use crate::subject::walk::concepts::numbered::interface::NumberedServicePort as _;
use crate::visit_fixture::Bound;
use crate::walk_fixture::FixtureWalk;
use crate::{store_table, walk_fixture};
use instrumentation::{Off, outcome_literal};
use ryo_language::connection::concepts::facts::interface::CatalogFillServicePort as _;
use ryo_language::connection::concepts::facts::interface::NamedFillServicePort as _;
use ryo_language::connection::concepts::typed_reader::interface::ConsumeServicePort;
use ryo_language::walk::concepts::numbered::interface::RegistrarServicePort;
use ryo_operators::prepare::types::Demand;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::{FileId, Value};
use ryo_relations::row_writer::types::Missing;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::lookup::types::TextId;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::{ByteSpan, CellWord, Offset, Position, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Encodes `(file, pos)` as a table `CellWord`.
fn node_word(file: FileId, pos: u32) -> CellWord {
    CellWord::from(u64::from(
        crate::visit_fixture::cells().node_id(file, Position::from(pos)),
    ))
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

/// Runs one typed reader visit with reusable file storage and fresh symbols.
fn visit_walk<R, C>(reader: &mut R, req: WalkRequest<'_>, consumer: &mut C) -> Result<(), WalkError>
where
    R: TypedReader,
    C: NumberedConsumer,
{
    let mut syms = Symbols::default();
    crate::visit_fixture::visit(
        reader,
        VisitRequest {
            request: req,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        },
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
    file: &mut NumberedFile<'_>,
    facts: &mut F,
    expected: FileRows,
) -> T::Validated
where
    T: Tables,
    F: FactSource,
{
    let mut writer = store.write_filled(shape);
    let named_req = NamedRequest {
        relations: &[walk_fixture::fixture_tag()],
        words: file.named_words,
    };
    let replies = F::Named::from((&mut *facts, &mut [&mut writer][..])).named(named_req);
    assert_eq!(replies, vec![Ok(expected)], "named reply");
    writer.filled().expect("valid tag fill")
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
        file: &mut NumberedFile<'_>,
        facts: &mut F,
        relation: Relation,
        shape_idx: usize,
        demand: &Demand,
        expected: &FactAnswer,
    ) -> T::Validated
    where
        F: FactSource,
    {
        let mut writer = self.store.write_filled(self.shapes[shape_idx]);
        let ans = F::Fill::from((&mut *facts, &mut writer)).fill(relation, demand, file.fact_words);
        assert_eq!(&ans, expected, "fill answer for {relation:?}");
        writer.filled().expect("validated fill")
    }

    /// Fills `TokenLink` with `demand`, asserts `expected`, and returns the validated slot.
    fn fill_link<F>(
        &mut self,
        file: &mut NumberedFile<'_>,
        facts: &mut F,
        demand: &Demand,
        expected: &FactAnswer,
    ) -> T::Validated
    where
        F: FactSource,
    {
        self.fill_slot(file, facts, Relation::TokenLink, 1_usize, demand, expected)
    }

    /// Asserts row count and selected `(column, row, expected_word)` cells on a raw validated slot.
    fn check_slot(&self, slot: &T::Validated, rows: usize, cells: &[(u32, u32, CellWord)]) {
        let view = self.store.raw(slot);
        assert_eq!(view.rows(), RowCount::from(rows), "expected {rows} rows");
        for &(col, row, expected) in cells {
            let got = view.column(col.into()).at(RowNumber::from(row));
            assert_eq!(got, expected, "cell ({col}, {row}) mismatch");
        }
    }

    /// Checks `Function`, `SyntaxError`, and `fixture_tag` rows through borrowed raw column cursors.
    fn verify_primary_relations<F>(&mut self, file: &mut NumberedFile<'_>, facts: &mut F)
    where
        F: FactSource,
    {
        let fid = self.request.file;
        let asked = FactAnswer::Answered(FillExtent::Asked);
        let func = self.fill_slot(
            file,
            facts,
            Relation::Function,
            0_usize,
            &Demand::Exists,
            &asked,
        );
        let diag = self.fill_slot(
            file,
            facts,
            Relation::SyntaxError,
            2_usize,
            &Demand::Exists,
            &asked,
        );
        let tag = fill_named_tag(
            self.store,
            self.shapes[3_usize],
            file,
            facts,
            FileRows::Complete,
        );

        let view = self.store.raw(&func);
        assert_eq!(view.rows(), RowCount::from(3_usize), "3 function rows");
        let id_col = view.column(0_u32.into());
        let name_col = view.column(1_u32.into());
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
        let span_word = crate::visit_fixture::cells().to_bits(Value::Span(span));
        self.check_slot(&diag, 1_usize, &[(6_u32, 0_u32, span_word)]);
        self.check_slot(&tag, 3_usize, &[(0_u32, 2_u32, node_word(fid, 3_u32))]);
        release_slots(self.store, [tag, diag, func]);
    }

    /// Checks whole, source-keyed, target-keyed, and fallback `TokenLink` fills in independent stores.
    fn verify_token_link_modes<F>(&mut self, file: &mut NumberedFile<'_>, facts: &mut F)
    where
        F: FactSource,
    {
        let (fid, pivot) = (self.request.file, node_word(self.request.file, 2_u32));
        let asked = FactAnswer::Answered(FillExtent::Asked);
        let whole_ans = FactAnswer::Answered(FillExtent::Whole);
        let key_of = |col: u32, key: CellWord| Demand::Key {
            column: col.into(),
            key,
        };

        let whole = self.fill_link(file, facts, &Demand::Exists, &asked);
        let src = self.fill_link(file, facts, &key_of(0_u32, pivot), &asked);
        let dst = self.fill_link(file, facts, &key_of(1_u32, pivot), &asked);
        let fallback = self.fill_link(
            file,
            facts,
            &key_of(2_u32, CellWord::from(1_u64)),
            &whole_ans,
        );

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
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        Self: 'a,
        F: FactSource + 'a;
}
impl<T: Tables, F: FactSource> ConsumeServicePort for Bound<'_, OrderedRowVerifier<'_, T>, F> {
    fn consume(self, mut file: NumberedFile<'_>, _symbols: &mut Symbols) {
        let Bound(receiver, facts) = self;
        assert_eq!(
            facts.fills_are_complete(),
            FillCompleteness::Complete,
            "clean syntax-complete file must report FillCompleteness::Complete"
        );
        assert!(
            receiver
                .kit
                .outcomes(instrumentation::point_literal(b"language.fill"))
                .is_empty(),
            "fills_are_complete must never eagerly trigger relation fills"
        );
        receiver.verify_primary_relations(&mut file, facts);
        receiver.verify_token_link_modes(&mut file, facts);
        receiver.verified = true;
    }
}

/// No-op consumer for refusal visits that must never invoke `consume`.
struct NeverConsume;
impl NumberedConsumer for NeverConsume {
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        Self: 'a,
        F: FactSource + 'a;
}
impl<F: FactSource> ConsumeServicePort for Bound<'_, NeverConsume, F> {
    fn consume(self, _: NumberedFile<'_>, _: &mut Symbols) {
        let Bound(_, _) = self;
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
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        Self: 'a,
        F: FactSource + 'a;
}
impl<T: Tables, F: FactSource> ConsumeServicePort for Bound<'_, PartialCheck<'_, T>, F> {
    fn consume(self, mut file: NumberedFile<'_>, _symbols: &mut Symbols) {
        let Bound(receiver, facts) = self;
        let complete = facts.fills_are_complete();
        assert_eq!(complete, FillCompleteness::Incomplete, "marks incomplete");
        let mut writer = receiver.store.write_filled(receiver.shapes[0_usize]);
        let ans = F::Fill::from((&mut *facts, &mut writer)).fill(
            Relation::Function,
            &Demand::Exists,
            file.fact_words,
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
        let slot = writer.filled().expect("partial fill validates");
        let tbl = receiver.store.bound(&slot);
        let rows = receiver.store.read(&tbl).rows();
        assert_eq!(rows, RowCount::from(2_usize), "partial rows kept");
        receiver.store.release(tbl);

        let partial = FileRows::Partial(ToolMessage::from("partial tag".to_owned()));
        let tag_slot = fill_named_tag(
            receiver.store,
            receiver.shapes[1_usize],
            &mut file,
            facts,
            partial,
        );
        release_slots(receiver.store, [tag_slot]);
        receiver.saw_partial = true;
    }
}

#[test]
fn numbered_adapter_matches_local_expected_rows() {
    let kit = PointLog::default();
    let numbered = crate::numbering::new(
        FixtureWalk::factory(kit.clone(), crate::fixture_symbols::new(kit.clone())),
        crate::fixture_symbols::new(kit.clone()),
        || ryo_language::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        kit.clone(),
        crate::fixture_trees::new(kit.clone()),
        crate::visit_fixture::cells(),
    )
    .expect("fixture");
    let (mut reader, mut store) = (numbered.open_typed(), store_table::open_worker(Off));

    let fn_shape = store.prepare(&crate::catalog_shape(Relation::Function));
    let link_shape = store.prepare(&crate::catalog_shape(Relation::TokenLink));
    let diag_shape = store.prepare(&crate::catalog_shape(Relation::SyntaxError));
    let tag = walk_fixture::fixture_tag();
    let tag_shape = store.prepare(&walk_fixture::named_shape(tag));

    let req = simple_request("ordered.fx", 7_u32, b"one two ! three");
    let mut verifier = OrderedRowVerifier {
        store: &mut store,
        shapes: [&fn_shape, &link_shape, &diag_shape, &tag_shape],
        request: req,
        kit: &kit,
        verified: false,
    };
    visit_walk(&mut reader, req, &mut verifier).expect("visit ok");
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
        let walk = crate::numbering::new(
            FixtureWalk::refusing(error, kit.clone(), crate::fixture_symbols::new(kit.clone())),
            crate::fixture_symbols::new(kit.clone()),
            || {
                ryo_language::author::concepts::token_words::factory::new(
                    author_fixture::table(),
                    Off,
                )
            },
            kit.clone(),
            crate::fixture_trees::new(kit.clone()),
            crate::visit_fixture::cells(),
        )
        .expect("refusing walk links");
        let mut reader = walk.open_typed();
        let res = visit_walk(&mut reader, req, &mut NeverConsume);
        assert_eq!(res, Err(error), "{label}");
    }
    let want = vec![outcome_literal(b"library"), outcome_literal(b"unsupported")];
    let got = kit.outcomes(instrumentation::point_literal(b"language.walk"));
    assert_eq!(got, want, "walk outcomes distinguish failure modes");

    let partial = crate::numbering::new(
        FixtureWalk::factory(kit.clone(), crate::fixture_symbols::new(kit.clone())),
        crate::fixture_symbols::new(kit.clone()),
        || ryo_language::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        kit.clone(),
        crate::fixture_trees::new(kit.clone()),
        crate::visit_fixture::cells(),
    )
    .expect("partial");
    let mut store = store_table::open_worker(Off);
    let fn_shape = store.prepare(&crate::catalog_shape(Relation::Function));
    let tag = walk_fixture::fixture_tag();
    let tag_shape = store.prepare(&walk_fixture::named_shape(tag));
    let mut reader = partial.open_typed();
    let mut check = PartialCheck {
        store: &mut store,
        shapes: [&fn_shape, &tag_shape],
        saw_partial: false,
    };
    visit_walk(&mut reader, req, &mut check).expect("partial ok");
    assert!(check.saw_partial, "partial consumer executed");
}

struct TokenBatch(Vec<Symbol>);

impl NumberedConsumer for TokenBatch {
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        Self: 'a,
        F: FactSource + 'a;
}
impl<F: FactSource> ConsumeServicePort for Bound<'_, TokenBatch, F> {
    fn consume(self, file: NumberedFile<'_>, _: &mut Symbols) {
        let Bound(receiver, _) = self;
        receiver.0.extend_from_slice(file.words);
    }
}

fn check_registered_table(table: impl SymbolTable + Clone + Send + Sync + 'static) {
    let kit = PointLog::default();
    let registrar = ryo_language::walk::concepts::registrar::factory::new(
        ryo_language::author::concepts::token_words::factory::new(table, Off),
        crate::fixture_trees::new(Off),
        kit.clone(),
    );
    let numbered = crate::numbering::new(
        FixtureWalk::factory(kit.clone(), crate::fixture_symbols::new(kit.clone())),
        crate::fixture_symbols::new(kit.clone()),
        || RegistrarServicePort::symbol_table(&registrar),
        kit.clone(),
        crate::fixture_trees::new(kit.clone()),
        crate::visit_fixture::cells(),
    )
    .expect("fixture");
    let mut reader = numbered.open_typed();
    for ordinal in [1_u32, 2] {
        let mut batch = TokenBatch(Vec::new());
        crate::visit_fixture::visit(
            &mut reader,
            VisitRequest {
                request: simple_request("words.fx", ordinal, b"one two one"),
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                words: WordRequest::Wanted,
            },
            &mut Symbols::default(),
            &mut batch,
        )
        .expect("typed visit");
        assert_eq!(
            batch.0,
            [
                Symbol::NO_SYMBOL,
                Symbol::from(0_u32),
                Symbol::from(1_u32),
                Symbol::from(0_u32)
            ]
        );
    }
}

#[test]
fn typed_reader_uses_the_registered_symbol_table_across_files() {
    check_registered_table(author_fixture::table());
    let calls = Arc::new(AtomicUsize::new(0));
    check_registered_table(RecordingTable(Arc::clone(&calls)));
    assert_eq!(calls.load(Ordering::SeqCst), 6);
}
