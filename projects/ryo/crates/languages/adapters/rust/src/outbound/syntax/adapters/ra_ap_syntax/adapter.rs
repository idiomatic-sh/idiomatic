//! Stream rust-analyzer events directly into the file writer bound for this visit.
use super::constants::RUST_SOURCE_WORD_COLUMNS;
use super::passes::RustPassesReader;
use crate::domain::syntax::types::LexemeText;
use crate::domain::syntax::types::LiteralDecoder;

use super::passes::arguments::ArgumentExpansionServicePort;
use super::passes::writer::SourceStreamServicePort;
use super::schemas;
use crate::domain::syntax::types::{OpaqueMacros, ParserScratch};
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ra_ap_syntax::Edition;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::types::ValidatedSource;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::{
    FileSummary, Instruments, NameText, PointName, TreeReadServicePort as TreeRead,
};

/// The `ra_ap_syntax` syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxRaApSyntaxAdapter<I, D> {
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// The built-in macros whose arguments are never read again.
    opaque: OpaqueMacros<'static>,
    /// Canonical binary64 formatter selected for this worker.
    decoded: D,
}

impl<I: Instruments, D: Decoded> SyntaxRaApSyntaxAdapter<I, D> {
    /// The adapter, reading again the arguments of every macro call but those of the macros `opaque` names.
    pub(super) const fn new(opaque: OpaqueMacros<'static>, instruments: I, decoded: D) -> Self {
        Self {
            instruments,
            opaque,
            decoded,
        }
    }
}

impl<I, D> AsRef<SourceWords> for SyntaxRaApSyntaxAdapter<I, D> {
    fn as_ref(&self) -> &SourceWords {
        const COLUMNS: SourceWords = SourceWords::Declared {
            columns: RUST_SOURCE_WORD_COLUMNS,
        };
        &COLUMNS
    }
}

impl<I, D> SyntaxOutboundPort for SyntaxRaApSyntaxAdapter<I, D>
where
    I: Send + Sync + 'static,
    D: Send + Sync + 'static,
{
    fn string_decoder(&self) -> LiteralDecoder {
        schemas::string_value
    }
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            *slot = if ra_ap_syntax::utils::is_identifier(<&str>::from(*text), Edition::CURRENT) {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}
impl<I: Instruments, D: Decoded + Send + Sync + 'static> SyntaxReadServicePort<I>
    for SyntaxRaApSyntaxAdapter<I, D>
{
    type Scratch = ParserScratch;
    fn scratch(&self) -> ParserScratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxRaApSyntaxReader<'a, Tree, I, D>;
}

/// Binds the parser and writer for one read.
pub(super) struct SyntaxRaApSyntaxReader<'a, Tree, I, D> {
    /// Consumed when the file is opened.
    worker: Option<&'a SyntaxRaApSyntaxAdapter<I, D>>,
    /// The caller's configured projection.
    writer: &'a mut Tree,
    /// Count published by this binding.
    scratch: &'a mut ParserScratch,
}
impl<'a, Tree, I, D>
    From<(
        &'a SyntaxRaApSyntaxAdapter<I, D>,
        &'a mut Tree,
        &'a mut ParserScratch,
    )> for SyntaxRaApSyntaxReader<'a, Tree, I, D>
{
    fn from(
        (worker, writer, scratch): (
            &'a SyntaxRaApSyntaxAdapter<I, D>,
            &'a mut Tree,
            &'a mut ParserScratch,
        ),
    ) -> Self {
        Self {
            worker: Some(worker),
            writer,
            scratch,
        }
    }
}

impl<Tree: TreeRead, I: Instruments, D: Decoded> BoundSyntaxServicePort
    for SyntaxRaApSyntaxReader<'_, Tree, I, D>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        // A second file needs a fresh writer. Reusing this binding would append a second root.
        let worker = self.worker.take().ok_or(WalkError::Library)?;
        let mark = worker.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxRaApSyntaxAdapter.read)
        )));
        // Dispose the repaired source and all live syntax roots before publication.
        {
            self.scratch.pending.clear();
            self.scratch.boundaries.clear();
            let source = ValidatedSource::from(request.source);
            let repaired = schemas::repaired(&source, <&[u8]>::from(request.source).len());
            let whole = LexemeText(&repaired.0);
            let mut passes = <Self as ParserSession<I, Tree, D>>::Pass::from((
                &worker.instruments,
                &mut *self.writer,
                &worker.decoded,
                worker.opaque,
                &mut *self.scratch,
                request.fields,
            ));
            passes.stream_file(whole);
            passes.expand_arguments(whole)?;
            self.scratch
                .boundaries
                .sort_unstable_by_key(|boundary| boundary.parent);
        }
        worker.instruments.leave(mark, &[]);
        self.scratch.written = FileSummary::from(self.writer.as_ref()).elements;
        Ok(())
    }
}

/// Pass selection belongs to the parser factory.
pub(super) trait ParserSession<I, T, D> {
    /// A live visitor for one file, its syntax writer and its expansion queue.
    type Pass<'a>: From<(
            &'a I,
            &'a mut T,
            &'a D,
            OpaqueMacros<'static>,
            &'a mut ParserScratch,
            FieldRequest,
        )> + SourceStreamServicePort
        + ArgumentExpansionServicePort
    where
        Self: 'a,
        I: 'a,
        T: 'a,
        D: 'a;
}

impl<'a, I, T, D>
    From<(
        &'a I,
        &'a mut T,
        &'a D,
        OpaqueMacros<'static>,
        &'a mut ParserScratch,
        FieldRequest,
    )> for RustPassesReader<'a, I, T, D>
{
    fn from(
        (instruments, writer, decoded, opaque, scratch, fields): (
            &'a I,
            &'a mut T,
            &'a D,
            OpaqueMacros<'static>,
            &'a mut ParserScratch,
            FieldRequest,
        ),
    ) -> Self {
        Self {
            instruments,
            writer,
            decoded,
            opaque,
            scratch,
            fields,
        }
    }
}
