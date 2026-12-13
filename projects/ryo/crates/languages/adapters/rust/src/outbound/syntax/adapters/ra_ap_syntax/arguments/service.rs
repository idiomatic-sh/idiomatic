//! Macro-call argument reparsing for `ra_ap_syntax`: parses token trees as expression lists,
//! `vec!` arrays, or `matches!` patterns while preserving original file byte offsets.

use super::super::constants::{ARRAY_ROOTS, LIST_ROOTS, MATCHES, VEC};
use super::super::schemas::step_of;
use super::super::types::{
    ArgumentGrammar, ArgumentList, Cursor, Expansion, HeldMacro, MacroArgument, MacroName,
    NodeChildren, Open, RustText, Step, Walker,
};

use crate::outbound::syntax::interface::Output;
use crate::outbound::syntax::types::OpaqueMacros;
use ra_ap_parser::{LexedStr, PrefixEntryPoint, TopEntryPoint};
use ra_ap_syntax::{Edition, SyntaxKind};
use ryo_language::{Count, Flag, Offset, Position};

/// Recognize macro calls and drive the expansion queue using one event encoder.
#[derive(Debug)]
pub(crate) struct RustArgumentsService<I, E> {
    /// The names skipped by the expansion pass.
    opaque: OpaqueMacros<'static>,
    /// Both passes emit the same token representation.
    emitter: E,
    /// Expansion measurements.
    instruments: I,
}
impl<I: ryo_language::Instruments, E: Emit> RustArgumentsService<I, E> {
    /// Bind the macro policy at the syntax adapter factory.
    pub(crate) const fn new(opaque: OpaqueMacros<'static>, emitter: E, instruments: I) -> Self {
        Self {
            opaque,
            emitter,
            instruments,
        }
    }
    /// The arguments of the call whose token tree `done` held, ending at `end` of `text`.
    fn called(
        &self,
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
        let grammar = grammar_of(&done.name, self.opaque)?;
        let written = text
            .0
            .get(usize::from(index(done.start))..usize::from(index(end)))?;
        arguments(grammar, RustText(written), done.start, &mut walker.buffer)
    }
}
/// The grammar the arguments of a call of the macro `name` are read by.
fn grammar_of(name: &MacroName, opaque: OpaqueMacros<'_>) -> Option<ArgumentGrammar> {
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
fn arguments(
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
fn read_fragment(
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
fn index(offset_val: Offset) -> Count {
    Count::from(usize::try_from(u32::from(offset_val)).unwrap_or(usize::MAX))
}

/// The offset a text index stands for.
fn offset(index_val: Count) -> Offset {
    Offset::from(u32::try_from(usize::from(index_val)).unwrap_or(u32::MAX))
}

/// Advance the parser walker through a source step or a reparsed argument step.
pub(crate) trait ArgumentStep {
    /// Write the step and queue any nested expansions discovered at this cursor.
    fn feed(
        &self,
        walker: &mut Walker,
        builder: &mut impl Output,
        text: RustText<'_>,
        step: &Step,
        cursor: &mut Cursor,
    );
    /// Publish all queued macro arguments and nested expansions in FIFO order.
    fn expand_arguments(
        &self,
        whole: RustText<'_>,
        builder: &mut impl Output,
        walker: &mut Walker,
        cursor: &mut Cursor,
    );
}

impl<I: ryo_language::Instruments, E: Emit> ArgumentStep for RustArgumentsService<I, E> {
    fn feed(
        &self,
        walker: &mut Walker,
        builder: &mut impl Output,
        text: RustText<'_>,
        step: &Step,
        cursor: &mut Cursor,
    ) {
        if let Some(each) = walker.held.as_mut() {
            let from = cursor.position;
            self.emitter.emit(builder, text, step, cursor);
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
                if let Some(arguments) = self.called(&done, walker, text, cursor.position)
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
                    // A missing spelling still permits the generic argument grammar,
                    // but cannot select a named built-in such as vec! or matches!.
                    name: match name {
                        Some(spelling) => MacroName(spelling.into()),
                        None => MacroName::default(),
                    },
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
                self.emitter.emit(builder, text, step, cursor);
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
        self.emitter.emit(builder, text, step, cursor);
    }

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
                    self.feed(walker, builder, whole, &step, cursor);
                }
            }
            builder.release();
            pending.extend(walker.found.drain(..));
        }
        self.instruments.leave(mark, &[]);
    }
}
/// Write one parser step at the cursor.
pub(crate) trait Emit {
    /// Write one node, token or diagnostic and advance the cursor.
    fn emit(&self, builder: &mut impl Output, text: RustText<'_>, step: &Step, cursor: &mut Cursor);
}
