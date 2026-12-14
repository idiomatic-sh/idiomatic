//! Stream rust-analyzer events directly into the file writer bound for this visit.

use super::arguments::service::ArgumentExpansion as _;
use super::constants::RUST_SOURCE_WORD_COLUMNS;
use super::schemas::repaired;
use super::types::{ArgumentList, Cursor, RustPasses, RustText, Walker};
use super::writer::service::{Output, SourceStream as _};
use crate::domain::fields::types::TokenBitWord;
use crate::domain::language::constants::EMPTY_TEXT;
use crate::domain::syntax::types::{Leaf, OpaqueMacros, ParserScratch, TapeTexts};
use ra_ap_syntax::Edition;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{
    Count, EmbeddedMapping, EmbeddedText, FileTreeWriter, Flag, IdentifierTest, Instruments,
    KindBits, NO_FIELD, NameText, Offset, Position, PropertyId, ReportText, SourceWords,
    TreeWrite as _, WalkError, WalkRequest, WordForm,
};
use std::fmt::Write as _;

/// Unit classifier implementing `ryo_language::IdentifierTest` over `ra_ap_syntax`.
struct RustIdentifierTest;

impl IdentifierTest for RustIdentifierTest {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            *slot = if ra_ap_syntax::utils::is_identifier(<&str>::from(*text), Edition::CURRENT) {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}

/// The `ra_ap_syntax` syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxRaApSyntaxAdapter<I> {
    /// The instrument kit supplied by the language composition root.
    passes: RustPasses<I>,
    /// The built-in macros whose arguments are never read again.
    opaque: OpaqueMacros<'static>,
}

impl<I: Instruments> SyntaxRaApSyntaxAdapter<I> {
    /// The adapter, reading again the arguments of every macro call but those of the macros `opaque` names.
    pub(super) const fn new(opaque: OpaqueMacros<'static>, instruments: I) -> Self {
        Self {
            passes: RustPasses { instruments },
            opaque,
        }
    }
}

/// Native screening declarations for this adapter.
pub(super) fn source_words() -> SourceWords {
    const IDENTIFIER: RustIdentifierTest = RustIdentifierTest;
    SourceWords::Declared {
        identifier: |texts, out| IDENTIFIER.classify(texts, out),
        columns: RUST_SOURCE_WORD_COLUMNS,
    }
}

impl<I: Instruments> SyntaxOutboundPort<I> for SyntaxRaApSyntaxAdapter<I> {
    type Scratch = ParserScratch;
    type Reader<'a, 'tree: 'a> = SyntaxRaApSyntaxReader<'a, 'tree, I>;
}

impl<'a, 'tree, I>
    From<(
        &'a SyntaxRaApSyntaxAdapter<I>,
        &'a mut FileTreeWriter<'tree, I>,
        &'a mut ParserScratch,
    )> for SyntaxRaApSyntaxReader<'a, 'tree, I>
{
    fn from(
        (worker, writer, scratch): (
            &'a SyntaxRaApSyntaxAdapter<I>,
            &'a mut FileTreeWriter<'tree, I>,
            &'a mut ParserScratch,
        ),
    ) -> Self {
        scratch.token_bits.clear();
        Self {
            worker: Some(worker),
            writer,
            scratch,
            host: None,
            depth: Count::default(),
            place: Position::from(0_u32),
        }
    }
}

impl<I: Instruments> SyntaxReadServicePort for SyntaxRaApSyntaxReader<'_, '_, I> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        // A second file needs a fresh writer. Reusing this binding would append a second root.
        let worker = self.worker.take().ok_or(WalkError::Unsupported)?;
        let mark = worker
            .passes
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxRaApSyntaxAdapter.read)
            )));
        // Include disposal of file-local parser buffers in the parser measurement.
        {
            let repaired = repaired(request.source);
            let whole = RustText(&repaired.0);
            let mut cursor = Cursor {
                position: Offset::from(0_u32),
                next: Position::from(0_u32),
                literal: Flag::Lowered,
            };
            let mut walker = Walker {
                opaque: worker.opaque,
                name_from: Offset::from(0_u32),
                name_to: Offset::from(0_u32),
                armed: Flag::Lowered,
                open: Vec::new(),
                held: None,
                found: Vec::new(),
                buffer: ArgumentList::default(),
            };
            worker
                .passes
                .stream_file(whole, self, &mut walker, &mut cursor);
            if !walker.found.is_empty() {
                worker
                    .passes
                    .expand_arguments(whole, self, &mut walker, &mut cursor);
            }
        }
        worker.passes.instruments.leave(mark, &[]);
        self.scratch.written =
            Count::from(usize::try_from(u32::from(self.place)).unwrap_or(usize::MAX));
        Ok(())
    }
}

/// Writes parser steps directly into `FileTreeWriter`, recording a 1-bit token mask per element
/// without building an intermediate syntax tape or eager `Elements` table.
pub(super) struct SyntaxRaApSyntaxReader<'a, 'b, I> {
    /// Parser configured by the composition root.
    worker: Option<&'a SyntaxRaApSyntaxAdapter<I>>,
    /// Target file tree writer.
    writer: &'a mut FileTreeWriter<'b, I>,
    /// Reusable scratch and token positions for the current file.
    scratch: &'a mut ParserScratch,
    /// Current adopted macro-call host when writing an expansion, or `None` for the file's tree.
    host: Option<Position>,
    /// Current nesting depth inside the active tree or macro argument.
    depth: Count,
    /// Next preorder element position to be written.
    place: Position,
}

impl<I: Instruments> SyntaxRaApSyntaxReader<'_, '_, I> {
    /// Opens an element in `FileTreeWriter`, embedding under `self.host` when at top level of an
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
        self.writer.enter_node(kind, NO_FIELD, start);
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

impl<I: Instruments> Output for SyntaxRaApSyntaxReader<'_, '_, I> {
    fn enter(&mut self, kind: KindBits, start: Offset) {
        self.open(kind, start, Leaf::Node);
        self.depth = Count::from(usize::from(self.depth).saturating_add(1_usize));
    }

    fn leave(&mut self, end: Offset) {
        self.depth = Count::from(usize::from(self.depth).saturating_sub(1_usize));
        self.writer.leave_node(end);
    }

    fn token(&mut self, kind: KindBits, start: Offset, end: Offset, decoded: Option<NameText<'_>>) {
        self.open(kind, start, Leaf::Token);
        if let Some(value) = decoded {
            self.writer.node_property(PropertyId::from(0_u16), value);
        }
        self.writer.leave_node(end);
    }

    fn token_decoded_with(
        &mut self,
        kind: KindBits,
        start: Offset,
        end: Offset,
        write: impl FnOnce(&mut TapeTexts) -> Flag,
    ) {
        self.scratch.scratch_text.0.clear();
        let ok = write(&mut self.scratch.scratch_text);
        self.open(kind, start, Leaf::Token);
        if ok == Flag::Raised {
            self.writer.node_property(
                PropertyId::from(0_u16),
                NameText::from(self.scratch.scratch_text.0.as_str()),
            );
        }
        self.writer.leave_node(end);
    }

    fn property(&mut self, key: PropertyId, value: NameText<'_>) {
        self.writer.node_property(key, value);
    }

    fn formatted(&mut self, key: PropertyId, value: std::fmt::Arguments<'_>) -> std::fmt::Result {
        self.scratch.scratch_text.0.clear();
        self.scratch.scratch_text.0.write_fmt(value)?;
        self.writer
            .node_property(key, NameText::from(self.scratch.scratch_text.0.as_str()));
        Ok(())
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
