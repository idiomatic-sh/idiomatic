//! `ScreenFile` double backed by a real `TreeReadServicePort` and pooled local fake tables, plus `ScreenService` factory.

use crate::fake_store::{CrossingCounter, NoCount, Store, TestTable};
use crate::subject::{
    Availability, ClausesService, Completeness, DomainDemand, ExactService, Facts, Numbering,
    Offered, ParseRecovery, PositionWords, Presence, PriceService, ProjectionCoverage,
    RelationOffer, RowsKnown, ScreenEnv, ScreenFile, ScreenLanguage, ScreenParts, ScreenService,
    ScreenWord, WitnessRunService, WordMatch, WordScan,
};
use instrumentation::{Instruments, Off};
use ryo_language::{ByteSlice, IdentifierTest, LanguageNumber, SourcePath, SourceWords, WordForm};
use ryo_operators::{CompareService, FrontierPlace, OperatorCatalogService};
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::{
    CatalogService, DescriptionService,
    catalog::types::{Expansions, Relation},
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;

use ryo_symbols::lookup::types::TextBytes;
use ryo_symbols::lookup::types::TextId;
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _,
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::ColumnNumber,
        types::{CellKind, CellWord, Count, NameText, Offset, RowCount, RowNumber},
    },
    table_columns::interface::TableColumnsServicePort as _,
    table_fill::interface::TableFillServicePort as _,
    tables::{interface::TablesServicePort as _, types::WorkerShare},
    worker_tables::interface::WorkerTablesServicePort as _,
};
use ryo_tree::{
    tree_events::interface::TreeEventsServicePort as _,
    tree_read::types::{FieldCode, KindBits},
};
use ryo_tree::{
    tree_read::interface::TreeReadServicePort, trees::interface::TreesServicePort as _,
};
use std::borrow::Cow;
use std::collections::HashMap;

/// Static ASCII identifier classifier for `SourceWords::Declared` in screen tests.
pub(crate) struct DemoIdentifiers;

impl IdentifierTest for DemoIdentifiers {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (word, slot) in texts.iter().zip(out.iter_mut()) {
            let text: &str = (*word).into();
            let valid = !text.is_empty()
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
            *slot = if valid {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}

/// Shared static identifier classifier instance.
pub(crate) static DEMO_IDENTIFIERS: DemoIdentifiers = DemoIdentifiers;

/// Concrete `ScreenEnv` wired to `I`.
pub(crate) struct RecordedScreenEnv<I, D>(std::marker::PhantomData<(I, D)>);

impl<I, D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>> ScreenEnv
    for RecordedScreenEnv<I, D>
where
    I: Instruments + Clone,
{
    type Dictionaries = D;
    type Price = PriceService<I>;
    type Clauses = ClausesService<I>;
    type WitnessRun = WitnessRunService<I>;
    type Compare = CompareService<Off>;
    type Exact = ExactService<CatalogService, OperatorCatalogService<Off>, I>;
    type Description = DescriptionService;
    type Instruments = I;
}

/// Builds a real `ScreenService` wired to `instruments`.
pub(crate) fn screen_service<I>(
    instruments: I,
) -> ScreenService<
    RecordedScreenEnv<I, impl ryo_symbols::intern::interface::InternServicePort<Instruments = I>>,
>
where
    I: Instruments,
{
    screen_with(instruments.clone(), ryo_symbols::factory::new(instruments))
}
/// Screen with the selected dictionary worker.
pub(crate) fn screen_with<I, D>(
    instruments: I,
    dictionaries: D,
) -> ScreenService<RecordedScreenEnv<I, D>>
where
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    ScreenService::new(ScreenParts {
        dictionaries,
        price: PriceService::new(instruments.clone()),
        clauses: ClausesService::new(instruments.clone()),
        witness_run: WitnessRunService::new(instruments.clone()),
        compare: CompareService::new(ryo_operators::FunctionItems::all(), Off),
        exact: ExactService::new(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            instruments.clone(),
        ),
        description: DescriptionService,
        instruments,
    })
}

/// Returns the 4 standard demo grammar kind names as `NameText`.
pub(crate) fn demo_kinds() -> [NameText<'static>; 4] {
    [
        NameText::from("blank"),
        NameText::from("root"),
        NameText::from("function"),
        NameText::from("call"),
    ]
}

/// Returns the 2 standard demo field names as `NameText`.
pub(crate) fn demo_fields() -> [NameText<'static>; 2] {
    [NameText::from(""), NameText::from("name")]
}

/// Builds a `ScreenLanguage` descriptor over `kinds`, `fields`, and `relations`.
pub(crate) fn screen_language<'a>(
    language: u32,
    kinds: &'a [NameText<'static>],
    fields: &'a [NameText<'static>],
    relations: &'a [RelationOffer],
) -> ScreenLanguage<'a> {
    ScreenLanguage {
        language: LanguageNumber::from(language),
        kinds,
        fields,
        words: SourceWords::Declared {
            identifier: |texts, out| DEMO_IDENTIFIERS.classify(texts, out),
            columns: &[],
        },
        relations,
    }
}

