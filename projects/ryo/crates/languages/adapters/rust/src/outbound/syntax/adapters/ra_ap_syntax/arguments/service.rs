//! Macro-call argument reparsing for `ra_ap_syntax`: parses token trees as expression lists,
//! `vec!` arrays, or `matches!` patterns while preserving original file byte offsets.

use super::super::constants::{ARRAY_ROOTS, LIST_ROOTS, MATCHES, VEC};
use super::super::schemas::step_of;
use super::super::types::{
    ArgumentGrammar, ArgumentList, Cursor, HeldMacro, MacroArgument, MacroName, NodeChildren,
    RustPasses, RustText, Step, StringLiteral, Walker,
};
use crate::domain::syntax::types::OpaqueMacros;
use ra_ap_parser::{LexedStr, PrefixEntryPoint, TopEntryPoint};
use ra_ap_syntax::{Edition, SyntaxKind};
use ryo_language::{Count, Flag, KindBits, NameText, Offset, Position, PropertyId, ReportText};

/// The arguments of the call whose token tree `done` held, ending at `end` of `text`.
pub(in super::super) fn called(
    done: &HeldMacro,
    walker: &mut Walker,
    text: RustText<'_>,
    end: Offset,
) -> Option<Vec<MacroArgument>> {
    let closed = matches!(
        (done.opening?, done.closing?),
        (SyntaxKind::L_PAREN, SyntaxKind::R_PAREN)
            | (SyntaxKind::L_BRACK, SyntaxKind::R_BRACK)
            | (SyntaxKind::L_CURLY, SyntaxKind::R_CURLY)
    );
    if !closed {
        return None;
    }
    let grammar = grammar_of(&done.name, walker.opaque)?;
    let written = text
        .0
        .get(usize::from(index(done.start))..usize::from(index(end)))?;
    arguments(grammar, RustText(written), done.start, &mut walker.buffer)
}

/// The grammar the arguments of a call of the macro `name` are read by.
pub(in super::super) fn grammar_of(
    name: &MacroName,
    opaque: OpaqueMacros<'_>,
) -> Option<ArgumentGrammar> {
    if opaque.0.contains(&&**name) {
        None
    } else if **name == *VEC {
        Some(ArgumentGrammar::Vector)
    } else if **name == *MATCHES {
        Some(ArgumentGrammar::Matches)
    } else {
        Some(ArgumentGrammar::Arguments)
    }
}

/// The arguments of a call read by `grammar` from its token tree, `text`, starting at `start`.
pub(in super::super) fn arguments(
    grammar: ArgumentGrammar,
    text: RustText<'_>,
    start: Offset,
    buffer: &mut ArgumentList,
) -> Option<Vec<MacroArgument>> {
    let inside = text.0.get(1..text.0.len().checked_sub(1)?)?;
    let (opening, closing, roots) = match grammar {
        ArgumentGrammar::Arguments => ('(', ')', LIST_ROOTS.as_slice()),
        ArgumentGrammar::Vector => ('[', ']', ARRAY_ROOTS.as_slice()),
        ArgumentGrammar::Matches => {
            return matched(
                RustText(inside),
                offset(Count::from(usize::from(index(start)) + 1)),
            );
        }
    };
    buffer.0.clear();
    buffer.0.push(opening);
    buffer.0.push_str(inside);
    buffer.0.push(closing);
    let steps = read_as(RustText(&buffer.0), &TopEntryPoint::Expr)?;
    if !matches!(steps.first(), Some(Step::Enter(root)) if roots.contains(root)) {
        return None;
    }
    let found = children(&steps, start).nodes;
    Some(match grammar {
        ArgumentGrammar::Arguments => found.into_iter().map(named_value).collect(),
        ArgumentGrammar::Vector | ArgumentGrammar::Matches => found,
    })
}

