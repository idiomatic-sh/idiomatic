//! The stateful `Writer` driving `cssparser`'s stylesheet and rule-body parsers into `Out`.

use super::super::schemas::{decoded_text, error_message, met, pieces, token_kind};
use super::super::types::{
    ByteIndex, CssText, Met, Pieces, Recovered, RecoveryList, TargetMatch, TargetScratch,
};
use super::{Out, closer, place, recovered_start, target};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{OpenClosing, OpenFrame, TextBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use cssparser::{ParseError, Parser, RuleBodyParser, StyleSheetParser};
use ryo_language::{Count, NameText, Offset, ReportText, SourcePath};

/// The writer of the tree: the library's callbacks, and the tokens between them.
pub(in super::super) struct Writer<'t, 's, O: Out> {
    /// The tree, which every node and token is written through.
    pub(in super::super) out: O,
    /// The text the parser reads: the file after its byte order mark, up to its first byte that is not UTF-8.
    pub(in super::super) text: CssText<'t>,
    /// Where the file is, from the root of the run: what its urls are resolved against.
    pub(in super::super) location: SourcePath<'t>,
    /// Where `text` starts in the file.
    pub(in super::super) base: ByteIndex,
    /// How far into `text` the tokens are written.
    pub(in super::super) written: ByteIndex,
    /// Where the last component value the parse met ends: where a node that ends at its content ends.
    pub(in super::super) content_end: ByteIndex,
    /// The nodes open, the stylesheet first (reused across files).
    pub(in super::super) open: &'s mut Vec<OpenFrame>,
    /// Reusable diagnostic text buffer.
    pub(in super::super) error_text: &'s mut TextBuffer,
    /// Reusable URL / import target resolution scratch.
    pub(in super::super) targets: TargetScratch<'s>,
}

impl<O: Out> Writer<'_, '_, O> {
    /// The offset in the file of a place of `text`.
    pub(in super::super) fn offset(&self, at: ByteIndex) -> Offset {
        Offset::from(u32::try_from(self.base.0 + at.0).unwrap_or(u32::MAX))
    }

    /// Writes one token of `kind` from `start` to `end` of `text`, with the text the library decoded from it.
    pub(in super::super) fn put(
        &mut self,
        kind: Kind,
        start: ByteIndex,
        end: ByteIndex,
        decoded: Option<NameText<'_>>,
    ) {
        let (from, to) = (self.offset(start), self.offset(end));
        self.out.token(kind, from, to, decoded);
    }

    /// Writes every token the library's tokenizer reads of the text `parser` reads, `shift` bytes into `text`, those inside the
    /// blocks it opens too, up to `limit`, and answers where the last one ends.
    pub(in super::super) fn tokens(
        &mut self,
        parser: &mut Parser<'_>,
        shift: ByteIndex,
        limit: ByteIndex,
    ) -> ByteIndex {
        let mut last = ByteIndex(shift.0 + place(parser).0);
        loop {
            let start = ByteIndex(shift.0 + place(parser).0);
            if start >= limit {
                return last;
            }
            let Ok(token) = parser.next_including_whitespace_and_comments().cloned() else {
                return last;
            };
            let end = ByteIndex(shift.0 + place(parser).0);
            let kind = token_kind(&token);
            let pointed = target(parser, &token, self.location, &mut self.targets);
            match (pieces(&token), pointed) {
                (Pieces::TwoDelims, _) => {
                    let middle = ByteIndex(start.0 + 1);
                    self.put(kind, start, middle, None);
                    self.put(kind, middle, end, None);
                }
                (Pieces::Whole, TargetMatch::Found) => {
                    let (from, to) = (self.offset(start), self.offset(end));
                    self.out.token(
                        kind,
                        from,
                        to,
                        Some(NameText::from(self.targets.resolved_text.0.as_str())),
                    );
                }
                (Pieces::Whole, TargetMatch::None) => {
                    self.put(kind, start, end, decoded_text(&token));
                }
            }
            last = end;
            if let Some(closing) = closer(kind) {
                let mut inside = None;
                let nested: Result<(), ParseError<()>> = parser.parse_nested_block(|inner| {
                    inside = Some(self.tokens(inner, shift, limit));
                    Ok(())
                });
                if let Some(reached) = inside
                    && reached >= limit
                {
                    return reached;
                }
                let after = ByteIndex(shift.0 + place(parser).0);
                match (nested, inside) {
                    (Ok(()), Some(inside_end)) if after > inside_end => {
                        self.put(closing, inside_end, after, None);
                    }
                    (Err(_), None) if after > end => {
                        self.put(Kind::Extra(Extra::Error), end, after, None);
                    }
                    (Ok(()) | Err(_), Some(_) | None) => {}
                }
                last = after;
            }
        }
    }

    /// Writes the tokens of `text` up to `to`.
    pub(in super::super) fn advance(&mut self, to: ByteIndex) {
        if to <= self.written {
            return;
        }
        let from = self.written;
        let text = self.text;
        let mut parser = Parser::new(text.0.get(from.0..).unwrap_or_default());
        let reached = self.tokens(&mut parser, from, to);
        self.written = reached.max(to);
    }

    /// Where the at-keyword that ends at `at` starts: the last token before it.
    pub(in super::super) fn keyword_start(&self, at: ByteIndex) -> ByteIndex {
        let from = self.written.min(at);
        let mut parser = Parser::new(self.text.0.get(from.0..at.0).unwrap_or_default());
        let mut start = from;
        loop {
            let before = ByteIndex(from.0 + place(&parser).0);
            if parser.next_including_whitespace_and_comments().is_err() {
                return start;
            }
            start = before;
        }
    }

    /// Opens a node at `at`, after writing the tokens before it.
    pub(in super::super) fn enter(&mut self, node: Node, at: ByteIndex) {
        self.advance(at);
        let at_offset = self.offset(at);
        self.out.enter(Kind::Node(node), at_offset);
        self.open.push(OpenFrame {
            node,
            closing: OpenClosing::AtContent,
        });
    }

    /// Closes the innermost node at `at`, after writing the tokens before it.
    pub(in super::super) fn leave(&mut self, at: ByteIndex) {
        let at = at.max(self.written);
        self.advance(at);
        let at_offset = self.offset(at);
        self.out.leave(at_offset);
        let _: Option<OpenFrame> = self.open.pop();
    }

    /// Closes the nodes an item of a list left open, down to `mark`.
    pub(in super::super) fn close_to(&mut self, mark: Count, at: ByteIndex) {
        let target_len = usize::from(mark);
        while self.open.len() > target_len {
            let end = match self.open.last().map(|each| each.closing) {
                Some(OpenClosing::AtPlace) => at,
                Some(OpenClosing::AtContent) | None => self.content_end,
            };
            self.leave(end);
            self.content_end = end;
        }
    }

    /// Records what the library says of the rule or declaration `slice` of `text` it recovered from.
    pub(in super::super) fn recovered(
        &mut self,
        error: &ParseError<()>,
        slice: Recovered<'_>,
        before: ByteIndex,
        after: ByteIndex,
        list: RecoveryList,
    ) {
        let start = recovered_start(self.text, before, after, slice, list);
        error_message(&error.kind, self.error_text);
        let (from, to) = (
            self.offset(start),
            self.offset(ByteIndex(start.0 + slice.0.len())),
        );
        self.out
            .diagnose(NameText::from(self.error_text.0.as_str()), from, to);
    }

    /// Records what the language says of the token from `start` to `end`, which the library calls a parse error.
    pub(in super::super) fn broken(
        &mut self,
        message: ReportText<'static>,
        start: ByteIndex,
        end: ByteIndex,
    ) {
        let (from, to) = (self.offset(start), self.offset(end));
        self.out
            .diagnose(NameText::from(<&str>::from(message)), from, to);
    }

    /// Marks the rule open at the top as one whose body the parser has just entered: it ends after its `}`.
    pub(in super::super) fn open_body(&mut self) {
        if let Some(rule) = self.open.last_mut() {
            rule.closing = OpenClosing::AtPlace;
        }
    }

    /// Walks the component values `input` gives.
    pub(in super::super) fn components(&mut self, input: &mut Parser<'_>) {
        loop {
            let start = place(input);
            let Ok(token) = input.next_including_whitespace_and_comments() else {
                break;
            };
            let found = met(token);
            let end = place(input);
            match found {
                Met::Trivia => {}
                Met::Opens(node) => {
                    self.enter(node, start);
                    let nested: Result<(), ParseError<()>> = input.parse_nested_block(|inner| {
                        self.components(inner);
                        Ok(())
                    });
                    let after = place(input);
                    if let Err(error) = nested {
                        error_message(&error.kind, self.error_text);
                        let (from, to) = (self.offset(start), self.offset(after));
                        self.out
                            .diagnose(NameText::from(self.error_text.0.as_str()), from, to);
                    }
                    self.leave(after);
                    self.content_end = after;
                }
                Met::Broken(message) => {
                    self.broken(message, start, end);
                    self.content_end = end;
                }
                Met::Content => self.content_end = end,
            }
        }
    }

    /// Reads the rules and declarations of a body, each closed as the library finishes it.
    pub(in super::super) fn rules(&mut self, input: &mut Parser<'_>) {
        let mut body = RuleBodyParser::<_, (), ()>::new(input, self);
        loop {
            let mark = Count::from(body.parser.open.len());
            let before = place(body.input);
            let Some(item) = body.next() else {
                break;
            };
            let at = place(body.input);
            if let Err((error, slice, _)) = item {
                body.parser
                    .recovered(&error, Recovered(slice), before, at, RecoveryList::RuleBody);
            }
            body.parser.close_to(mark, at);
        }
    }

    /// Reads the rules of the stylesheet, each closed as the library finishes it.
    pub(in super::super) fn stylesheet(&mut self, input: &mut Parser<'_>) {
        let mut sheet = StyleSheetParser::new(input, self);
        loop {
            let mark = Count::from(sheet.parser.open.len());
            let before = place(sheet.input);
            let Some(item) = sheet.next() else {
                break;
            };
            let at = place(sheet.input);
            if let Err((error, slice, _)) = item {
                sheet.parser.recovered(
                    &error,
                    Recovered(slice),
                    before,
                    at,
                    RecoveryList::Stylesheet,
                );
            }
            sheet.parser.close_to(mark, at);
        }
    }
}