/// Builds an available, numbered `RelationOffer` for `relation`.
pub(crate) fn available_offer(relation: Relation) -> RelationOffer {
    RelationOffer {
        relation,
        offered: Offered {
            numbered: Numbering::Numbered,
            expands: Expansions::Excluded,
            available: Availability::Available,
            absent: Presence::Present,
        },
    }
}

/// Builds a real `TreeReadServicePort` with one root node and token children `(kind, field, start, end)`.
pub(crate) fn build_tree(
    root_kind: u16,
    source_len: u32,
    tokens: &[(u16, Option<u16>, u32, u32)],
) -> impl TreeReadServicePort + use<> {
    let mut tree = ryo_tree::factory::new(
        Off,
        ryo_table::table::interface::TableServicePort::row_lookup(ryo_table::factory::new(
            Off,
            ryo_table::row_lookup::types::IndexSpare::default(),
        )),
    )
    .empty();
    {
        let writer = tree.writer(Count::from(4_usize));
        writer.enter_node(
            KindBits::from(root_kind),
            FieldCode::NO_FIELD,
            Offset::from(0_u32),
        );
        for &(kind, field, start, end) in tokens {
            let code = field.map_or(FieldCode::NO_FIELD, FieldCode::from);
            writer.token(
                KindBits::from(kind),
                code,
                Offset::from(start),
                Offset::from(end),
            );
        }
        writer.leave_node(Offset::from(source_len));
        let _finished = writer.finished();
    }
    tree
}

/// Real `ScreenFile` double backed by `TreeReadServicePort`, `Dictionary`, and pooled local fake tables.
pub(crate) struct FakeScreenFile<D, T, C = NoCount>
where
    C: CrossingCounter,
{
    pub tree: T,
    pub source: Vec<u8>,
    pub path: String,
    pub parse: ParseRecovery,
    pub words: Option<Vec<TextId>>,
    pub complete: Completeness,
    pub partial: Vec<Relation>,
    pub store: Store<C>,
    pub empty_table: TestTable<C>,
    pub tables: HashMap<Relation, TestTable<C>>,
    pub rows_known: HashMap<Relation, RowsKnown>,
    pub dict: Dictionary,
    pub dictionaries: D,
    pub field_words: Cow<'static, [CellWord]>,
    pub domain_demand: DomainDemand,
    pub text_probes: std::cell::Cell<usize>,
}

impl<D, T: TreeReadServicePort> FakeScreenFile<D, T, NoCount> {
    /// Creates a complete `FakeScreenFile` with `tree`, `source`, `path`, and `dict`.
    pub(crate) fn new(
        dictionaries: D,
        tree: T,
        source: &[u8],
        path: &str,
        dict: Dictionary,
        words: Option<Vec<TextId>>,
    ) -> Self {
        Self::with_counter(dictionaries, tree, source, path, dict, words, NoCount)
    }
}

impl<D, T: TreeReadServicePort, C> FakeScreenFile<D, T, C>
where
    C: CrossingCounter,
{
    /// Creates a complete `FakeScreenFile` backed by a local store observing `counter`.
    pub(crate) fn with_counter(
        dictionaries: D,
        tree: T,
        source: &[u8],
        path: &str,
        dict: Dictionary,
        words: Option<Vec<TextId>>,
        counter: C,
    ) -> Self {
        let factory = Store::new(counter);
        let mut store = factory.worker(WorkerShare(Count::from(1_usize)));
        let shape = crate::program_builder::catalog_shape(Relation::Function);
        let prepared = store.prepare(&shape);
        let writer = store.write(&prepared, RowCount::from(0_usize));
        let empty_table = {
            use ryo_table::table_write::interface::TableWriteServicePort as _;
            writer.finish()
        };
        Self {
            tree,
            source: source.to_vec(),
            path: path.to_owned(),
            parse: ParseRecovery::Whole,
            words,
            complete: Completeness {
                kinds: ProjectionCoverage::Complete,
                fields: ProjectionCoverage::Complete,
                words: ProjectionCoverage::Complete,
            },
            partial: Vec::new(),
            store,
            empty_table,
            tables: HashMap::new(),
            rows_known: HashMap::new(),
            dict,
            dictionaries,
            field_words: Cow::Borrowed(&[]),
            domain_demand: DomainDemand::Unneeded,
            text_probes: std::cell::Cell::new(0_usize),
        }
    }

    /// Populates `relation` with `rows` as a filled language table inside the local store.
    pub(crate) fn set_fact_rows<R>(&mut self, relation: Relation, rows: &[R])
    where
        R: AsRef<[CellWord]>,
    {
        let shape = crate::program_builder::catalog_shape(relation);
        let width = ryo_table::table::schema::Shape::as_ref(&shape).len();
        let prepared = self.store.prepare(&shape);
        let mut filler = self.store.write_filled(&prepared);
        for col_idx in 0_usize..width {
            let mut col = filler.take();
            col.reserve(rows.len());
            for row in rows {
                col.push(row.as_ref()[col_idx]);
            }
            filler.column(col);
        }
        let validated = ryo_table::fill_writer::interface::FillWriterServicePort::filled(filler)
            .expect("valid fact fill");
        let table = self.store.bound(&validated);
        let _old = self.tables.insert(relation, table);
        let known = if rows.is_empty() {
            RowsKnown::NoRows
        } else {
            RowsKnown::Rows
        };
        let _prev = self.rows_known.insert(relation, known);
    }
}

