//! Check the typed visitor and its spelling policy on a real file tree.
use super::interface::ParsedFileVisitServicePort;
use super::interface::ParsedVisitServicePort;
use super::types::{NumberedVisitState, ParsedFile};
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use crate::author::concepts::symbol_table::types::{SymbolText, Symbols};
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::author::concepts::token_words::types::{TokenWordBuffer, TokenWordSpelling};
use crate::author::concepts::{symbol_table, token_words};
use crate::author::types::{ByteSlice, Bytes, SourcePath, SyntaxCompleteness};
use crate::author::types_test::fixture_terms as terms;
use crate::connection::concepts::facts;
use crate::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use crate::connection::concepts::typed_reader::interface::ConsumeServicePort;
use crate::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::types::{
    FieldRequest, FileCompleteness, FillDemand, NoteRequest, WalkRequest, WordRequest,
};
use crate::walk::concepts::numbered::service_test::SpelledWalk;
use instrumentation::{CountAmount, Off};
use ryo_relations::cells;
use ryo_relations::cells::types::FileId;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::{Count, NameText, Offset};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::tree_read::types::{FieldCode, FileColumns};
use ryo_tree::trees::interface::TreesServicePort as _;
use std::cell::Cell;

struct Sink<'a>(&'a Cell<usize>, &'a [Option<&'a str>]);

impl NumberedConsumer for Sink<'_> {
    type Session<'a, F>
        = (&'a mut Self, &'a mut F)
    where
        F: FactSource + 'a,
        Self: 'a;
}

impl<F: FactSource> ConsumeServicePort for (&mut Sink<'_>, &mut F) {
    fn consume(self, file: NumberedFile<'_>, symbols: &mut Symbols) {
        let (sink, facts) = self;
        assert_eq!(file.words.len(), sink.1.len());
        let source = ByteSlice::from(&b"one"[..]);
        for (&word, &expected) in file.words.iter().zip(sink.1) {
            if let Some(text) = expected {
                assert_ne!(word, Symbol::NO_SYMBOL);
                assert_eq!(
                    symbol_table::factory::new(terms::new(Off), Off).text_of(symbols, source, word),
                    SymbolText::Text(NameText::from(text))
                );
            } else {
                assert_eq!(word, Symbol::NO_SYMBOL);
            }
        }
        assert_eq!(file.fields.0, [NameText::from("child")]);
        let expected = FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        };
        assert_eq!(file.completeness, expected);
        assert_eq!(facts.completeness(), expected);
        assert_eq!(ByteSlice::from(file.notes), ByteSlice::from(&b""[..]));
        sink.0.set(sink.0.get() + 1);
    }
}

fn check(
    service: &mut impl ParsedVisitServicePort<SpelledWalk>,
    seen: &Cell<usize>,
    tree: &FileColumns,
) {
    let request = WalkRequest {
        source: ByteSlice::from(&b"one"[..]),
        file: FileId::from(7_u32),
        path: SourcePath::from("one.src"),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    assert_ne!(seen.get(), 1);
    service.visit(ParsedFile {
        tree,
        request,
        model: &mut (),
    });
    assert_eq!(seen.get(), 1);
    service.visit(ParsedFile {
        tree,
        request,
        model: &mut (),
    });
    assert_eq!(seen.get(), 1);
}

/// Observe spelling selection at the injected boundary while preserving its result.
struct Observe<'a, T>(&'a Cell<usize>, T);

impl<T: TokenWordsServicePort> TokenWordsServicePort for Observe<'_, T> {
    type Table = T::Table;
    fn manifest_symbols(&self) -> Self::Table {
        self.1.manifest_symbols()
    }

    fn collect_words<'s, 'out>(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        spellings: impl ExactSizeIterator<Item = TokenWordSpelling<'s>>,
        words: &'out mut TokenWordBuffer,
    ) -> &'out [Symbol] {
        self.0.set(self.0.get() + 1);
        self.1.collect_words(symbols, source, spellings, words)
    }
}

fn collector() -> impl TokenWordsServicePort {
    token_words::factory::new(symbol_table::factory::new(terms::new(Off), Off), Off)
}

#[test]
fn publishes_only_the_first_model_and_counts_both_deliveries() {
    first_delivery(&collector());
    let batches = Cell::new(0_usize);
    first_delivery(&Observe(&batches, collector()));
    assert_eq!(
        batches.get(),
        1,
        "only the first model reaches the chosen collector"
    );
}

