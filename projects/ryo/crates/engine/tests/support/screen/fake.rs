//! `ScreenFileServicePort` double backed by a real `TreeReadServicePort` and pooled local fake tables, plus `ScreenServicePort` factory.
use crate::fake_store::{CrossingCounter, NoCount, Store, TestTable};
use crate::graph;
use crate::subject::screen;
use crate::subject::screen::concepts::{
    clause_binding, clauses, compact, compile, cost, exact, fact_words, probe, roots, witness_run,
    word_patterns,
};
use crate::subject::screen::interface::{ScreenFileServicePort, ScreenServicePort};
use crate::subject::screen::types::ScreenScratch;
use crate::subject::screen::types::ScreenText;
use crate::subject::screen::types::{
    Availability, Completeness, DomainDemand, Facts, Numbering, Offered, ParseRecovery,
    PositionWords, ProjectionCoverage, RelationOffer, RowsKnown, ScreenLanguage, ScreenWord,
};
use crate::workers;
use instrumentation::{Instruments, Off};
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort as IdentifierTest;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::catalog::types::{Expansions, Relation};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, Count, NameText, Offset, RowCount, RowNumber};

use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::Presence;
use ryo_tree::tree_read::types::{FieldCode, FileColumns, KindBits, KindsPresent};
use ryo_tree::trees::interface::TreesServicePort as _;
use std::borrow::Cow;
use std::cell::Cell;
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

/// Builds a real `ScreenServicePort` wired to `instruments`.
pub(crate) fn screen_service<I>(instruments: I) -> impl ScreenServicePort
where
    I: Instruments,
{
    screen_with(instruments.clone(), workers::dictionaries(instruments))
}
/// Screen with the selected dictionary worker.
pub(crate) fn screen_with<I, D>(instruments: I, dictionaries: D) -> impl ScreenServicePort
where
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    let kit = instruments;
    let exact = exact::factory::new(graph::relations(Off), graph::operators(Off), kit.clone());
    screen::factory::new(
        cost::factory::new(compact::factory::new(kit.clone()), Count::from, kit.clone()),
        clause_binding::factory::new(dictionaries, kit.clone()),
        clauses::factory::new(kit.clone()),
        witness_run::factory::new(
            probe::factory::new(kit.clone()),
            fact_words::factory::new(
                word_patterns::factory::new(graph::compare(Off), kit.clone()),
                kit.clone(),
            ),
            kit.clone(),
        ),
        compile::factory::new(
            word_patterns::factory::new(graph::compare(Off), kit.clone()),
            exact,
            ryo_relations::description::factory::new(Off),
            kit.clone(),
        ),
        roots::factory::new(kit.clone()),
        kit,
    )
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
        word_columns: &[],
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
    let mut tree = crate::fake_store::trees(Off).empty();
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

/// Real `ScreenFileServicePort` double backed by `TreeReadServicePort`, `Dictionary`, and pooled local fake tables.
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
    pub text_probes: Cell<usize>,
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
        let shape = crate::program_factory::catalog_shape(Relation::Function);
        let prepared = store.prepare(&shape);
        let writer = store.write(&prepared, RowCount::from(0_usize));
        let empty_table = { writer.finish() };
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
            text_probes: Cell::new(0_usize),
        }
    }

    /// Populates `relation` with `rows` as a filled language table inside the local store.
    pub(crate) fn set_fact_rows<R>(&mut self, relation: Relation, rows: &[R])
    where
        R: AsRef<[CellWord]>,
    {
        let shape = crate::program_factory::catalog_shape(relation);
        let width = Shape::as_ref(&shape).len();
        let prepared = self.store.prepare(&shape);
        let mut filler = self.store.write_filled(&prepared);
        for col_idx in 0_usize..width {
            let mut col = filler.take();
            col.0.reserve(rows.len());
            for row in rows {
                col.0.push(row.as_ref()[col_idx]);
            }
            TableFillServicePort::column(&mut filler, col);
        }
        let validated = FillWriterServicePort::filled(filler).expect("valid fact fill");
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

impl<D: InternServicePort<Instruments = Off>, T: TreeReadServicePort, C> ScreenFileServicePort
    for FakeScreenFile<D, T, C>
where
    C: CrossingCounter,
{
    type Reader<'r>
        = <Store<C> as WorkerTablesServicePort>::Reader<'r>
    where
        Self: 'r;

    fn tree(&self) -> &FileColumns {
        self.tree.as_ref()
    }
    fn intersects(&self, kinds: &KindsPresent) -> Presence {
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
    fn word_column(
        &self,
        relation: Relation,
        column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>> {
        let reader = match self.facts(relation) {
            Facts::Unknown => return Facts::Unknown,
            Facts::Rows(reader) => reader,
        };
        let rows = usize::from(reader.rows());
        if usize::try_from(u32::from(column)).unwrap_or(usize::MAX) >= usize::from(reader.width())
            || reader.kind(column) != CellKind::Symbol
        {
            return Facts::Unknown;
        }
        let cursor = reader.into_column(column);
        Facts::Rows((0..rows).map(move |idx| {
            let Ok(index) = u32::try_from(idx) else {
                return ScreenWord::Unknown;
            };
            let row = RowNumber::from(index);
            let Ok(raw) = u32::try_from(u64::from(cursor.at(row))) else {
                return ScreenWord::Unknown;
            };
            ScreenWord::Known(TextId::from(raw))
        }))
    }
    fn word_text(&self, word: TextId) -> ScreenText<'_> {
        self.text_probes.set(self.text_probes.get() + 1_usize);
        ScreenText::Direct(self.dictionaries.text(&self.dict, word).into())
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
    let dictionaries = workers::dictionaries(Off);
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

/// Open a file on the selected worker and the caller's reusable state.
pub(crate) fn session<'a, S, F>(
    owner: &'a S,
    file: &'a F,
    buffers: &'a mut ScreenScratch,
) -> S::Session<'a, F>
where
    S: ScreenServicePort,
    F: ScreenFileServicePort,
{
    S::Session::from((owner, file, buffers))
}

/// Bind an identifier classifier to the selected screening owner before preparing screens.
pub(crate) fn preparation<'a, S, W>(owner: &'a S, classifier: &'a W) -> S::Preparation<'a, W>
where
    S: ScreenServicePort,
    W: IdentifierTest,
{
    S::Preparation::from((owner, classifier))
}
