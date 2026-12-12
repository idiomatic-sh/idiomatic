//! The syntax port, implemented with rust-analyzer's parser: its events are streamed directly into
//! the caller's [`Output`] sink with no syntax tree retained. The library's names stop here; what
//! leaves is the language's own `Kind`.

use super::arguments::service::{called, index, offset};
use super::constants::RUST_SOURCE_WORD_COLUMNS;
use super::schemas::{repaired, step_of};
use super::types::{
    ArgumentList, Cursor, Expansion, HeldMacro, MacroName, Open, RustText, Step, Walker,
};
use super::writer::service::emit;
use crate::outbound::syntax::interface::Output;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{OpaqueMacros, SyntaxSource};
use ra_ap_parser::{LexedStr, TopEntryPoint};
use ra_ap_syntax::{Edition, SyntaxKind};
use ryo_language::{
    Count, Flag, IdentifierTest, NameText, Offset, Position, ReportText, SourceWords, WalkError,
    WordForm,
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
pub(crate) struct SyntaxRaApSyntaxAdapter<I> {
    /// The instrument kit supplied by the language composition root.
    pub(crate) instruments: I,
    /// The built-in macros whose arguments are never read again.
    opaque: OpaqueMacros<'static>,
}

impl<I> SyntaxRaApSyntaxAdapter<I> {
    /// The adapter, reading again the arguments of every macro call but those of the macros `opaque` names.
    pub(crate) const fn new(opaque: OpaqueMacros<'static>, instruments: I) -> Self {
        Self {
            instruments,
            opaque,
        }
    }

    /// Walks Rust source text into any concrete `Output` writer without dynamic dispatch.
    pub(crate) fn walk_into(&self, text: SyntaxSource<'_>, builder: &mut impl Output) {
        let repaired = repaired(text);
        let whole = RustText(&repaired.0);
        let (bom_len, lex_source) = whole
            .0
            .strip_prefix('\u{FEFF}')
            .map_or((0_usize, whole.0), |rest| ('\u{FEFF}'.len_utf8(), rest));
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
        {
            let lexed = LexedStr::new(Edition::CURRENT, lex_source);
            let output = {
                let input = lexed.to_input(Edition::CURRENT);
                TopEntryPoint::SourceFile.parse(&input)
            };
            for (error, message) in lexed.errors() {
                let range = lexed.text_range(error);
                builder.diagnostic(
                    ReportText::from(message),
                    offset(Count::from(range.start.saturating_add(bom_len))),
                    offset(Count::from(range.end.saturating_add(bom_len))),
                );
            }
            let mut pending_bom = bom_len;
            let _: bool = lexed.intersperse_trivia(&output, &mut |step| {
                let shifted = match step_of(step) {
                    Step::Error(msg, pos) if bom_len > 0 => Step::Error(
                        msg,
                        Offset::from(
                            u32::from(pos)
                                .saturating_add(u32::try_from(bom_len).unwrap_or(u32::MAX)),
                        ),
                    ),
                    other @ (Step::Enter(_) | Step::Token(..) | Step::Exit | Step::Error(..)) => {
                        other
                    }
                };
                feed(&mut walker, builder, whole, &shifted, &mut cursor);
                if pending_bom > 0 && matches!(shifted, Step::Enter(SyntaxKind::SOURCE_FILE)) {
                    let bom_step = Step::Token(SyntaxKind::WHITESPACE, Count::from(pending_bom));
                    pending_bom = 0;
                    feed(&mut walker, builder, whole, &bom_step, &mut cursor);
                }
            });
        }
        let mut pending = std::collections::VecDeque::from(std::mem::take(&mut walker.found));
        while let Some(expansion) = pending.pop_front() {
            builder.adopt(expansion.host);
            for argument in expansion.arguments {
                cursor.position = argument.from;
                walker.open.clear();
                walker.armed = Flag::Lowered;
                walker.held = None;
                for step in argument.steps {
                    feed(&mut walker, builder, whole, &step, &mut cursor);
                }
            }
            builder.release();
            pending.extend(walker.found.drain(..));
        }
    }
}

impl<I: ryo_language::Instruments> SyntaxPort for SyntaxRaApSyntaxAdapter<I> {
    fn source_words(&self) -> SourceWords {
        const IDENTIFIER: RustIdentifierTest = RustIdentifierTest;
        SourceWords::Declared {
            identifier: &IDENTIFIER,
            columns: RUST_SOURCE_WORD_COLUMNS,
        }
    }

    fn read(&self, text: SyntaxSource<'_>, out: &mut impl Output) -> Result<(), WalkError> {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxRaApSyntaxAdapter.read)
            )));
        self.walk_into(text, out);
        self.instruments.leave(mark, &[]);
        Ok(())
    }
}

