//! Publish the first parsed model to the typed consumer and count every delivery.
use super::interface::FileVisitServicePort;
use super::types::{NumberedVisitState, ParsedFile};
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::author::concepts::token_words::types::TokenSpelling;
use crate::author::types::ByteSlice;
use crate::connection::concepts::facts::interface::{FactsServicePort, FileFactsServicePort as _};
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::concepts::typed_reader::interface::ConsumeServicePort;
use crate::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::types::{NoteRequest, WordRequest};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_operators::run::types::TextCarriage;
use ryo_table::table::types::{ByteSpan, Count, NameText, Position};
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::{Element, ElementForm, FileSummary, TokenText};

/// Bridge a provider's parsed model to a numbered file.
pub(super) struct FileVisitService<'a, 'buffers, F, I, C, T, L> {
    /// Registration provider that classifies text-bearing token kinds.
    provider: F,
    /// Field vocabulary checked at registration.
    fields: &'a FieldNames,
    /// Reader storage and callback counts.
    state: &'a mut NumberedVisitState<'buffers>,
    /// Downstream typed consumer.
    consume: &'a mut C,
    /// Spelling collector bound before this visit.
    tokens: &'a T,
    /// Read policy selected by the worker.
    lookup: &'a L,
    /// Recorder selected at registration.
    instruments: &'a I,
}

impl<'a, 'buffers, F, I, C, T, L> FileVisitService<'a, 'buffers, F, I, C, T, L>
where
    L: TreeLookupServicePort,
    F: FactsServicePort,
    C: NumberedConsumer,
    I: Instruments,
{
    /// Bind the borrowed worker state for one file.
    pub(super) fn new(
        provider: F,
        fields: &'a FieldNames,
        state: &'a mut NumberedVisitState<'buffers>,
        consume: &'a mut C,
        lookup: &'a L,
        tokens: &'a T,
        instruments: &'a I,
    ) -> Self {
        Self {
            provider,
            fields,
            state,
            consume,
            tokens,
            lookup,
            instruments,
        }
    }
}

impl<W, F: FactsServicePort<Worker = W>, I, C, T: TokenWordsServicePort, L> FileVisitServicePort<W>
    for FileVisitService<'_, '_, F, I, C, T, L>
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
        let instruments = self.instruments;
        let visit_start = instruments.enter(PointName::from(LanguagePoint::NumberedVisit));
        self.state.visits = Count::from(usize::from(self.state.visits).saturating_add(1_usize));
        // Reject the walk after the callback returns. Never publish a second model.
        if usize::from(self.state.visits) > 1_usize {
            instruments.leave(visit_start, &[]);
            return;
        }
        let ParsedFile {
            tree,
            request,
            model,
        } = file;
        let source = request.source;
        let mut facts = self.provider.open(model);
        let completeness = facts.completeness();
        let kinds = FileSummary::from(tree).kinds;
        self.state.elements = CountAmount::from(u64::try_from(kinds.len()).unwrap_or(u64::MAX));
        let words = if self.state.words_request == WordRequest::Wanted {
            let spellings = kinds.iter().enumerate().map(|(index, &kind)| {
                if self.provider.spells(kind) == TextCarriage::Omitted {
                    return None;
                }
                let at = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
                let element = Element::from((tree, at));
                if self.lookup.form_of(tree, at) != ElementForm::Token
                    && !element.children.is_empty()
                {
                    return None;
                }
                token_spelling(self.lookup.decoded_of(tree, at), source, element.span)
            });
            self.tokens.collect_words(
                self.state.symbols,
                source,
                spellings.map(TokenSpelling::from),
                self.state.words,
            )
        } else {
            self.state.words.clear();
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

/// Borrows the decoded or as-written spelling of a text-bearing leaf.
fn token_spelling<'a>(
    token: TokenText<'a>,
    source: ByteSlice<'a>,
    span: ByteSpan,
) -> Option<NameText<'a>> {
    match token {
        TokenText::Decoded(decoded) => Some(decoded),
        TokenText::AsWritten => {
            let start = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
            <&[u8]>::from(source).get(start..end).and_then(|slice| {
                match core::str::from_utf8(slice) {
                    Ok(valid) => Some(NameText::from(valid)),
                    Err(_) => None,
                }
            })
        }
    }
}
