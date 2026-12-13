//! The stateful `Writer` driving `cssparser`'s stylesheet and rule-body parsers into `Out`.

use super::super::constants::{BYTE_ORDER_MARK, IMPORT, NOT_UTF8, URL};
use super::super::schemas::{decoded_text, error_message, met, pieces, token_kind};
use super::super::types::{
    ByteIndex, CssText, Met, Pieces, Recovered, RecoveryList, TargetMatch, TargetScratch,
};
use super::super::types::{SheetWriter, WriterBuffers};
use super::super::walk::{CssTokenWriter, HeldBuffers};
use super::{Out, closer, place, recovered_start};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{CssScratch, OpenClosing, OpenFrame, TextBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::types::SyntaxSource;
use cssparser::{ParseError, Parser, RuleBodyParser, StyleSheetParser, Token};
use ryo_language::{ByteSlice, Trees};
use ryo_language::{Count, NameText, Offset, ReportText, SourcePath};

/// The writer of the tree: the library's callbacks, and the tokens between them.
pub(in super::super) struct Writer<'t, 's, O: Out, R> {
    /// URL resolution chosen by the language root.
    resolver: &'s R,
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

impl<O: Out, R: crate::domain::walked_targets::interface::WalkedTargets> Writer<'_, '_, O, R> {
    /// Resolves the target the token `parser` has just read against `location` into `scratch.resolved_text`,
    /// returning `TargetMatch::Found` when the token names a target. The parser is set back where it was.
    fn target(&mut self, parser: &mut Parser<'_>, token: &Token<'_>) -> TargetMatch {
        let scratch = &mut self.targets;
        let location = self.location;
        if let Token::UnquotedUrl(url) = token {
            self.resolver.resolve_target_into(
                location,
                NameText::from(url.as_ref()),
                scratch.resolved_text,
                scratch.joined_text,
                scratch.path_parts,
            );
            return TargetMatch::Found;
        }
        if let Token::Function(name) = token
            && name.eq_ignore_ascii_case(URL)
        {
            let state = parser.state();
            scratch.url_text.0.clear();
            let found = parser.parse_nested_block(|inner| {
                let text = inner.expect_string()?;
                scratch.url_text.0.push_str(text.as_ref());
                Ok::<_, ParseError<()>>(())
            });
            parser.reset(&state);
            if found.is_err() {
                return TargetMatch::None;
            }
            self.resolver.resolve_target_into(
                location,
                NameText::from(scratch.url_text.0.as_str()),
                scratch.resolved_text,
                scratch.joined_text,
                scratch.path_parts,
            );
            return TargetMatch::Found;
        }
        if let Token::AtKeyword(name) = token
            && name.eq_ignore_ascii_case(IMPORT)
        {
            let state = parser.state();
            scratch.url_text.0.clear();
            let found = parser.expect_url_or_string().map(|url| {
                scratch.url_text.0.push_str(url.as_ref());
            });
            parser.reset(&state);
            if found.is_err() {
                return TargetMatch::None;
            }
            self.resolver.resolve_target_into(
                location,
                NameText::from(scratch.url_text.0.as_str()),
                scratch.resolved_text,
                scratch.joined_text,
                scratch.path_parts,
            );
            return TargetMatch::Found;
        }
        TargetMatch::None
    }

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
            let pointed = self.target(parser, &token);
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

/// Writes one complete stylesheet and reports its diagnostic count.
pub(in super::super) trait WriteSheet<I: ryo_language::Instruments> {
    /// Read the requested file with reusable worker buffers.
    fn sheet_into(
        &self,
        builder: &mut ryo_language::FileTreeWriter<'_, I>,
        text: SyntaxSource<'_>,
        at: SourcePath<'_>,
        scratch: &mut CssScratch,
    ) -> Count;
}

impl<
    I: ryo_language::Instruments,
    V: crate::domain::file_view::interface::FileView,
    R: crate::domain::walked_targets::interface::WalkedTargets,
    T: Trees,
> WriteSheet<I> for SheetWriter<I, V, R, T>
{
    fn sheet_into(
        &self,
        builder: &mut ryo_language::FileTreeWriter<'_, I>,
        text: SyntaxSource<'_>,
        at: SourcePath<'_>,
        scratch: &mut CssScratch,
    ) -> Count {
        let held = HeldBuffers {
            ops: &mut scratch.buffers.held_ops,
            text: &mut scratch.buffers.held_text,
            parts: &mut scratch.buffers.decl_parts,
            roles: &mut scratch.buffers.decl_roles,
        };
        let buffers = WriterBuffers {
            open: &mut scratch.buffers.open,
            error_text: &mut scratch.buffers.error_text,
            targets: TargetScratch {
                url_text: &mut scratch.buffers.url_text,
                resolved_text: &mut scratch.buffers.resolved_text,
                joined_text: &mut scratch.buffers.joined_text,
                path_parts: &mut scratch.buffers.path_parts,
            },
        };
        let out = CssTokenWriter::new(
            &self.view,
            builder,
            ByteSlice::from(text.0),
            &mut scratch.decodings,
            held,
        );
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SheetWriter.sheet_into)
            )));
        let readable: &str = self.trees.readable_text(ByteSlice::from(text.0)).0.into();
        let (base, sheet) = match readable.strip_prefix(BYTE_ORDER_MARK) {
            Some(rest) => (BYTE_ORDER_MARK.len_utf8(), rest),
            None => (0, readable),
        };
        let length = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
        buffers.open.clear();
        buffers.open.push(OpenFrame {
            node: Node::Stylesheet,
            closing: OpenClosing::AtContent,
        });
        buffers.error_text.0.clear();
        buffers.targets.url_text.0.clear();
        buffers.targets.resolved_text.0.clear();
        buffers.targets.joined_text.0.clear();
        buffers.targets.path_parts.clear();
        let mut writer = Writer {
            resolver: &self.resolver,
            out,
            text: CssText(sheet),
            location: at,
            base: ByteIndex(base),
            written: ByteIndex(0),
            content_end: ByteIndex(0),
            open: buffers.open,
            error_text: buffers.error_text,
            targets: buffers.targets,
        };
        if base > 0 {
            writer.out.token(
                Kind::Extra(Extra::ByteOrderMark),
                Offset::from(0_u32),
                Offset::from(u32::try_from(base).unwrap_or(u32::MAX)),
                None,
            );
        }
        let mut parser = Parser::new(sheet);
        writer.stylesheet(&mut parser);
        writer.advance(ByteIndex(sheet.len()));
        let read = writer.offset(ByteIndex(sheet.len()));
        if read < length {
            writer
                .out
                .token(Kind::Extra(Extra::Error), read, length, None);
            writer.out.diagnose(NameText::from(NOT_UTF8), read, length);
        }
        writer.out.leave(length);
        self.instruments.leave(mark, &[]);
        writer.out.said
    }
}
