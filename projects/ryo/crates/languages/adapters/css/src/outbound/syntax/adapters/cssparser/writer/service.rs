//! The stateful `Writer` driving `cssparser`'s stylesheet and rule-body parsers into `Out`.

use super::super::constants::{BYTE_ORDER_MARK, IMPORT, NOT_UTF8, URL};
use super::super::constants::{CHARSET, CUSTOM_PROPERTY};
use super::super::schemas::{decoded_text, error_message, met, pieces, token_kind};
use super::super::types::{Body, Contents, WriterBuffers};
use super::super::types::{
    ByteIndex, CssText, Met, Pieces, Recovered, RecoveryList, TargetMatch, TargetScratch,
};
use super::super::walk::{CssTokenWriter, HeldBuffers};
use super::{Out, place, recovered_start};
use super::{body_of, contents};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{CssScratch, OpenClosing, OpenFrame, TextBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Declarations;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Field, Kind};
use crate::outbound::syntax::types::SyntaxSource;
use cssparser::{
    AtRuleParser, BasicParseErrorKind, CowRcStr, DeclarationParser, ParserState,
    QualifiedRuleParser, RuleBodyItemParser,
};
use cssparser::{ParseError, Parser, RuleBodyParser, StyleSheetParser, Token};
use ryo_language::TreeWrite as _;
use ryo_language::{ByteSlice, Trees};
use ryo_language::{Count, NameText, Offset, ReportText, SourcePath};

/// Whole-file stylesheet writer bound to the provider kit.
#[derive(Debug)]
pub(crate) struct SheetWriterService<I, V, R, T, G> {
    /// Grammar for token pairing and declaration fields.
    grammar: G,
    /// Records decoded tokens in the selected file view.
    view: V,
    /// Resolves URL and import tokens while writing the tree.
    resolver: R,
    /// Reads the valid UTF-8 prefix.
    trees: T,
    /// Measuring kit supplied by the language composition root.
    instruments: I,
}

impl<I: ryo_language::Instruments, V, R, T, G> SheetWriterService<I, V, R, T, G> {
    /// Bind the stylesheet readers once for all files.
    pub(crate) const fn new(instruments: I, view: V, resolver: R, trees: T, grammar: G) -> Self {
        Self {
            grammar,
            view,
            resolver,
            trees,
            instruments,
        }
    }
}

