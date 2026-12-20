//! Locate macro arguments on the live syntax tree and visit them in FIFO order.
use super::super::constants::BOM;
use super::super::constants::{ARRAY_ROOTS, LIST_ROOTS, MATCHES, VEC};
use super::super::types::MacroArgument;
use super::super::types::{ParseStatus, ParsedRust};
use super::RustPassesReader;
use crate::domain::syntax::types::LexemeText;
use ra_ap_parser::StrStep;
use ra_ap_parser::{LexedStr, PrefixEntryPoint, Step as RaApParserStep, TopEntryPoint};
use ra_ap_syntax::SyntaxTreeBuilder;
use ra_ap_syntax::{Edition, NodeOrToken, SyntaxKind, SyntaxNode};
use ryo_language::Count;
use ryo_language::connection::errors::WalkError;
use ryo_language::{Instruments, PointName};
use ryo_language::{NameText, Offset, Position, TreeReadServicePort as TreeRead};

/// Build live Rust roots and discover valid macro argument trees.
pub(super) trait ParseServicePort {
    /// Parse one entry point, reporting diagnostics only for the source file.
    fn parse(&mut self, text: LexemeText<'_>, entry: &TopEntryPoint, bom: Count) -> ParsedRust;
    /// Queue valid arguments for one host.
    fn discover(&mut self, call: &SyntaxNode, source: LexemeText<'_>, host: Position, base: Offset);
    /// Split the expression, pattern and optional guard of a matches invocation.
    fn matched(
        &mut self,
        text: LexemeText<'_>,
        start: Offset,
        host: Position,
    ) -> Option<Vec<MacroArgument>>;
    /// Require a clean argument parse.
    fn read_as(&mut self, text: LexemeText<'_>, entry: &TopEntryPoint) -> Option<SyntaxNode>;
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
        let mut builder = SyntaxTreeBuilder::default();
        let whole = lexed.intersperse_trivia(&output, &mut |step| match step {
            StrStep::Enter { kind } => {
                builder.start_node(kind);
                if bom > 0 && kind == SyntaxKind::SOURCE_FILE {
                    builder.token(SyntaxKind::WHITESPACE, BOM);
                }
            }
            StrStep::Token {
                kind,
                text: spelling,
            } => builder.token(kind, spelling),
            StrStep::Exit => builder.finish_node(),
            StrStep::Error { msg, pos } => report(
                NameText::from(msg),
                offset(Count::from(pos)),
                offset(Count::from(pos)),
            ),
        });
        debug_assert!(whole, "top-level parsers consume the entire input");
        ParsedRust {
            root: builder.finish().syntax_node(),
            status,
        }
    }

    fn discover(
        &mut self,
        call: &SyntaxNode,
        source: LexemeText<'_>,
        host: Position,
        base: Offset,
    ) {
        let Some(tree) = call
            .children()
            .find(|node| node.kind() == SyntaxKind::TOKEN_TREE)
        else {
            return;
        };
        let Some(path) = call.children().find(|node| node.kind() == SyntaxKind::PATH) else {
            return;
        };
        let Some(token) = path.last_token() else {
            return;
        };
        let name = token.text();
        if self.opaque.0.contains(&name) {
            return;
        }
        let relative = tree.text_range().start() - call.text_range().start();
        let from = usize::from(relative);
        let Some(text) = source
            .0
            .get(from..from + usize::from(tree.text_range().len()))
        else {
            return;
        };
        if !matches!(
            (text.as_bytes().first(), text.as_bytes().last()),
            (Some(b'('), Some(b')')) | (Some(b'['), Some(b']')) | (Some(b'{'), Some(b'}'))
        ) {
            return;
        }
        let Some(inside) = text.get(1..text.len() - 1) else {
            return;
        };
        let start = u32::from(base) + u32::from(relative);
        if name == MATCHES {
            if let Some(pieces) = self.matched(LexemeText(inside), Offset::from(start + 1), host) {
                self.pending.extend(pieces);
            }
            return;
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
        let Some(root) = self.read_as(LexemeText(input), &TopEntryPoint::Expr) else {
            return;
        };
        if !roots.contains(&root.kind()) {
            return;
        }
        for child in root.children() {
            let node = if name == VEC {
                child
            } else {
                named_value(child)
            };
            self.pending.push_back(MacroArgument {
                host,
                base: Offset::from(start + u32::from(node.text_range().start())),
                node,
            });
        }
    }

    /// Split matches! at its top-level expression, pattern and optional guard.
    fn matched(
        &mut self,
        text: LexemeText<'_>,
        start: Offset,
        host: Position,
    ) -> Option<Vec<MacroArgument>> {
        let lexed = LexedStr::new(Edition::CURRENT, text.0);
        if lexed.errors().next().is_some() {
            return None;
        }
        let output = PrefixEntryPoint::Expr.parse(&lexed.to_input(Edition::CURRENT));
        let taken = output.iter().try_fold(0_usize, |taken, step| match step {
            RaApParserStep::Token { n_input_tokens, .. } => {
                Some(taken + usize::from(n_input_tokens))
            }
            RaApParserStep::FloatSplit { .. } => Some(taken + 1),
            RaApParserStep::Error { .. } => None,
            RaApParserStep::Enter { .. } | RaApParserStep::Exit => Some(taken),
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
                let from = lexed.text_start(*tokens.first()?);
                let to = lexed.text_range(*tokens.last()?).end;
                let Ok(relative) = u32::try_from(from) else {
                    return None;
                };
                Some(MacroArgument {
                    host,
                    base: Offset::from(u32::from(start) + relative),
                    node: self.read_as(LexemeText(text.0.get(from..to)?), &entry)?,
                })
            })
            .collect()
    }

    /// Refuse incomplete syntax instead of publishing partial macro arguments.
    fn read_as(&mut self, text: LexemeText<'_>, entry: &TopEntryPoint) -> Option<SyntaxNode> {
        let ParsedRust { root, status } = self.parse(text, entry, Count::from(0_usize));
        (status == ParseStatus::Clean
            && !root
                .descendants()
                .any(|node| node.kind() == SyntaxKind::ERROR))
        .then_some(root)
    }
}
/// A named argument contributes only its right-hand value.
fn named_value(node: SyntaxNode) -> SyntaxNode {
    if node.kind() == SyntaxKind::BIN_EXPR {
        let mut children = node.children();
        let mut operators = node
            .children_with_tokens()
            .filter_map(NodeOrToken::into_token)
            .filter(|token| !token.kind().is_trivia());
        if let (Some(label), Some(value), None) =
            (children.next(), children.next(), children.next())
            && label.kind() == SyntaxKind::PATH_EXPR
            && label.first_token().is_some_and(|token| {
                token.kind() == SyntaxKind::IDENT && token.text_range() == label.text_range()
            })
            && operators
                .next()
                .is_some_and(|token| token.kind() == SyntaxKind::EQ)
            && operators.next().is_none()
        {
            return value;
        }
    }
    node
}

/// A source or a macro argument must be complete before the next root opens.
pub(super) trait SegmentServicePort {
    /// Complete a live root before opening the next segment.
    fn segment(
        &mut self,
        root: SyntaxNode,
        text: LexemeText<'_>,
        base: Offset,
        host: Option<Position>,
    );
}
/// Project the live parsed argument roots in discovery order.
pub(in super::super) trait ArgumentExpansionServicePort {
    /// Publish the FIFO of embedded roots.
    fn expand_arguments(&mut self, whole: LexemeText<'_>) -> Result<(), WalkError>;
}
impl<I: Instruments, T, D> ArgumentExpansionServicePort for RustPassesReader<'_, I, T, D>
where
    Self: SegmentServicePort,
{
    fn expand_arguments(&mut self, whole: LexemeText<'_>) -> Result<(), WalkError> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RustPassesReader.expand_arguments)
        )));
        while let Some(argument) = self.pending.pop_front() {
            let start = usize::try_from(u32::from(argument.base))
                .map_err(|_overflow| WalkError::Library)?;
            let length = usize::from(argument.node.text_range().len());
            let text = whole
                .0
                .get(start..start + length)
                .ok_or(WalkError::Library)?;
            self.segment(
                argument.node,
                LexemeText(text),
                argument.base,
                Some(argument.host),
            );
        }
        self.instruments.leave(mark, &[]);
        Ok(())
    }
}
