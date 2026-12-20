//! Stream rust-analyzer events directly into the file writer bound for this visit.
use super::constants::RUST_SOURCE_WORD_COLUMNS;
use super::constants::{CRLF, LF};
use super::passes::RustPassesReader;
use super::passes::arguments::ArgumentExpansionServicePort;
use super::passes::arguments::OutputServicePort;
use super::passes::writer::SourceStreamServicePort;
use super::schemas;
use super::types::ArgumentList;
use super::types::Cursor;
use super::types::RustText;
use super::types::StringLiteral;
use super::types::Walker;
use crate::domain::language::constants::EMPTY_TEXT;
use crate::domain::numeric_literals::constants::FLOAT_NUMBER;
use crate::domain::numeric_literals::constants::INTEGER_NUMBER;
use crate::domain::numeric_literals::types::DecodedNumber;
use crate::domain::numeric_literals::types::NumberValue;
use crate::domain::syntax::constants::NUMERIC_KIND;
use crate::domain::syntax::constants::NUMERIC_SUFFIX;
use crate::domain::syntax::constants::NUMERIC_VALUE;
use crate::domain::syntax::types::Leaf;
use crate::domain::syntax::types::OpaqueMacros;
use crate::domain::syntax::types::ParserScratch;
use crate::domain::syntax::types::TokenBitWord;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ra_ap_syntax::Edition;
use ryo_language::Count;
use ryo_language::EmbeddedMapping;
use ryo_language::EmbeddedText;
use ryo_language::FieldCode;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::KindBits;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::PropertyId;
use ryo_language::ReportText;
use ryo_language::TokenDemand;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::FloatBuffer;

use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use std::fmt::Write as _;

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
        scratch.token_bits.clear();
        Self {
            worker: Some(worker),
            decoded: &worker.decoded,
            writer,
            scratch,
            host: None,
            depth: Count::default(),
            place: Position::from(0_u32),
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
        // Include disposal of file-local parser buffers in the parser measurement.
        {
            let repaired = schemas::repaired(request.source);
            let whole = RustText(&repaired.0);
            let cursor = Cursor {
                position: Offset::from(0_u32),
                next: Position::from(0_u32),
                literal: Flag::Lowered,
            };
            let walker = Walker {
                opaque: worker.opaque,
                name_from: Offset::from(0_u32),
                name_to: Offset::from(0_u32),
                armed: Flag::Lowered,
                open: Vec::new(),
                held: None,
                found: Vec::new(),
                buffer: ArgumentList::default(),
            };
            let mut passes = <Self as ParserSession<I>>::Pass::from((
                &worker.instruments,
                &mut *self,
                walker,
                cursor,
            ));
            passes.stream_file(whole);
            passes.expand_arguments(whole);
        }
        worker.instruments.leave(mark, &[]);
        self.scratch.written =
            Count::from(usize::try_from(u32::from(self.place)).unwrap_or(usize::MAX));
        Ok(())
    }
}

/// Writes parser steps directly into the tree writer, recording a 1-bit token mask per element
/// without building an intermediate syntax tape or eager `Elements` table.
pub(super) struct SyntaxRaApSyntaxReader<'a, Tree, I, D> {
    /// Parser configured by the composition root.
    worker: Option<&'a SyntaxRaApSyntaxAdapter<I, D>>,
    /// Borrowed separately because the worker is consumed on the first read.
    decoded: &'a D,
    /// Target file tree writer.
    writer: &'a mut Tree,
    /// Reusable scratch and token positions for the current file.
    scratch: &'a mut ParserScratch,
    /// Current adopted macro-call host when writing an expansion, or `None` for the file's tree.
    host: Option<Position>,
    /// Current nesting depth inside the active tree or macro argument.
    depth: Count,
    /// Next preorder element position to be written.
    place: Position,
}

impl<Tree: TreeRead, I: Instruments, D: Decoded> SyntaxRaApSyntaxReader<'_, Tree, I, D> {
    /// Opens an element in the tree writer, embedding under `self.host` when at top level of an
    /// expansion, and records its token/node bit.
    fn open(&mut self, kind: KindBits, start: Offset, leaf: Leaf) {
        if usize::from(self.depth) == 0_usize
            && let Some(host_pos) = self.host
        {
            let _embedded = self.writer.embed(
                host_pos,
                EmbeddedText {
                    text: NameText::from(EMPTY_TEXT),
                    mapping: EmbeddedMapping::Exact(Offset::from(0_u32)),
                },
            );
        }
        self.writer.enter_node(kind, FieldCode::NO_FIELD, start);
        let idx = usize::try_from(u32::from(self.place)).unwrap_or(usize::MAX);
        let word = idx / 64_usize;
        if word >= self.scratch.token_bits.len() {
            self.scratch
                .token_bits
                .resize(word.saturating_add(1_usize), TokenBitWord(0_u64));
        }
        if leaf == Leaf::Token
            && let Some(slot) = self.scratch.token_bits.get_mut(word)
        {
            slot.0 |= 1_u64 << (idx % 64_usize);
        }
        self.place = Position::from(u32::from(self.place).saturating_add(1_u32));
    }
}

