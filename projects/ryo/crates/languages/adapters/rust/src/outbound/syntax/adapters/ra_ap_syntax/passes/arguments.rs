//! Locate macro arguments on the live syntax tree and visit them in FIFO order.
use super::super::constants::{ARRAY_ROOTS, LIST_ROOTS, MATCHES, VEC};
use super::super::types::{Event, Step};
use super::super::types::{MacroArgument, MacroFailure, SegmentHost};
use super::super::types::{ParseStatus, ParsedRust};
use super::RustPassesReader;
use crate::domain::numeric_literals::types::DecodedNumber;
use crate::domain::syntax::types::LexemeText;
use crate::domain::syntax::types::MacroCall;
use ra_ap_parser::StrStep;
use ra_ap_parser::{LexedStr, PrefixEntryPoint, Step as RaApParserStep, TopEntryPoint};
use ra_ap_syntax::{Edition, SyntaxKind};
use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::connection::errors::WalkError;
use ryo_language::{Instruments, PointName};
use ryo_language::{NameText, Offset, Position, TreeReadServicePort as TreeRead};
use std::borrow::Cow;

/// Build live Rust roots and discover valid macro argument trees.
pub(super) trait ParseServicePort {
    /// Parse one entry point, reporting diagnostics only for the source file.
    fn parse(&mut self, text: LexemeText<'_>, entry: &TopEntryPoint, bom: Count) -> ParsedRust;
    /// Queue valid arguments for one host.
    fn expand(&mut self, call: MacroCall, source: LexemeText<'_>) -> Result<(), MacroFailure>
    where
        Self: SegmentServicePort;
    /// Split the expression, pattern and optional guard of a matches invocation.
    fn matched(
        &mut self,
        text: LexemeText<'_>,
        start: Offset,
    ) -> Result<Vec<MacroArgument>, MacroFailure>;
    /// Require a clean argument parse.
    fn read_as(
        &mut self,
        text: LexemeText<'_>,
        entry: &TopEntryPoint,
    ) -> Result<Vec<Event>, MacroFailure>;
}
impl<I, T: TreeRead, D> ParseServicePort for RustPassesReader<'_, I, T, D> {
    /// Keep the parser's original diagnostic order, including lexer ranges.
    fn parse(&mut self, text: LexemeText<'_>, entry: &TopEntryPoint, bom: Count) -> ParsedRust {
        let mut status = ParseStatus::Clean;
        let bom = usize::from(bom);
        let mut report = |message: NameText<'_>, start: Offset, end: Offset| {
            status = ParseStatus::Recovered;
            if matches!(entry, TopEntryPoint::SourceFile) {
                self.writer.diagnose(start, end, message);
            }
        };
        let lexed = LexedStr::new(Edition::CURRENT, text.0);
        let output = entry.parse(&lexed.to_input(Edition::CURRENT));
        let offset =
            |at: Count| Offset::from(u32::try_from(usize::from(at) + bom).unwrap_or(u32::MAX));
        for (error, message) in lexed.errors() {
            let range = lexed.text_range(error);
            report(
                NameText::from(message),
                offset(Count::from(range.start)),
                offset(Count::from(range.end)),
            );
        }
        // Retain only the compact event stream through the two projections.
        // No Parse or syntax root escapes to a background destructor.
        let mut events = Vec::with_capacity(lexed.len());
        let mut cursor = 0_u32;
        let whole = lexed.intersperse_trivia(&output, &mut |step| match step {
            StrStep::Enter { kind } => {
                events.push(Event {
                    offset: Offset::from(cursor),
                    step: Step::Enter(kind),
                });
                if bom > 0 && kind == SyntaxKind::SOURCE_FILE {
                    events.push(Event {
                        offset: Offset::from(cursor),
                        step: Step::Token(SyntaxKind::WHITESPACE),
                    });
                    cursor = u32::try_from(bom).unwrap_or(u32::MAX);
                }
            }
            StrStep::Token {
                kind,
                text: spelling,
            } => {
                events.push(Event {
                    offset: Offset::from(cursor),
                    step: Step::Token(kind),
                });
                cursor += u32::try_from(spelling.len()).unwrap_or(u32::MAX);
            }
            StrStep::Exit => events.push(Event {
                offset: Offset::from(cursor),
                step: Step::Exit,
            }),
            StrStep::Error { msg, pos } => report(
                NameText::from(msg),
                offset(Count::from(pos)),
                offset(Count::from(pos)),
            ),
        });
        debug_assert!(whole, "top-level parsers consume the entire input");
        ParsedRust { events, status }
    }

