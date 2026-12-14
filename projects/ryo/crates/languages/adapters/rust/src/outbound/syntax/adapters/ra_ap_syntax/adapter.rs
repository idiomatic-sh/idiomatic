//! The syntax port, implemented with rust-analyzer's parser: its events are streamed directly into
//! the caller's [`Output`] sink with no syntax tree retained. The library's names stop here; what
//! leaves is the language's own `Kind`.

use super::arguments::service::ArgumentExpansion as _;
use super::constants::RUST_SOURCE_WORD_COLUMNS;
use super::schemas::repaired;
use super::types::{ArgumentList, Cursor, RustPasses, RustText, Walker};
use super::writer::service::SourceStream as _;
use crate::outbound::syntax::interface::{Output, SyntaxOutboundPort};
use crate::outbound::syntax::types::{OpaqueMacros, SyntaxSource};
use ra_ap_syntax::Edition;
use ryo_language::{
    Flag, IdentifierTest, NameText, Offset, Position, SourceWords, WalkError, WordForm,
};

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

impl<I: ryo_language::Instruments> SyntaxRaApSyntaxAdapter<I> {
    /// The adapter, reading again the arguments of every macro call but those of the macros `opaque` names.
    pub(super) const fn new(opaque: OpaqueMacros<'static>, instruments: I) -> Self {
        Self {
            passes: RustPasses { instruments },
            opaque,
        }
    }

    /// Walks Rust source text into any concrete `Output` writer without dynamic dispatch.
    pub(crate) fn walk_into(&self, text: SyntaxSource<'_>, builder: &mut impl Output) {
        let repaired = repaired(text);
        let whole = RustText(&repaired.0);
        let mut cursor = Cursor {
            position: Offset::from(0_u32),
            next: Position::from(0_u32),
            literal: Flag::Lowered,
        };
        let mut walker = Walker {
            opaque: self.opaque,
            name_from: Offset::from(0_u32),
            name_to: Offset::from(0_u32),
            armed: Flag::Lowered,
            open: Vec::new(),
            held: None,
            found: Vec::new(),
            buffer: ArgumentList::default(),
        };
        self.passes
            .stream_file(whole, builder, &mut walker, &mut cursor);
        if !walker.found.is_empty() {
            self.passes
                .expand_arguments(whole, builder, &mut walker, &mut cursor);
        }
    }
}

impl<I: ryo_language::Instruments> SyntaxOutboundPort for SyntaxRaApSyntaxAdapter<I> {
    fn source_words(&self) -> SourceWords {
        const IDENTIFIER: RustIdentifierTest = RustIdentifierTest;
        SourceWords::Declared {
            identifier: |texts, out| IDENTIFIER.classify(texts, out),
            columns: RUST_SOURCE_WORD_COLUMNS,
        }
    }

    fn read(&self, text: SyntaxSource<'_>, out: &mut impl Output) -> Result<(), WalkError> {
        let mark = self
            .passes
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxRaApSyntaxAdapter.read)
            )));
        self.walk_into(text, out);
        self.passes.instruments.leave(mark, &[]);
        Ok(())
    }
}