impl<'i, O: Out, R: crate::domain::walked_targets::interface::WalkedTargets, G: Declarations>
    QualifiedRuleParser<'i> for Writer<'_, '_, O, R, G>
{
    type Prelude = ();
    type QualifiedRule = ();
    type Error = ();

    fn parse_prelude(&mut self, input: &mut Parser<'i>) -> Result<(), ParseError<()>> {
        let at = place(input);
        self.enter(Node::QualifiedRule, at);
        self.content_end = at;
        self.components(input);
        Ok(())
    }

    fn parse_block(
        &mut self,
        (): (),
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<()>> {
        self.open_body();
        self.rules(input);
        Ok(())
    }
}

impl<'i, O: Out, R: crate::domain::walked_targets::interface::WalkedTargets, G: Declarations>
    AtRuleParser<'i> for Writer<'_, '_, O, R, G>
{
    type Prelude = Body;
    type AtRule = ();
    type Error = ();

    fn parse_prelude(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
    ) -> Result<Body, ParseError<()>> {
        if name.eq_ignore_ascii_case(CHARSET) {
            return Err(ParseError::from_basic_kind(
                BasicParseErrorKind::AtRuleInvalid,
            ));
        }
        let at = place(input);
        let keyword = self.keyword_start(at);
        self.enter(Node::AtRule, keyword);
        self.content_end = at;
        self.components(input);
        Ok(body_of(NameText::from(name.as_ref())))
    }

    fn rule_without_block(&mut self, _body: Body, _start: &ParserState) -> Result<(), ()> {
        Ok(())
    }

    fn parse_block(
        &mut self,
        prelude: Body,
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<()>> {
        self.open_body();
        match prelude {
            Body::Rules => self.rules(input),
            Body::Components => self.components(input),
        }
        Ok(())
    }
}

impl<'i, O: Out, R: crate::domain::walked_targets::interface::WalkedTargets, G: Declarations>
    DeclarationParser<'i> for Writer<'_, '_, O, R, G>
{
    type Declaration = ();
    type Error = ();

    fn parse_value(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
        start: &ParserState,
    ) -> Result<(), ParseError<()>> {
        let begin = input.state();
        if !name.starts_with(CUSTOM_PROPERTY) && contents(input) == Contents::HoldsBlock {
            return Err(ParseError::from_basic_kind(
                BasicParseErrorKind::UnexpectedToken,
            ));
        }
        input.reset(&begin);
        self.enter(Node::Declaration, ByteIndex(start.position().byte_index()));
        self.content_end = ByteIndex(begin.position().byte_index());
        self.components(input);
        self.leave(self.content_end);
        Ok(())
    }
}

impl<O: Out, R: crate::domain::walked_targets::interface::WalkedTargets, G: Declarations>
    RuleBodyItemParser<'_, (), ()> for Writer<'_, '_, O, R, G>
{
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        true
    }
}

/// The writer of the tree: the library's callbacks, and the tokens between them.
struct Writer<'t, 's, O: Out, R, G> {
    /// Pairs delimiters inside nested blocks.
    grammar: &'s G,
    /// URL resolution chosen by the language root.
    resolver: &'s R,
    /// The tree, which every node and token is written through.
    out: O,
    /// The text the parser reads: the file after its byte order mark, up to its first byte that is not UTF-8.
    text: CssText<'t>,
    /// Where the file is, from the root of the run: what its urls are resolved against.
    location: SourcePath<'t>,
    /// Where `text` starts in the file.
    base: ByteIndex,
    /// How far into `text` the tokens are written.
    written: ByteIndex,
    /// Where the last component value the parse met ends: where a node that ends at its content ends.
    content_end: ByteIndex,
    /// The nodes open, the stylesheet first (reused across files).
    open: &'s mut Vec<OpenFrame>,
    /// Reusable diagnostic text buffer.
    error_text: &'s mut TextBuffer,
    /// Reusable URL / import target resolution scratch.
    targets: TargetScratch<'s>,
}

impl<O: Out, R: crate::domain::walked_targets::interface::WalkedTargets, G: Declarations>
    Writer<'_, '_, O, R, G>
{
    /// The kind of the token that closes the block `token` opens: its mirror; nothing for a token that opens none.
    fn closer(&self, token: Kind) -> Option<Kind> {
        match token {
            Kind::Token(lexeme) => self.grammar.mirror(lexeme).map(Kind::Token),
            Kind::Node(_) | Kind::Extra(_) => None,
        }
    }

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
    fn offset(&self, at: ByteIndex) -> Offset {
        Offset::from(u32::try_from(self.base.0 + at.0).unwrap_or(u32::MAX))
    }

    /// Writes one token of `kind` from `start` to `end` of `text`, with the text the library decoded from it.
    fn put(&mut self, kind: Kind, start: ByteIndex, end: ByteIndex, decoded: Option<NameText<'_>>) {
        let (from, to) = (self.offset(start), self.offset(end));
        self.out.token(kind, from, to, decoded);
    }

    /// Writes every token the library's tokenizer reads of the text `parser` reads, `shift` bytes into `text`, those inside the
    /// blocks it opens too, up to `limit`, and answers where the last one ends.
    fn tokens(&mut self, parser: &mut Parser<'_>, shift: ByteIndex, limit: ByteIndex) -> ByteIndex {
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
            if let Some(closing) = self.closer(kind) {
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
    fn advance(&mut self, to: ByteIndex) {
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
    fn keyword_start(&self, at: ByteIndex) -> ByteIndex {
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
    fn enter(&mut self, node: Node, at: ByteIndex) {
        self.advance(at);
        let at_offset = self.offset(at);
        self.out.enter(Kind::Node(node), at_offset);
        self.open.push(OpenFrame {
            node,
            closing: OpenClosing::AtContent,
        });
    }

    /// Closes the innermost node at `at`, after writing the tokens before it.
    fn leave(&mut self, at: ByteIndex) {
        let at = at.max(self.written);
        self.advance(at);
        let at_offset = self.offset(at);
        self.out.leave(at_offset);
        let _: Option<OpenFrame> = self.open.pop();
    }

    /// Closes the nodes an item of a list left open, down to `mark`.
    fn close_to(&mut self, mark: Count, at: ByteIndex) {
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
    fn recovered(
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
    fn broken(&mut self, message: ReportText<'static>, start: ByteIndex, end: ByteIndex) {
        let (from, to) = (self.offset(start), self.offset(end));
        self.out
            .diagnose(NameText::from(<&str>::from(message)), from, to);
    }

    /// Marks the rule open at the top as one whose body the parser has just entered: it ends after its `}`.
    fn open_body(&mut self) {
        if let Some(rule) = self.open.last_mut() {
            rule.closing = OpenClosing::AtPlace;
        }
    }

    /// Walks the component values `input` gives.
    fn components(&mut self, input: &mut Parser<'_>) {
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
    fn rules(&mut self, input: &mut Parser<'_>) {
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
    fn stylesheet(&mut self, input: &mut Parser<'_>) {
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
pub(crate) trait WriteSheet<I: ryo_language::Instruments> {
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
    G: Declarations,
> WriteSheet<I> for SheetWriterService<I, V, R, T, G>
{
    fn sheet_into(
        &self,
        builder: &mut ryo_language::FileTreeWriter<'_, I>,
        text: SyntaxSource<'_>,
        at: SourcePath<'_>,
        scratch: &mut CssScratch,
    ) -> Count {
        builder.enter_node(
            kind_bits(Kind::Node(Node::Stylesheet)),
            self.grammar.field_bits(Field::None),
            Offset::from(0_u32),
        );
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
            &self.grammar,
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
            grammar: &self.grammar,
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