/// The value of a named argument, `width = 3`; any other argument as it is.
fn named_value(argument: MacroArgument) -> MacroArgument {
    if !matches!(
        argument.steps.first(),
        Some(Step::Enter(SyntaxKind::BIN_EXPR))
    ) {
        return argument;
    }
    let NodeChildren { mut nodes, tokens } = children(&argument.steps, argument.from);
    let named = nodes.first().is_some_and(|label| {
        let mut label_tokens = label
            .steps
            .iter()
            .filter(|each| matches!(each, Step::Token(..)));
        matches!(
            label.steps.first(),
            Some(Step::Enter(SyntaxKind::PATH_EXPR))
        ) && matches!(label_tokens.next(), Some(Step::Token(SyntaxKind::IDENT, _)))
            && label_tokens.next().is_none()
    });
    if named && nodes.len() == 2 && tokens == [SyntaxKind::EQ] {
        nodes.pop().unwrap_or(argument)
    } else {
        argument
    }
}

/// The direct children of the node whose steps are `steps`, starting at `from`.
fn children(steps: &[Step], from: Offset) -> NodeChildren {
    let mut found = NodeChildren::default();
    let (mut at, mut depth, mut begun, mut begun_at) =
        (usize::from(index(from)), 0_usize, 0_usize, from);
    for (place, step) in steps.iter().enumerate() {
        match step {
            Step::Enter(_) => {
                depth += 1;
                if depth == 2 {
                    (begun, begun_at) = (place, offset(Count::from(at)));
                }
            }
            Step::Exit => {
                if depth == 2 {
                    found.nodes.push(MacroArgument {
                        from: begun_at,
                        steps: steps.get(begun..=place).unwrap_or_default().to_vec(),
                    });
                }
                depth = depth.saturating_sub(1);
            }
            Step::Token(kind, length) => {
                if depth == 1 && !kind.is_trivia() {
                    found.tokens.push(*kind);
                }
                at += usize::from(*length);
            }
            Step::Error(..) => {}
        }
    }
    found
}

/// The arguments of `matches!` in the text between its delimiters, starting at `start`.
fn matched(text: RustText<'_>, start: Offset) -> Option<Vec<MacroArgument>> {
    let lexed = LexedStr::new(Edition::CURRENT, text.0);
    if lexed.errors().next().is_some() {
        return None;
    }
    let output = PrefixEntryPoint::Expr.parse(&lexed.to_input(Edition::CURRENT));
    let taken = output.iter().try_fold(0_usize, |taken, step| match step {
        ra_ap_parser::Step::Token { n_input_tokens, .. } => {
            Some(taken + usize::from(n_input_tokens))
        }
        ra_ap_parser::Step::FloatSplit { .. } => Some(taken + 1),
        ra_ap_parser::Step::Error { .. } => None,
        ra_ap_parser::Step::Enter { .. } | ra_ap_parser::Step::Exit => Some(taken),
    })?;
    let significant: Vec<usize> = (0..lexed.len())
        .filter(|each| !lexed.kind(*each).is_trivia())
        .collect();
    let expression = significant.get(..taken)?;
    if expression.is_empty() || lexed.kind(*significant.get(taken)?) != SyntaxKind::COMMA {
        return None;
    }
    let mut rest = significant.get(taken + 1..)?;
    if let [before @ .., last] = rest
        && lexed.kind(*last) == SyntaxKind::COMMA
    {
        rest = before;
    }
    let (pattern, guard) = match rest
        .iter()
        .position(|each| lexed.kind(*each) == SyntaxKind::IF_KW)
    {
        Some(at) => (rest.get(..at)?, Some(rest.get(at + 1..)?)),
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
            let (from, to) = (
                lexed.text_start(*tokens.first()?),
                lexed.text_range(*tokens.last()?).end,
            );
            Some(MacroArgument {
                from: offset(Count::from(usize::from(index(start)) + from)),
                steps: read_as(RustText(text.0.get(from..to)?), &entry)?,
            })
        })
        .collect()
}

/// The steps of `text` read as `entry`, with no error; nothing when it is not all one of them.
fn read_as(text: RustText<'_>, entry: &TopEntryPoint) -> Option<Vec<Step>> {
    read_fragment(text, entry, |step| {
        if matches!(step, Step::Error(..) | Step::Enter(SyntaxKind::ERROR)) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    })
}

