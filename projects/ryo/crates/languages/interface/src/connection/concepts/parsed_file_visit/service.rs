//! Publish the first parsed model to the typed consumer and count every delivery.

use core::fmt::{Debug, Formatter, Result as FmtResult};

use super::interface::{ParsedFileVisitServicePort, ParsedVisitServicePort};
use super::types::{NumberedVisitState, ParsedFile};
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::author::concepts::token_words::types::TokenWordSpelling;
use crate::author::types::{ByteSlice, ValidatedSource};
use crate::connection::concepts::facts::interface::{
    FactsServicePort, FileFactsServicePort as _, WorkerFactsServicePort as _,
};
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::concepts::typed_reader::interface::ConsumeServicePort as _;
use crate::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::errors::WalkError;
use crate::connection::types::{NoteRequest, WordRequest};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::rows::types::TextCarriage;
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::{Element, ElementForm, FileSummary};

/// Delivery of the single numbered model requested by the consumer.
enum ModelDelivery {
    /// Still waiting for the parser.
    Waiting,
    /// The parser has already delivered a model.
    Delivered,
}

/// Worker-wide fact source and observation kit.
pub(super) struct ParsedFileVisitService<F, I> {
    /// Fact provider for the current session.
    facts: F,
    /// Recorder shared by this worker.
    instruments: I,
}
impl<F, I: Instruments> ParsedFileVisitService<F, I> {
    /// Retain the fact source and visit recorder.
    pub(super) fn new(facts: F, instruments: I) -> Self {
        Self { facts, instruments }
    }
}
impl<F: FactsServicePort<I>, I: Instruments> ParsedFileVisitServicePort<I>
    for ParsedFileVisitService<F, I>
{
    fn validate(&self, visits: Count) -> Result<(), WalkError> {
        if usize::from(visits) == 1 {
            Ok(())
        } else {
            Err(WalkError::Unsupported)
        }
    }
    type Session<'a, 'b, W, L, T, C>
        = FileVisitReader<'a, 'b, Self, W, L, T, C>
    where
        Self: 'a,
        'b: 'a,
        W: Fillers<Instruments = I> + 'a,
        L: TreeLookupServicePort + 'a,
        T: TokenWordsServicePort + 'a,
        C: NumberedConsumer + 'a;
}
/// Borrow one parser's storage only for the duration of the request.
pub(super) struct FileVisitReader<'a, 'b, S, W, L, T, C> {
    /// Set once the first model reaches this visitor.
    delivered: ModelDelivery,
    /// Policy that owns the current session.
    owner: &'a S,
    /// Language worker held for the current session.
    worker: &'a W,
    /// Grammar field names for this parser.
    fields: &'a FieldNames,
    /// Per-file storage borrowed from the reader.
    state: &'a mut NumberedVisitState<'b>,
    /// Receiver for the numbered model.
    consume: &'a mut C,
    /// Access to decoded token forms.
    lookup: &'a L,
    /// Policy for collecting token spellings.
    tokens: &'a T,
}
impl<'a, 'b, S, W, L, T, C> FileVisitReader<'a, 'b, S, W, L, T, C> {
    /// Lend parser state, token storage and consumer to a visit.
    pub(super) fn with(
        owner: &'a S,
        worker: &'a W,
        fields: &'a FieldNames,
        state: &'a mut NumberedVisitState<'b>,
        consume: &'a mut C,
        lookup: &'a L,
        tokens: &'a T,
    ) -> Self {
        Self {
            delivered: ModelDelivery::Waiting,
            owner,
            worker,
            fields,
            state,
            consume,
            lookup,
            tokens,
        }
    }
}
impl<'a, 'b, S, W, L, T, C>
    From<(
        &'a S,
        &'a W,
        &'a FieldNames,
        &'a mut NumberedVisitState<'b>,
        &'a mut C,
        &'a L,
        &'a T,
    )> for FileVisitReader<'a, 'b, S, W, L, T, C>
{
    fn from(
        parts: (
            &'a S,
            &'a W,
            &'a FieldNames,
            &'a mut NumberedVisitState<'b>,
            &'a mut C,
            &'a L,
            &'a T,
        ),
    ) -> Self {
        let (owner, worker, fields, state, consume, lookup, tokens) = parts;
        Self::with(owner, worker, fields, state, consume, lookup, tokens)
    }
}
impl<W, F: FactsServicePort<I>, I, C, T: TokenWordsServicePort, L> ParsedVisitServicePort<W>
    for FileVisitReader<'_, '_, ParsedFileVisitService<F, I>, W, L, T, C>