    fn expand(&mut self, call: MacroCall, source: LexemeText<'_>) -> Result<(), MacroFailure>
    where
        Self: SegmentServicePort,
    {
        let name = slice(source, call.name)?.0;
        let text = slice(source, call.tree)?.0;
        let host = call.host;
        let start = u32::from(call.tree.start);
        if !matches!(
            (text.as_bytes().first(), text.as_bytes().last()),
            (Some(b'('), Some(b')')) | (Some(b'['), Some(b']')) | (Some(b'{'), Some(b'}'))
        ) {
            return Err(MacroFailure::Syntax);
        }
        let inside = text.get(1..text.len() - 1).ok_or(MacroFailure::Range)?;
        if name == MATCHES {
            // Validate every part before committing the first segment.
            for piece in self.matched(LexemeText(inside), Offset::from(start + 1))? {
                self.segment(
                    Cow::Owned(piece.events),
                    source,
                    piece.base,
                    SegmentHost::Macro(host),
                );
            }
            return Ok(());
        }
        let (open, close, roots) = if name == VEC {
            ('[', ']', ARRAY_ROOTS.as_slice())
        } else {
            ('(', ')', LIST_ROOTS.as_slice())
        };
        let wrapped;
        let input = if text.starts_with(open) {
            text
        } else {
            wrapped = format!("{open}{inside}{close}");
            &wrapped
        };
        let events = self.read_as(LexemeText(input), &TopEntryPoint::Expr)?;
        if !matches!(events.first().ok_or(MacroFailure::Range)?.step, Step::Enter(kind) if roots.contains(&kind))
        {
            return Err(MacroFailure::Syntax);
        }
        for child in children(&events) {
            let node = if name == VEC {
                child
            } else {
                named_value(child)
            };
            self.segment(
                Cow::Borrowed(node),
                source,
                Offset::from(start + u32::from(node.first().ok_or(MacroFailure::Range)?.offset)),
                SegmentHost::Macro(host),
            );
        }
        Ok(())
    }

    /// Split matches! at its top-level expression, pattern and optional guard.
    fn matched(
        &mut self,
        text: LexemeText<'_>,
        start: Offset,
    ) -> Result<Vec<MacroArgument>, MacroFailure> {
        let lexed = LexedStr::new(Edition::CURRENT, text.0);
        if lexed.errors().next().is_some() {
            return Err(MacroFailure::Syntax);
        }
        let output = PrefixEntryPoint::Expr.parse(&lexed.to_input(Edition::CURRENT));
        let taken = output
            .iter()
            .try_fold(0_usize, |taken, step| match step {
                RaApParserStep::Token { n_input_tokens, .. } => {
                    Some(taken + usize::from(n_input_tokens))
                }
                RaApParserStep::FloatSplit { .. } => Some(taken + 1),
                RaApParserStep::Error { .. } => None,
                RaApParserStep::Enter { .. } | RaApParserStep::Exit => Some(taken),
            })
            .ok_or(MacroFailure::Syntax)?;
        let significant: Vec<usize> = (0..lexed.len())
            .filter(|each| !lexed.kind(*each).is_trivia())
            .collect();
        let expression = significant.get(..taken).ok_or(MacroFailure::Range)?;
        if expression.is_empty()
            || lexed.kind(*significant.get(taken).ok_or(MacroFailure::Range)?) != SyntaxKind::COMMA
        {
            return Err(MacroFailure::Syntax);
        }
        let mut rest = significant.get(taken + 1..).ok_or(MacroFailure::Range)?;
        if let [before @ .., last] = rest
            && lexed.kind(*last) == SyntaxKind::COMMA
        {
            rest = before;
        }
        let (pattern, guard) = match rest
            .iter()
            .position(|each| lexed.kind(*each) == SyntaxKind::IF_KW)
        {
            Some(at) => (
                rest.get(..at).ok_or(MacroFailure::Range)?,
                Some(rest.get(at + 1..).ok_or(MacroFailure::Range)?),
            ),
            None => (rest, None),
        };
        let mut pieces = vec![
            (expression, TopEntryPoint::Expr),
            (pattern, TopEntryPoint::Pattern),
        ];
        pieces.extend(guard.map(|guard_tokens| (guard_tokens, TopEntryPoint::Expr)));
        pieces
            .into_iter()
            .map(|(tokens, entry)| {
                let from = lexed.text_start(*tokens.first().ok_or(MacroFailure::Range)?);
                let to = lexed
                    .text_range(*tokens.last().ok_or(MacroFailure::Range)?)
                    .end;
                let Ok(relative) = u32::try_from(from) else {
                    return Err(MacroFailure::Syntax);
                };
                Ok(MacroArgument {
                    base: Offset::from(u32::from(start) + relative),
                    events: self.read_as(
                        LexemeText(text.0.get(from..to).ok_or(MacroFailure::Range)?),
                        &entry,
                    )?,
                })
            })
            .collect()
    }

    /// Refuse incomplete syntax instead of publishing partial macro arguments.
    fn read_as(
        &mut self,
        text: LexemeText<'_>,
        entry: &TopEntryPoint,
    ) -> Result<Vec<Event>, MacroFailure> {
        let ParsedRust { events, status } = self.parse(text, entry, Count::from(0_usize));
        (status == ParseStatus::Clean
            && !events
                .iter()
                .any(|event| event.step == Step::Enter(SyntaxKind::ERROR)))
        .then_some(events)
        .ok_or(MacroFailure::Syntax)
    }
}

/// Yield each direct node child as a balanced slice of parser events.
fn children(events: &[Event]) -> impl Iterator<Item = &[Event]> {
    let mut depth = 0_usize;
    let mut start = 0;
    events
        .iter()
        .enumerate()
        .skip(1)
        .map_while(move |(index, event)| {
            match event.step {
                Step::Enter(_) => {
                    if depth == 0 {
                        start = index;
                    }
                    depth += 1;
                }
                Step::Exit => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return Some(events.get(start..=index));
                    }
                }
                Step::Token(_) => {}
            }
            Some(None)
        })
        .flatten()
}