impl<Tree: TreeRead, I: Instruments, D: Decoded> OutputServicePort
    for SyntaxRaApSyntaxReader<'_, Tree, I, D>
{
    fn token_demand(&self) -> TokenDemand {
        self.writer.token_demand()
    }

    fn enter(&mut self, kind: KindBits, start: Offset) {
        self.open(kind, start, Leaf::Node);
        self.depth = Count::from(usize::from(self.depth).saturating_add(1_usize));
    }

    fn leave(&mut self, end: Offset) {
        self.depth = Count::from(usize::from(self.depth).saturating_sub(1_usize));
        self.writer.leave_node(end);
    }

    fn token(
        &mut self,
        kind: KindBits,
        start: Offset,
        end: Offset,
        literal: Option<StringLiteral<'_>>,
    ) {
        self.open(kind, start, Leaf::Token);
        let scratch = &mut self.scratch.scratch_text;
        // Borrow a plain literal or decode escapes and CRLF into the parser's reusable buffer.
        if let Some(value) = literal.and_then(move |literal| {
            let raw_literal = literal.0;
            if let Some(raw) = raw_literal.strip_prefix('r') {
                let hashes = raw.len() - raw.trim_start_matches('#').len();
                let inner = raw.get(hashes + 1..raw.len().checked_sub(hashes + 1)?)?;
                if !inner.contains(CRLF) {
                    return Some(NameText::from(inner));
                }
                scratch.0.clear();
                let mut rest = inner;
                while let Some(idx) = rest.find(CRLF) {
                    if let Some(before) = rest.get(..idx) {
                        scratch.0.push_str(before);
                    }
                    scratch.0.push_str(LF);
                    rest = rest.get(idx + CRLF.len()..).unwrap_or_default();
                }
                scratch.0.push_str(rest);
                return Some(NameText::from(scratch.0.as_str()));
            }
            let inner = raw_literal.strip_prefix('"')?.strip_suffix('"')?;
            if !inner.bytes().any(|byte| byte == b'\\' || byte == b'\r') {
                return Some(NameText::from(inner));
            }
            scratch.0.clear();
            let mut wrong = false;
            rustc_literal_escaper::unescape_str(inner, |_, character| match character {
                Ok(each) => scratch.0.push(each),
                Err(_) => wrong = true,
            });
            (!wrong).then_some(NameText::from(scratch.0.as_str()))
        }) {
            self.writer.node_property(PropertyId::from(0_u16), value);
        }
        self.writer.leave_node(end);
    }

    fn numeric(&mut self, literal: DecodedNumber<'_>) {
        match literal.value {
            NumberValue::Integer(value) => {
                self.writer
                    .node_property(NUMERIC_KIND, NameText::from(INTEGER_NUMBER));
                let text = &mut self.scratch.scratch_text.0;
                text.clear();
                let formatted = write!(text, "{}", value.0);
                debug_assert!(formatted.is_ok(), "an integer formats without failure");
                self.writer
                    .node_property(NUMERIC_VALUE, NameText::from(text.as_str()));
            }
            NumberValue::Float(bits) => {
                self.writer
                    .node_property(NUMERIC_KIND, NameText::from(FLOAT_NUMBER));
                let mut buffer = FloatBuffer::default();
                let text = self.decoded.binary64_text(bits, &mut buffer);
                self.writer.node_property(NUMERIC_VALUE, text);
            }
        }
        if let Some(suffix) = literal.suffix {
            self.writer.node_property(NUMERIC_SUFFIX, suffix);
        }
    }

    fn diagnostic(&mut self, message: ReportText<'_>, start: Offset, end: Offset) {
        self.writer
            .diagnose(start, end, NameText::from(<&str>::from(message)));
    }

    fn adopt(&mut self, host: Position) {
        self.host = Some(host);
    }

    fn release(&mut self) {
        self.host = None;
    }
}

/// Bind the two parser passes to this file's emitter and cursor.
impl<'a, I, B> From<(&'a I, &'a mut B, Walker, Cursor)> for RustPassesReader<'a, I, B> {
    fn from((instruments, builder, walker, cursor): (&'a I, &'a mut B, Walker, Cursor)) -> Self {
        Self {
            instruments,
            builder,
            walker,
            cursor,
        }
    }
}

/// The parser borrows one pass session for each syntax tree.
pub(super) trait ParserSession<I>: Sized {
    /// File-scoped pass selection.
    type Pass<'a>: From<(&'a I, &'a mut Self, Walker, Cursor)>
        + SourceStreamServicePort
        + ArgumentExpansionServicePort
    where
        Self: 'a,
        I: 'a;
}