where
    L: TreeLookupServicePort,
    W: Fillers<Instruments = I>,
    C: NumberedConsumer,
    I: Instruments,
{
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let instruments = &self.owner.instruments;
        let provider = F::Session::from((&self.owner.facts, self.worker));
        let visit_start = instruments.enter(PointName::from(LanguagePoint::NumberedVisit));
        if matches!(
            core::mem::replace(&mut self.delivered, ModelDelivery::Delivered),
            ModelDelivery::Delivered
        ) {
            instruments.leave(visit_start, &[]);
            return;
        }
        let ParsedFile {
            tree,
            request,
            model,
        } = file;
        let source = request.source;
        let mut facts = provider.open(model);
        let completeness = facts.completeness();
        let kinds = FileSummary::from(tree).kinds;
        self.state.elements = CountAmount::from(u64::try_from(kinds.len()).unwrap_or(u64::MAX));
        let words = if self.state.words_request == WordRequest::Wanted {
            let validated = ValidatedSource::from(source);
            let spellings = kinds.iter().enumerate().map(|(index, &kind)| {
                if provider.spells(kind) == TextCarriage::Omitted {
                    return TokenWordSpelling::Omitted;
                }
                let at = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
                let element = Element::from((tree, at));
                if self.lookup.form_of(tree, at) != ElementForm::Token
                    && !element.children.is_empty()
                {
                    return TokenWordSpelling::Omitted;
                }
                self.owner.facts.spelling(
                    self.lookup.decoded_of(tree, at),
                    &validated,
                    element.span,
                )
            });
            self.tokens
                .collect_words(self.state.symbols, source, spellings, self.state.words)
        } else {
            self.state.words.0.clear();
            self.state.words.0.shrink_to(1024_usize);
            &[]
        };
        self.state.notes.as_mut().clear();
        if self.state.notes_request == NoteRequest::Wanted {
            let notes_start = instruments.enter(PointName::from(LanguagePoint::Notes));
            facts.notes(tree, source, self.state.notes);
            let bytes = <&[u8]>::from(ByteSlice::from(&*self.state.notes)).len();
            let value = CountAmount::from(u64::try_from(bytes).unwrap_or(u64::MAX));
            instruments.leave(
                notes_start,
                &[MeasurementCount {
                    name: CountName::from(LanguageCount::Bytes),
                    value,
                }],
            );
        }

        let consume_start = instruments.enter(PointName::from(LanguagePoint::Consume));
        C::Session::from((&mut *self.consume, &mut facts)).consume(
            NumberedFile {
                source,
                tree,
                words,
                fact_words: self.state.fact_words,
                named_words: self.state.named_words,
                fields: self.fields,
                completeness,
                notes: self.state.notes,
            },
            self.state.symbols,
        );
        instruments.leave(consume_start, &[]);
        instruments.leave(
            visit_start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Elements),
                value: self.state.elements,
            }],
        );
    }
}

impl<M> Debug for ParsedFile<'_, M> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ParsedFile))
            .field(stringify!(file), &self.request.file)
            .field(stringify!(path), &self.request.path)
            .finish_non_exhaustive()
    }
}

impl Debug for NumberedVisitState<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(NumberedVisitState))
            .field(stringify!(elements), &self.elements)
            .finish_non_exhaustive()
    }
}

impl Debug for NumberedFile<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(NumberedFile))
            .field(stringify!(fields), &self.fields)
            .field(stringify!(completeness), &self.completeness)
            .finish_non_exhaustive()
    }
}
