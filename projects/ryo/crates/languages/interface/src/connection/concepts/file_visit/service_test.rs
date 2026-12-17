//! Check the typed visitor and its spelling policy on a real file tree.
use super::interface::FileVisitServicePort;
use super::types::{NumberedVisitState, ParsedFile};
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::author::concepts::token_words::types::TokenSpelling;
use crate::author::concepts::{symbol_table, token_words};
use crate::connection::concepts::facts;
use crate::connection::concepts::typed_reader::interface::ConsumeServicePort;
use crate::fixture_terms as terms;
use crate::walk::concepts::numbered::service_test::SpelledWalk;
use crate::{
    ByteSlice, Bytes, Dictionaries as _, FactSource, FieldCode, FieldNames, FieldRequest,
    FileColumns, FileCompleteness, FileId, FileTrees as _, FrozenDictionary, NoteRequest,
    NumberedConsumer, NumberedFile, SourcePath, SymbolTable as _, SymbolText, Symbols,
    SyntaxCompleteness, TreeRead as _, WalkRequest, WordRequest,
};
use instrumentation::{CountAmount, Off};
use ryo_relations::cells;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{Count, NameText, Offset};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::types::KindBits;
use std::cell::Cell;

struct Sink<'a>(&'a Cell<usize>, &'a [Option<&'a str>]);

impl<'s> NumberedConsumer for Sink<'s> {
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
        assert_eq!(file.notes.as_slice(), ByteSlice::from(&b""[..]));
        sink.0.set(sink.0.get() + 1);
    }
}

fn check(
    service: &mut impl FileVisitServicePort<SpelledWalk>,
    seen: &Cell<usize>,
    tree: &FileColumns,
) {
    let request = WalkRequest {
        source: ByteSlice::from(&b"one"[..]),
        file: FileId::from(7_u32),
        path: SourcePath::from("one.src"),
        fields: FieldRequest::Wanted,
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
    fn collect_words<'s, 'out>(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        spellings: impl ExactSizeIterator<Item = TokenSpelling<'s>>,
        words: &'out mut Vec<Symbol>,
    ) -> &'out [Symbol] {
        sink.0.set(sink.0.get() + 1);
        sink.1.collect_words(symbols, source, spellings, words)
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
    let mut tree = crate::testing::trees::factory::new(Off).empty();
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
    let dictionaries = ryo_symbols::factory::new(Off);
    let base = FrozenDictionary::default();
    let mut state = NumberedVisitState {
        notes_request: NoteRequest::Wanted,
        words_request: WordRequest::Wanted,
        words: &mut Vec::new(),
        fact_words: &mut dictionaries.layer(&base),
        named_words: &mut dictionaries.layer(&base),
        notes: &mut Bytes::from(b"previous".to_vec()),
        symbols: &mut Symbols::default(),
        elements: CountAmount::from(0_u64),
        visits: Count::from(0_usize),
    };
    let probe = Cell::new(0_usize);
    check(
        &mut super::factory::new(
            facts::factory::new(&SpelledWalk, &cells::factory::new(Off), &Off),
            &FieldNames(vec![NameText::from("child")]),
            &mut state,
            &mut Sink(&probe, &[None, Some("one")]),
            crate::testing::trees::factory::new(Off).lookup(),
            collector,
            &Off,
        ),
        &probe,
        finished,
    );
    assert_eq!(state.visits, Count::from(2_usize));
    assert_eq!(state.elements, CountAmount::from(2_u64));
    assert_eq!(state.words.len(), 2);
    state.words_request = WordRequest::Unwanted;
    state.visits = Count::from(0_usize);
    probe.set(0);
    check(
        &mut super::factory::new(
            facts::factory::new(&SpelledWalk, &cells::factory::new(Off), &Off),
            &FieldNames(vec![NameText::from("child")]),
            &mut state,
            &mut Sink(&probe, &[]),
            crate::testing::trees::factory::new(Off).lookup(),
            collector,
            &Off,
        ),
        &probe,
        finished,
    );
    assert!(
        state.words.is_empty(),
        "no stale symbols in the reader's buffer"
    );
}

#[test]
fn only_text_bearing_leaves_publish_spellings() {
    let mut tree = crate::testing::trees::factory::new(Off).empty();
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

    let dictionaries = ryo_symbols::factory::new(Off);
    let base = FrozenDictionary::default();
    let mut state = NumberedVisitState {
        notes_request: NoteRequest::Wanted,
        words_request: WordRequest::Wanted,
        words: &mut Vec::new(),
        fact_words: &mut dictionaries.layer(&base),
        named_words: &mut dictionaries.layer(&base),
        notes: &mut Bytes::from(b"previous".to_vec()),
        symbols: &mut Symbols::default(),
        elements: CountAmount::from(0_u64),
        visits: Count::from(0_usize),
    };
    let probe = Cell::new(0_usize);
    check(
        &mut super::factory::new(
            facts::factory::new(&SpelledWalk, &cells::factory::new(Off), &Off),
            &FieldNames(vec![NameText::from("child")]),
            &mut state,
            // Nodes precede tokens. The empty group carries text, the omitted token does not.
            &mut Sink(&probe, &[None, None, Some("one"), None, Some("one")]),
            crate::testing::trees::factory::new(Off).lookup(),
            &collector(),
            &Off,
        ),
        &probe,
        finished,
    );
    assert_eq!(state.visits, Count::from(2_usize));
    assert_eq!(state.elements, CountAmount::from(5_u64));
}