/// Writes `step` of a tree of `text` into the table at the cursor, tracking open macro calls.
pub(super) fn feed(
    walker: &mut Walker,
    builder: &mut impl Output,
    text: RustText<'_>,
    step: &Step,
    cursor: &mut Cursor,
) {
    if let Some(each) = walker.held.as_mut() {
        let from = cursor.position;
        emit(builder, text, step, cursor);
        match *step {
            Step::Token(kind, _) if usize::from(each.depth) == 1 => {
                if from == each.start {
                    each.opening = Some(kind);
                }
                each.closing = Some(kind);
            }
            Step::Token(..) | Step::Error(..) => {}
            Step::Enter(_) => {
                each.depth = Count::from(usize::from(each.depth).saturating_add(1));
                each.closing = None;
            }
            Step::Exit => {
                each.depth = Count::from(usize::from(each.depth).saturating_sub(1));
            }
        }
        if usize::from(each.depth) == 0
            && let Some(done) = walker.held.take()
        {
            walker.open.truncate(walker.open.len().saturating_sub(1));
            if let Some(arguments) = called(&done, walker, text, cursor.position)
                && !arguments.is_empty()
            {
                walker.found.push(Expansion {
                    host: done.host,
                    arguments,
                });
            }
        }
        return;
    }
    match step {
        Step::Token(SyntaxKind::IDENT, length) => {
            walker.name_from = cursor.position;
            walker.name_to = offset(Count::from(
                usize::from(index(cursor.position)).saturating_add(usize::from(*length)),
            ));
            walker.armed = Flag::Lowered;
        }
        Step::Token(SyntaxKind::BANG, _) => {
            let call = walker
                .open
                .last()
                .is_some_and(|each| each.kind == SyntaxKind::MACRO_CALL);
            walker.armed = if call { Flag::Raised } else { Flag::Lowered };
        }
        Step::Token(SyntaxKind::WHITESPACE | SyntaxKind::COMMENT, _) | Step::Exit => {}
        Step::Enter(SyntaxKind::TOKEN_TREE) if walker.armed == Flag::Raised => {
            walker.armed = Flag::Lowered;
            let name = text
                .0
                .get(usize::from(index(walker.name_from))..usize::from(index(walker.name_to)));
            walker.held = Some(HeldMacro {
                name: MacroName(name.unwrap_or_default().into()),
                host: walker
                    .open
                    .last()
                    .map_or(Position::from(0_u32), |each| each.at),
                start: cursor.position,
                depth: Count::from(1_usize),
                opening: None,
                closing: None,
            });
            walker.open.push(Open {
                at: cursor.next,
                kind: SyntaxKind::TOKEN_TREE,
            });
            emit(builder, text, step, cursor);
            return;
        }
        Step::Enter(_) | Step::Token(..) | Step::Error(..) => walker.armed = Flag::Lowered,
    }
    match step {
        Step::Enter(kind) => walker.open.push(Open {
            at: cursor.next,
            kind: *kind,
        }),
        Step::Exit => walker.open.truncate(walker.open.len().saturating_sub(1)),
        Step::Token(..) | Step::Error(..) => {}
    }
    emit(builder, text, step, cursor);
}