/// Borrow a macro name or delimited argument list at its original byte offsets.
pub(super) fn slice(
    source: LexemeText<'_>,
    span: ByteSpan,
) -> Result<LexemeText<'_>, MacroFailure> {
    let start = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
    let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
    source
        .0
        .get(start..end)
        .map(LexemeText)
        .ok_or(MacroFailure::Range)
}

/// Locate the macro name and delimiters before releasing the current stream.
pub(super) fn invocation(
    events: &[Event],
    host: Position,
    base: Offset,
) -> Result<MacroCall, MacroFailure> {
    let origin = u32::from(events.first().ok_or(MacroFailure::Syntax)?.offset);
    let absolute = |offset: Offset| Offset::from(u32::from(base) + (u32::from(offset) - origin));
    let mut nodes = children(events);
    let path = nodes.find(
        |node| matches!(node.first(), Some(event) if event.step == Step::Enter(SyntaxKind::PATH)),
    ).ok_or(MacroFailure::Syntax)?;
    let tree = nodes.find(|node| matches!(node.first(), Some(event) if event.step == Step::Enter(SyntaxKind::TOKEN_TREE))).ok_or(MacroFailure::Syntax)?;
    let token = path
        .iter()
        .rev()
        .find(|event| matches!(event.step, Step::Token(_)))
        .ok_or(MacroFailure::Syntax)?;
    Ok(MacroCall {
        host,
        name: ByteSpan {
            start: absolute(token.offset),
            end: absolute(path.last().ok_or(MacroFailure::Syntax)?.offset),
        },
        tree: ByteSpan {
            start: absolute(tree.first().ok_or(MacroFailure::Syntax)?.offset),
            end: absolute(tree.last().ok_or(MacroFailure::Syntax)?.offset),
        },
    })
}

/// A named argument contributes only its right-hand value.
fn named_value(node: &[Event]) -> &[Event] {
    if matches!(node.first(),Some(event) if event.step == Step::Enter(SyntaxKind::BIN_EXPR)) {
        let mut nodes = children(node);
        if let (Some(label), Some(value), None) = (nodes.next(), nodes.next(), nodes.next())
            && matches!(label.first(),Some(event) if event.step == Step::Enter(SyntaxKind::PATH_EXPR))
            && label
                .iter()
                .filter_map(|event| match event.step {
                    Step::Token(kind) => Some(kind),
                    Step::Enter(_) | Step::Exit => None,
                })
                .eq([SyntaxKind::IDENT])
            && node
                .get(1 + label.len()..node.len() - 1 - value.len())
                .is_some_and(|between| {
                    between
                        .iter()
                        .filter_map(|event| match event.step {
                            Step::Token(kind) if !kind.is_trivia() => Some(kind),
                            Step::Enter(_) | Step::Token(_) | Step::Exit => None,
                        })
                        .eq([SyntaxKind::EQ])
                })
        {
            return value;
        }
    }
    node
}

/// A source or a macro argument must be complete before the next root opens.
pub(super) trait SegmentServicePort {
    /// Publish scalar properties while the literal node is open.
    fn number(&mut self, literal: DecodedNumber<'_>);
    /// Complete the requested token suffix for a closed segment.
    fn tokens(&mut self, events: impl Iterator<Item = Event>, first: Position);
    /// Complete a live root before opening the next segment.
    fn segment(
        &mut self,
        events: Cow<'_, [Event]>,
        whole: LexemeText<'_>,
        base: Offset,
        host: SegmentHost,
    );
}
/// Project the live parsed argument roots in discovery order.
pub(in super::super) trait ArgumentExpansionServicePort {
    /// Publish the FIFO of embedded roots.
    fn expand_arguments(&mut self, whole: LexemeText<'_>) -> Result<(), WalkError>;
}
impl<I: Instruments, T, D> ArgumentExpansionServicePort for RustPassesReader<'_, I, T, D>
where
    Self: SegmentServicePort + ParseServicePort,
{
    fn expand_arguments(&mut self, whole: LexemeText<'_>) -> Result<(), WalkError> {
        if self.scratch.pending.is_empty() {
            return Ok(());
        }
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RustPassesReader.expand_arguments)
        )));
        while let Some(call) = self.scratch.pending.pop_front() {
            let _accepted = self.expand(call, whole);
        }
        self.instruments.leave(mark, &[]);
        Ok(())
    }
}