/// Parses `text` as `entry` and verifies no step triggers `invalid` and the whole text was consumed.
pub(in super::super) fn read_fragment(
    text: RustText<'_>,
    entry: &TopEntryPoint,
    invalid: impl Fn(&Step) -> Flag,
) -> Option<Vec<Step>> {
    let lexed = LexedStr::new(Edition::CURRENT, text.0);
    if lexed.errors().next().is_some() {
        return None;
    }
    let output = {
        let input = lexed.to_input(Edition::CURRENT);
        entry.parse(&input)
    };
    let mut steps = Vec::new();
    let whole = lexed.intersperse_trivia(&output, &mut |step| steps.push(step_of(step)));
    let clean = !steps.iter().any(|step| invalid(step) == Flag::Raised);
    (clean && whole).then_some(steps)
}

/// The text index an offset stands for.
pub(in super::super) fn index(offset_val: Offset) -> Count {
    Count::from(usize::try_from(u32::from(offset_val)).unwrap_or(usize::MAX))
}

/// The offset a text index stands for.
pub(in super::super) fn offset(index_val: Count) -> Offset {
    Offset::from(u32::try_from(usize::from(index_val)).unwrap_or(u32::MAX))
}

/// Sink receiving preorder syntax events from a parser walk.
pub(in super::super) trait Output {
    /// Opens a syntax node of `kind` at `start`.
    fn enter(&mut self, kind: KindBits, start: Offset);

    /// Closes the open syntax node at `end`.
    fn leave(&mut self, end: Offset);

    /// Emit a token with its original literal when string decoding is needed.
    fn token(
        &mut self,
        kind: KindBits,
        start: Offset,
        end: Offset,
        literal: Option<StringLiteral<'_>>,
    );

    /// Records a scalar string property on the open node.
    fn property(&mut self, key: PropertyId, value: NameText<'_>);

    /// Formats a scalar property directly onto the open node.
    ///
    /// # Errors
    ///
    /// Returns any formatting error raised by `value`.
    fn formatted(&mut self, key: PropertyId, value: std::fmt::Arguments<'_>) -> std::fmt::Result;

    /// Records a parser diagnostic over `start..end`.
    fn diagnostic(&mut self, message: ReportText<'_>, start: Offset, end: Offset);

    /// Reopens `host` for appended macro expansion trees.
    fn adopt(&mut self, host: Position);

    /// Closes the current macro adoption block.
    fn release(&mut self);
}

/// Advance the parser walker through a source step or a reparsed argument step.
pub(in super::super) trait ArgumentStep {
    /// Write the step and queue any nested expansions discovered at this cursor.
    fn feed(
        &mut self,
        builder: &mut impl Output,
        text: RustText<'_>,
        step: &Step,
        cursor: &mut Cursor,
    );
}

/// Publish all queued macro arguments and nested expansions in FIFO order.
pub(in super::super) trait ArgumentExpansion {
    /// Publish all queued macro arguments and nested expansions in FIFO order.
    fn expand_arguments(
        &self,
        whole: RustText<'_>,
        builder: &mut impl Output,
        walker: &mut Walker,
        cursor: &mut Cursor,
    );
}

impl<I: ryo_language::Instruments> ArgumentExpansion for RustPasses<I> {
    fn expand_arguments(
        &self,
        whole: RustText<'_>,
        builder: &mut impl Output,
        walker: &mut Walker,
        cursor: &mut Cursor,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RustPasses.expand_arguments)
            )));
        let mut pending = std::collections::VecDeque::from(std::mem::take(&mut walker.found));
        while let Some(expansion) = pending.pop_front() {
            builder.adopt(expansion.host);
            for argument in expansion.arguments {
                cursor.position = argument.from;
                walker.open.clear();
                walker.armed = Flag::Lowered;
                walker.held = None;
                for step in argument.steps {
                    walker.feed(builder, whole, &step, cursor);
                }
            }
            builder.release();
            pending.extend(walker.found.drain(..));
        }
        self.instruments.leave(mark, &[]);
    }
}