impl<
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    T: TreeReadServicePort,
    C,
> ScreenFile for FakeScreenFile<D, T, C>
where
    C: CrossingCounter,
{
    type Reader<'r>
        = <Store<C> as ryo_table::worker_tables::interface::WorkerTablesServicePort>::Reader<'r>
    where
        Self: 'r;

    fn tree(&self) -> &ryo_tree::tree_read::types::FileColumns {
        self.tree.as_ref()
    }
    fn intersects(&self, kinds: &ryo_tree::tree_read::types::KindsPresent) -> Presence {
        self.tree.intersects(kinds)
    }
    fn source(&self) -> ByteSlice<'_> {
        ByteSlice::from(self.source.as_slice())
    }
    fn path(&self) -> SourcePath<'_> {
        SourcePath::from(self.path.as_str())
    }
    fn parse(&self) -> ParseRecovery {
        self.parse
    }
    fn words(&self) -> PositionWords<'_> {
        match &self.words {
            Some(list) => PositionWords::Projected(list.as_slice()),
            None => PositionWords::NotProjected,
        }
    }
    fn complete(&self) -> Completeness {
        self.complete
    }
    fn read_in_part(&self) -> Cow<'_, [Relation]> {
        Cow::Borrowed(self.partial.as_slice())
    }
    fn rows_known(&self, relation: Relation) -> RowsKnown {
        self.rows_known
            .get(&relation)
            .copied()
            .unwrap_or(RowsKnown::Unknown)
    }
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>> {
        if let Some(table) = self.tables.get(&relation) {
            Facts::Rows(self.store.read(table))
        } else if self.rows_known(relation) == RowsKnown::NoRows {
            Facts::Rows(self.store.read(&self.empty_table))
        } else {
            Facts::Unknown
        }
    }
    fn any_word(
        &self,
        relation: Relation,
        column: ColumnNumber,
        mut test: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        let Some(table) = self.tables.get(&relation) else {
            return if self.rows_known(relation) == RowsKnown::NoRows {
                WordScan::NoneMatched
            } else {
                WordScan::Unknown
            };
        };
        let reader = self.store.read(table);
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        if col_idx >= usize::from(reader.width()) || reader.kind(column) != CellKind::Symbol {
            return WordScan::Unknown;
        }
        let cursor = reader.column(column);
        for row_idx in 0_usize..usize::from(reader.rows()) {
            let row = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
            if let Ok(word_u32) = u32::try_from(u64::from(cursor.at(row)))
                && test(ScreenWord::Known(TextId::from(word_u32))) == WordMatch::Matches
            {
                return WordScan::Matched;
            }
        }
        WordScan::NoneMatched
    }
    fn test_text(
        &self,
        word: TextId,
        test: impl for<'w> FnOnce(TextBytes<'w>) -> WordMatch,
    ) -> WordMatch {
        self.text_probes.set(self.text_probes.get() + 1_usize);
        test(self.dictionaries.text(&self.dict, word))
    }
    fn field_words(&self) -> &[CellWord] {
        self.field_words.as_ref()
    }
    fn find(&self, spelling: TextBytes<'_>) -> TextLookup {
        self.dictionaries.find(&self.dict, spelling)
    }
    fn projection_domain(&self, _binding: BindingNumber, _place: FrontierPlace) -> DomainDemand {
        self.domain_demand
    }
}

/// Projects token spellings into `dict` aligned with tree positions `(root + tokens)`.
pub(crate) fn project_words(
    dict: &mut Dictionary,
    source: &[u8],
    tokens: &[(u16, Option<u16>, u32, u32)],
) -> Vec<TextId> {
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut out = Vec::with_capacity(tokens.len() + 1_usize);
    out.push(dictionaries.intern(dict, TextBytes::from(&b""[..])));
    for &(_, _, start, end) in tokens {
        let lo = usize::try_from(start).unwrap_or(0_usize);
        let hi = usize::try_from(end).unwrap_or(lo);
        let slice = source.get(lo..hi).unwrap_or(&[]);
        out.push(dictionaries.intern(dict, TextBytes::from(slice)));
    }
    out
}
