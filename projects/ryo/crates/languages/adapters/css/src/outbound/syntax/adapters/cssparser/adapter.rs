//! The syntax port, implemented with `cssparser`, Servo's CSS Syntax Level 3 parser.
use super::constants::{
    BYTE_ORDER_MARK, CHARSET, CUSTOM_PROPERTY, IMPORT, NOT_UTF8, POINT_SHEET_INTO, RULE_BODIES, URL,
};
use super::schemas;
use super::types::{
    Body, ByteIndex, Contents, CssText, Met, Pieces, Recovered, RecoveryList, SheetWriter,
    TargetScratch, WriterBuffers,
};
use super::writer::{HeldBuffers, Numbered};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{OpenClosing, OpenFrame, ParserScratch, TextBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::interface::TokensServicePort;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use cssparser::{
    AtRuleParser, BasicParseErrorKind, CowRcStr, DeclarationParser, Delimiter, ParseError, Parser,
    ParserState, QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser, Token,
};
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::ReportText;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// The worker owns its dependencies. A file reader borrows them and binds its output.
#[derive(Debug)]
pub(super) struct SyntaxCssparserAdapter<I, T, V, W, U> {
    /// The worker's measuring kit.
    instruments: I,
    /// Source prefix reader.
    trees: T,
    /// Resolves URLs against the stylesheet path.
    targets: W,
    /// Matches block delimiters.
    tokens: U,
    /// Records decoded text in the walked file.
    view: V,
}

impl<I, T, V, W, U> SyntaxCssparserAdapter<I, T, V, W, U> {
    /// Bind the parser inputs selected by the provider.
    pub(super) const fn new(instruments: I, trees: T, view: V, targets: W, tokens: U) -> Self {
        Self {
            instruments,
            trees,
            targets,
            tokens,
            view,
        }
    }
}

impl<
    I: Instruments,
    T: Trees + Send + Sync + 'static,
    V: FileViewServicePort<Instruments = I>,
    W: WalkedTargetsServicePort<I>,
    U: TokensServicePort,
> SyntaxReadServicePort<I> for SyntaxCssparserAdapter<I, T, V, W, U>
{
    type Scratch = ParserScratch;
    fn scratch(&self) -> Self::Scratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxCssparserReader<'a, Tree, I, T, V, W, U>;
}

/// A single stylesheet borrows the configured parser and the engine's open output.
pub(super) struct SyntaxCssparserReader<'a, Tree, I, T, V, W, U> {
    /// Worker configuration shared across reads.
    parser: &'a SyntaxCssparserAdapter<I, T, V, W, U>,
    /// Destination for this file's syntax.
    builder: &'a mut Tree,
    /// Parser workspace reused across files.
    scratch: &'a mut ParserScratch,
}

impl<'a, Tree, I, T, V, W, U>
    From<(
        &'a SyntaxCssparserAdapter<I, T, V, W, U>,
        &'a mut Tree,
        &'a mut ParserScratch,
    )> for SyntaxCssparserReader<'a, Tree, I, T, V, W, U>
{
    fn from(
        (parser, builder, scratch): (
            &'a SyntaxCssparserAdapter<I, T, V, W, U>,
            &'a mut Tree,
            &'a mut ParserScratch,
        ),
    ) -> Self {
        Self {
            parser,
            builder,
            scratch,
        }
    }
}

impl<
    I: Instruments,
    T: Trees + Send + Sync,
    V: FileViewServicePort<Instruments = I>,
    W: WalkedTargetsServicePort<I>,
    U: TokensServicePort,
    Tree: TreeRead,
> BoundSyntaxServicePort for SyntaxCssparserReader<'_, Tree, I, T, V, W, U>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let scratch = &mut *self.scratch;
        scratch.decodings.places.clear();
        scratch.decodings.text.0.clear();
        let builder = &mut *self.builder;
        let mark = self.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxCssparserAdapter.read)
        )));
        builder.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::Stylesheet)),
            FieldCode::from(Field::None),
            Offset::from(0_u32),
        );
        let held = HeldBuffers {
            ops: &mut scratch.held_ops,
            text: &mut scratch.held_text,
            parts: &mut scratch.decl_parts,
            roles: &mut scratch.decl_roles,
        };
        let writer_buffers = WriterBuffers {
            open: &mut scratch.open,
            error_text: &mut scratch.error_text,
            targets: TargetScratch {
                url_text: &mut scratch.url_text,
                resolved_text: &mut scratch.resolved_text,
                joined_text: &mut scratch.joined_text,
                path_parts: &mut scratch.path_parts,
            },
        };
        let sheet = SheetWriter {
            instruments: &self.parser.instruments,
            trees: &self.parser.trees,
            targets: &self.parser.targets,
            tokens: &self.parser.tokens,
            out: Numbered::new(
                builder,
                request.source,
                &mut scratch.decodings,
                held,
                &self.parser.view,
            ),
        };
        let out = sheet.sheet_into(request.source, request.path, writer_buffers);
        let said = usize::from(out.said);
        out.builder.set_syntax_acceptance(if said == 0 {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.parser.instruments.leave(mark, &[]);
        Ok(())
    }
}

