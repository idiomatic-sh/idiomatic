//! Check the typed visitor and its spelling policy on a real file tree.

use super::interface::ParsedVisitServicePort;
use super::types::{NumberedVisitState, ParsedFile};
use crate::author::concepts::symbol_table::interface::OpenWordsServicePort as _;
use crate::author::concepts::symbol_table::interface::TokenWordsServicePort;
use crate::author::concepts::symbol_table::service::TokenWordsService;
use crate::walk::concepts::numbered::service_test::SpelledWalk;
use crate::{
    ByteSlice, Bytes, Dictionaries as _, DictionaryFactory, FactSource, FieldNames, FieldRequest,
    FileCompleteness, FileId, FileTreeFactory, FileTrees as _, FrozenDictionary, NoteRequest,
    NumberedConsumer, NumberedFile, SourcePath, SymbolTable as _, SymbolTableService, SymbolText,
    Symbols, SyntaxCompleteness, WalkRequest, WordRequest,
};
use instrumentation::{CountAmount, Off};
use ryo_relations::Symbol;
use ryo_table::{Count, NameText, Offset};
use ryo_tree::{FileTree, KindBits, NO_FIELD, TreeWrite as _, tree_write};
use std::cell::Cell;

struct Sink<'a>(&'a Cell<usize>, &'a [Option<&'a str>]);

impl NumberedConsumer for Sink<'_> {
    type Instruments = Off;

    fn consume<F>(&mut self, file: NumberedFile<'_, Off, F>, symbols: &mut Symbols)
    where
        F: FactSource<Instruments = Off>,
    {
        assert_eq!(file.words.len(), self.1.len());
        let source = ByteSlice::from(&b"one"[..]);
        for (&word, &expected) in file.words.iter().zip(self.1) {
            if let Some(text) = expected {
                assert_ne!(word, ryo_relations::NO_SYMBOL);
                assert_eq!(
                    SymbolTableService.text_of(symbols, source, word),
                    SymbolText::Text(NameText::from(text))
                );
            } else {
                assert_eq!(word, ryo_relations::NO_SYMBOL);
            }
        }
        assert_eq!(file.fields.0, [NameText::from("child")]);
        let expected = FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        };
        assert_eq!(file.completeness, expected);
        assert_eq!(file.facts.completeness(), expected);
        assert_eq!(file.notes.as_slice(), ByteSlice::from(&b""[..]));
        self.0.set(self.0.get() + 1);
    }
}

fn check(
    service: &mut impl ParsedVisitServicePort<SpelledWalk>,
    seen: &Cell<usize>,
    tree: &FileTree<Off>,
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
        spellings: impl ExactSizeIterator<Item = Option<NameText<'s>>>,
        words: &'out mut Vec<Symbol>,
    ) -> &'out [Symbol] {
        self.0.set(self.0.get() + 1);
        self.1.collect_words(symbols, source, spellings, words)
    }
}

fn collector() -> impl TokenWordsServicePort {
    crate::author::concepts::symbol_table::factory::new::<_, _, TokenWordsService<'_, _, _>>(
        &SymbolTableService,
        &Off,
    )
    .open()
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
    let mut tree = FileTreeFactory::new(Off).empty();
    let mut writer = tree_write::service::writer(&mut tree, Count::from(4_usize));
    writer.enter_node(KindBits::from(1_u16), NO_FIELD, Offset::from(0_u32));
    writer.token(
        KindBits::from(2_u16),
        NO_FIELD,
        Offset::from(0_u32),
        Offset::from(3_u32),
    );
    writer.leave_node(Offset::from(3_u32));
    let finished = tree_write::service::finished(&mut writer);
    let dictionaries = DictionaryFactory::new(Off);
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
            &SpelledWalk,
            &FieldNames(vec![NameText::from("child")]),
            &mut state,
            &mut Sink(&probe, &[None, Some("one")]),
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
            &SpelledWalk,
            &FieldNames(vec![NameText::from("child")]),
            &mut state,
            &mut Sink(&probe, &[]),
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
fn only_a_leaf_has_text_whatever_the_kind() {
    let mut tree = FileTreeFactory::new(Off).empty();
    let mut writer = tree_write::service::writer(&mut tree, Count::from(4_usize));
    writer.enter_node(KindBits::from(1_u16), NO_FIELD, Offset::from(0_u32));
    writer.enter_node(KindBits::from(2_u16), NO_FIELD, Offset::from(0_u32));
    writer.token(
        KindBits::from(2_u16),
        NO_FIELD,
        Offset::from(0_u32),
        Offset::from(3_u32),
    );
    writer.leave_node(Offset::from(3_u32));
    writer.enter_node(KindBits::from(2_u16), NO_FIELD, Offset::from(0_u32));
    writer.leave_node(Offset::from(3_u32));
    writer.leave_node(Offset::from(3_u32));
    let finished = tree_write::service::finished(&mut writer);

    let dictionaries = DictionaryFactory::new(Off);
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
            &SpelledWalk,
            &FieldNames(vec![NameText::from("child")]),
            &mut state,
            &mut Sink(&probe, &[None, None, Some("one"), Some("one")]),
            &collector(),
            &Off,
        ),
        &probe,
        finished,
    );
    assert_eq!(state.visits, Count::from(2_usize));
    assert_eq!(state.elements, CountAmount::from(4_u64));
}