fn first_delivery(collector: &impl TokenWordsServicePort) {
    let mut tree = crate::author::types_test::fixture_trees::new(Off).empty();
    let writer = tree.writer(Count::from(4_usize));
    writer.enter_node(
        KindBits::from(1_u16),
        FieldCode::NO_FIELD,
        Offset::from(0_u32),
    );
    writer.token(
        KindBits::from(2_u16),
        FieldCode::NO_FIELD,
        Offset::from(0_u32),
        Offset::from(3_u32),
    );
    writer.leave_node(Offset::from(3_u32));
    let finished = writer.finished().as_ref();
    let dictionaries = crate::author::types_test::fixture_symbols::new(Off);
    let base = FrozenDictionary::default();
    let mut state = NumberedVisitState {
        notes_request: NoteRequest::Wanted,
        words_request: WordRequest::Wanted,
        words: &mut TokenWordBuffer::default(),
        fact_words: &mut dictionaries.layer(&base),
        named_words: &mut dictionaries.layer(&base),
        notes: &mut Bytes::from(b"previous".to_vec()),
        symbols: &mut Symbols::default(),
        elements: CountAmount::from(0_u64),
    };
    let probe = Cell::new(0_usize);
    check(
        &mut session(
            &super::factory::new(
                facts::factory::new(
                    crate::connection::concepts::filler_writer::factory::new(
                        cells::factory::new(Off),
                        Off,
                    ),
                    Off,
                ),
                Off,
            ),
            &FieldNames(vec![NameText::from("child")]),
            &mut state,
            &mut Sink(&probe, &[None, Some("one")]),
            crate::author::types_test::fixture_trees::new(Off).lookup(),
            collector,
        ),
        &probe,
        finished,
    );
    assert_eq!(state.elements, CountAmount::from(2_u64));
    assert_eq!(state.words.0.len(), 2);
    state.words_request = WordRequest::Unwanted;
    probe.set(0);
    check(
        &mut session(
            &super::factory::new(
                facts::factory::new(
                    crate::connection::concepts::filler_writer::factory::new(
                        cells::factory::new(Off),
                        Off,
                    ),
                    Off,
                ),
                Off,
            ),
            &FieldNames(vec![NameText::from("child")]),
            &mut state,
            &mut Sink(&probe, &[]),
            crate::author::types_test::fixture_trees::new(Off).lookup(),
            collector,
        ),
        &probe,
        finished,
    );
    assert!(
        state.words.0.is_empty(),
        "no stale symbols in the reader's buffer"
    );
}

#[test]
fn only_text_bearing_leaves_publish_spellings() {
    let mut tree = crate::author::types_test::fixture_trees::new(Off).empty();
    let writer = tree.writer(Count::from(4_usize));
    writer.enter_node(
        KindBits::from(1_u16),
        FieldCode::NO_FIELD,
        Offset::from(0_u32),
    );
    // A token with valid source bytes still has no spelling if its kind omits text.
    writer.token(
        KindBits::from(1_u16),
        FieldCode::NO_FIELD,
        Offset::from(0_u32),
        Offset::from(3_u32),
    );
    writer.enter_node(
        KindBits::from(2_u16),
        FieldCode::NO_FIELD,
        Offset::from(0_u32),
    );
    writer.token(
        KindBits::from(2_u16),
        FieldCode::NO_FIELD,
        Offset::from(0_u32),
        Offset::from(3_u32),
    );
    writer.leave_node(Offset::from(3_u32));
    writer.enter_node(
        KindBits::from(2_u16),
        FieldCode::NO_FIELD,
        Offset::from(0_u32),
    );
    writer.leave_node(Offset::from(3_u32));
    writer.leave_node(Offset::from(3_u32));
    let finished = writer.finished().as_ref();

    let dictionaries = crate::author::types_test::fixture_symbols::new(Off);
    let base = FrozenDictionary::default();
    let mut state = NumberedVisitState {
        notes_request: NoteRequest::Wanted,
        words_request: WordRequest::Wanted,
        words: &mut TokenWordBuffer::default(),
        fact_words: &mut dictionaries.layer(&base),
        named_words: &mut dictionaries.layer(&base),
        notes: &mut Bytes::from(b"previous".to_vec()),
        symbols: &mut Symbols::default(),
        elements: CountAmount::from(0_u64),
    };
    let probe = Cell::new(0_usize);
    check(
        &mut session(
            &super::factory::new(
                facts::factory::new(
                    crate::connection::concepts::filler_writer::factory::new(
                        cells::factory::new(Off),
                        Off,
                    ),
                    Off,
                ),
                Off,
            ),
            &FieldNames(vec![NameText::from("child")]),
            &mut state,
            // Nodes precede tokens. The empty group carries text, the omitted token does not.
            &mut Sink(&probe, &[None, None, Some("one"), None, Some("one")]),
            crate::author::types_test::fixture_trees::new(Off).lookup(),
            &collector(),
        ),
        &probe,
        finished,
    );
    assert_eq!(state.elements, CountAmount::from(5_u64));
}

fn session<'a, 'b, F, L, T, C>(
    factory: &'a F,
    fields: &'a FieldNames,
    state: &'a mut NumberedVisitState<'b>,
    consumer: &'a mut C,
    lookup: &'a L,
    tokens: &'a T,
) -> F::Session<'a, 'b, SpelledWalk, L, T, C>
where
    'b: 'a,
    F: ParsedFileVisitServicePort<Off>,
    L: TreeLookupServicePort,
    T: TokenWordsServicePort,
    C: NumberedConsumer,
{
    F::Session::from((
        factory,
        &SpelledWalk,
        fields,
        state,
        consumer,
        lookup,
        tokens,
    ))
}