/// Where the parser is, in bytes from the start of its text.
fn place(input: &Parser<'_>) -> ByteIndex {
    ByteIndex(input.position().byte_index())
}

/// Whether the value `input` holds has a `{}` block at its top beside other content.
fn contents(input: &mut Parser<'_>) -> Contents {
    let mut block = false;
    let mut content = 0_usize;
    while let Ok(token) = input.next() {
        block |= matches!(token, Token::CurlyBracketBlock);
        content += 1;
    }
    if block && content > 1 {
        Contents::HoldsBlock
    } else {
        Contents::Plain
    }
}

/// What the body of the at-rule `name` holds: rules for an at-rule CSS defines so, with or without a vendor prefix (`-webkit-`).
fn body_of(name: NameText<'_>) -> Body {
    let raw: &str = name.into();
    let unprefixed = raw
        .strip_prefix('-')
        .and_then(|rest| rest.split_once('-'))
        .map_or(raw, |(_, rest)| rest);
    if RULE_BODIES
        .iter()
        .any(|each| each.eq_ignore_ascii_case(unprefixed))
    {
        Body::Rules
    } else {
        Body::Components
    }
}

/// Read a written URL or import without consuming the following parser input.
fn target<'a>(
    parser: &mut Parser<'_>,
    token: &'a Token<'_>,
    text: &'a mut TextBuffer,
) -> Option<NameText<'a>> {
    if let Token::UnquotedUrl(url) = token {
        return Some(NameText::from(url.as_ref()));
    }
    if let Token::Function(name) = token
        && name.eq_ignore_ascii_case(URL)
    {
        let state = parser.state();
        let found = parser.parse_nested_block(|inner| {
            let url = inner.expect_string()?;
            text.0.clear();
            text.0.push_str(url.as_ref());
            Ok::<_, ParseError<()>>(())
        });
        parser.reset(&state);
        // A malformed URL has no resolved import target.
        if found.is_err() {
            return None;
        }
    } else if let Token::AtKeyword(name) = token
        && name.eq_ignore_ascii_case(IMPORT)
    {
        let state = parser.state();
        let found = parser.expect_url_or_string();
        parser.reset(&state);
        text.0.clear();
        let Ok(target) = found else {
            return None;
        };
        text.0.push_str(target.as_ref());
    } else {
        return None;
    }
    Some(NameText::from(text.0.as_str()))
}

/// Advances `scan` past leading whitespace, comments, CDO (`<!--`), and CDC (`-->`).
fn skip_sheet_trivia(scan: &mut Parser<'_>) {
    loop {
        let state = scan.state();
        if !matches!(
            scan.next_including_whitespace_and_comments(),
            Ok(Token::WhiteSpace(..) | Token::Comment(..) | Token::CDO | Token::CDC)
        ) {
            scan.reset(&state);
            return;
        }
    }
}

/// Locates the exact start offset of a recovered `slice` within `text[before..after]` without pointer arithmetic.
fn recovered_start(
    text: CssText<'_>,
    before: ByteIndex,
    after: ByteIndex,
    slice: Recovered<'_>,
    list: RecoveryList,
) -> ByteIndex {
    let window = text.0.get(before.0..after.0).unwrap_or_default();
    let mut scan = Parser::new(window);
    match list {
        RecoveryList::RuleBody => loop {
            scan.skip_whitespace();
            let pos = place(&scan);
            match scan.next_including_whitespace_and_comments() {
                Ok(
                    Token::CloseCurlyBracket
                    | Token::WhiteSpace(..)
                    | Token::Semicolon
                    | Token::Comment(..),
                ) => {}
                Ok(_) | Err(_) => return ByteIndex(before.0 + pos.0),
            }
        },
        RecoveryList::Stylesheet => {
            skip_sheet_trivia(&mut scan);
            let pos = place(&scan);
            if window
                .get(pos.0..)
                .is_some_and(|rest| rest.starts_with(slice.0))
            {
                return ByteIndex(before.0 + pos.0);
            }
            let delimiters = Delimiter::Semicolon | Delimiter::CurlyBracketBlock;
            match scan.parse_until_after(delimiters, |_| Ok::<(), ParseError<()>>(())) {
                Ok(()) | Err(_) => {}
            }
            skip_sheet_trivia(&mut scan);
            ByteIndex(before.0 + place(&scan).0)
        }
    }
}

impl<
    'i,
    Tree: TreeRead,
    V: FileViewServicePort,
    W: WalkedTargetsServicePort<V::Instruments>,
    U: TokensServicePort,
> QualifiedRuleParser<'i> for Writer<'_, '_, Numbered<'_, '_, '_, Tree, V>, W, U>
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

impl<
    'i,
    Tree: TreeRead,
    V: FileViewServicePort,
    W: WalkedTargetsServicePort<V::Instruments>,
    U: TokensServicePort,
> AtRuleParser<'i> for Writer<'_, '_, Numbered<'_, '_, '_, Tree, V>, W, U>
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

impl<
    'i,
    Tree: TreeRead,
    V: FileViewServicePort,
    W: WalkedTargetsServicePort<V::Instruments>,
    U: TokensServicePort,
> DeclarationParser<'i> for Writer<'_, '_, Numbered<'_, '_, '_, Tree, V>, W, U>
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

impl<
    Tree: TreeRead,
    V: FileViewServicePort,
    W: WalkedTargetsServicePort<V::Instruments>,
    U: TokensServicePort,
> RuleBodyItemParser<'_, (), ()> for Writer<'_, '_, Numbered<'_, '_, '_, Tree, V>, W, U>
{
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        true
    }
}

/// The writer of the tree: the library's callbacks, and the tokens between them.
struct Writer<'t, 's, O, W, U> {
    /// Resolves decoded target tokens for the current file.
    resolver: &'s W,
    /// Matches nested delimiters.
    vocabulary: &'s U,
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

impl<
    Tree: TreeRead,
    V: FileViewServicePort,
    W: WalkedTargetsServicePort<V::Instruments>,
    U: TokensServicePort,
> Writer<'_, '_, Numbered<'_, '_, '_, Tree, V>, W, U>
{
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
            let kind = schemas::token_kind(&token);
            let pointed = target(parser, &token, self.targets.url_text);
            match (schemas::pieces(&token), pointed) {
                (Pieces::TwoDelims, _) => {
                    let middle = ByteIndex(start.0 + 1);
                    self.put(kind, start, middle, None);
                    self.put(kind, middle, end, None);
                }
                (Pieces::Whole, Some(written)) => {
                    self.resolver.resolve_target_into(
                        self.location,
                        written,
                        self.targets.resolved_text,
                        self.targets.joined_text,
                        self.targets.path_parts,
                    );
                    let (from, to) = (self.offset(start), self.offset(end));
                    self.out.token(
                        kind,
                        from,
                        to,
                        Some(NameText::from(self.targets.resolved_text.0.as_str())),
                    );
                }
                (Pieces::Whole, None) => {
                    self.put(kind, start, end, schemas::decoded_text(&token));
                }
            }
            last = end;
            if let Kind::Token(lexeme) = kind
                && let Some(closed) = self.vocabulary.mirror(lexeme)
            {
                let closing = Kind::Token(closed);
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
        schemas::error_message(&error.kind, self.error_text);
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
            let found = schemas::met(token);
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
                        schemas::error_message(&error.kind, self.error_text);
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

impl<
    'b,
    't,
    'd,
    I: Instruments,
    T: Trees,
    W: WalkedTargetsServicePort<I>,
    U: TokensServicePort,
    Tree: TreeRead,
    V: FileViewServicePort<Instruments = I>,
> SheetWriter<'_, I, T, W, U, Numbered<'b, 't, 'd, Tree, V>>
{
    /// Reads `text` into `out`, which holds the stylesheet node open, and closes the stylesheet.
    fn sheet_into(
        self,
        text: ByteSlice<'_>,
        at: SourcePath<'_>,
        buffers: WriterBuffers<'_>,
    ) -> Numbered<'b, 't, 'd, Tree, V> {
        let mark = self.instruments.enter(PointName::from(POINT_SHEET_INTO));
        let readable: &str = self.trees.readable_text(text).0.into();
        let (base, sheet) = match readable.strip_prefix(BYTE_ORDER_MARK) {
            Some(rest) => (BYTE_ORDER_MARK.len_utf8(), rest),
            None => (0, readable),
        };
        let length = Offset::from(u32::try_from(<&[u8]>::from(text).len()).unwrap_or(u32::MAX));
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
            resolver: self.targets,
            vocabulary: self.tokens,
            out: self.out,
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
        writer.out
    }
}
