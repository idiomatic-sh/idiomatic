//! The syntax port, implemented with `cssparser`, Servo's CSS Syntax Level 3 parser.
use super::constants::{BYTE_ORDER_MARK, CHARSET, CUSTOM_PROPERTY, NOT_UTF8, POINT_SHEET_INTO};
use super::schemas;
use super::types::{
    Body, Contents, CssText, CssparserScratch, Lexeme, Met, OpenClosing, OpenFrame,
    ParseDiagnostic, Pieces, Recovered, RecoveryList,
};
use super::writer;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{ParserScratch, TextIndex};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::interface::TokensServicePort;
use crate::domain::tokens::types::MirrorToken;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use cssparser::{
    AtRuleParser, BasicParseErrorKind, CowRcStr, DeclarationParser, ParseError, Parser,
    ParserState, QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser,
};
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::types::{ByteSlice, SourcePath, ValidatedSource};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::{
    ReadServicePort as BoundSyntaxServicePort, SyntaxReadServicePort,
};
use ryo_language::{
    ByteSpan, ChildOrdinal, Count, FieldCode, Instruments, NameText, Offset, PointName, Position,
    ReportText, SyntaxAcceptance, TokenDemand, TokenProjection, TokenText,
    TreeReadServicePort as TreeRead,
};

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
    type Scratch = ParserScratch<CssparserScratch>;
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
    /// Shared decodings and adapter-owned parser workspace reused across files.
    scratch: &'a mut ParserScratch<CssparserScratch>,
}

impl<'a, Tree, I, T, V, W, U>
    From<(
        &'a SyntaxCssparserAdapter<I, T, V, W, U>,
        &'a mut Tree,
        &'a mut ParserScratch<CssparserScratch>,
    )> for SyntaxCssparserReader<'a, Tree, I, T, V, W, U>
{
    fn from(
        (parser, builder, scratch): (
            &'a SyntaxCssparserAdapter<I, T, V, W, U>,
            &'a mut Tree,
            &'a mut ParserScratch<CssparserScratch>,
        ),
    ) -> Self {
        Self {
            parser,
            builder,
            scratch,
        }
    }
}

/// Bound parser storage to this read, including unwinding through a callback.
struct ReadGuard<'a>(&'a mut ParserScratch<CssparserScratch>);

impl Drop for ReadGuard<'_> {
    fn drop(&mut self) {
        writer::reset_buffers(&mut self.0.adapter);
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
        let guard = ReadGuard(self.scratch);
        let mut reader = SyntaxCssparserReader {
            parser: self.parser,
            builder: self.builder,
            scratch: guard.0,
        };
        let mark = reader.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxCssparserAdapter.read)
        )));
        reader.scratch.decodings.places.clear();
        reader.scratch.decodings.text.0.clear();
        let demand = reader.builder.token_demand();
        reader.builder.defer_tokens();
        let sheet_mark = reader
            .parser
            .instruments
            .enter(PointName::from(POINT_SHEET_INTO));
        let validated = ValidatedSource::from(request.source);
        let source = ByteSlice::from(&validated);
        let readable = <&str>::from(reader.parser.trees.readable_text(source).0);
        let (base, text) = match readable.strip_prefix(BYTE_ORDER_MARK) {
            Some(rest) => (TextIndex(BYTE_ORDER_MARK.len_utf8()), rest),
            None => (TextIndex(0), readable),
        };
        let length = TextIndex(<&[u8]>::from(request.source).len());
        let mut sheet = reader.sheet(CssText(text), request.path, base);
        sheet.visit(length);
        let acceptance = sheet.acceptance;
        if demand == TokenDemand::WithTokens {
            let mut start = Offset::from(0_u32);
            let tokens = reader.scratch.adapter.lexemes.drain(..).map(|leaf| {
                let span = ByteSpan {
                    start,
                    end: leaf.end,
                };
                start = leaf.end;
                TokenProjection {
                    parent: leaf.parent,
                    ordinal: leaf.ordinal,
                    kind: syntax_types::kind_bits(leaf.kind),
                    field: FieldCode::from(Field::None),
                    span,
                    text: TokenText::AsWritten,
                }
            });
            let _mixed = reader.builder.materialize_tokens(tokens);
            let mut fields = reader.builder.take_fields();
            writer::classify(
                reader.builder.as_ref(),
                source,
                &reader.scratch.decodings,
                &mut fields.0,
            );
            reader.builder.publish_fields(fields);
        }
        reader.parser.instruments.leave(sheet_mark, &[]);
        reader.builder.set_syntax_acceptance(acceptance);
        reader.parser.instruments.leave(mark, &[]);
        Ok(())
    }
}

/// Reborrow the syntax reader for the lifetime of a single parser input.
trait CssparserSessionServicePort {
    /// The callbacks share the request's lifetime.
    type Visit<'a>
    where
        Self: 'a;

    /// Bind this file's valid prefix and URL base.
    fn sheet<'a>(
        &'a mut self,
        text: CssText<'a>,
        location: SourcePath<'a>,
        base: TextIndex,
    ) -> Self::Visit<'a>;
}

impl<Tree, I, T, V, W, U> CssparserSessionServicePort
    for SyntaxCssparserReader<'_, Tree, I, T, V, W, U>
{
    type Visit<'a>
        = CssparserVisit<'a, Tree, V, W, U>
    where
        Self: 'a;

    fn sheet<'a>(
        &'a mut self,
        text: CssText<'a>,
        location: SourcePath<'a>,
        base: TextIndex,
    ) -> Self::Visit<'a> {
        Self::Visit {
            view: &self.parser.view,
            targets: &self.parser.targets,
            delimiters: &self.parser.tokens,
            builder: self.builder,
            scratch: self.scratch,
            text,
            location,
            base,
            content_end: TextIndex(0),
            written: TextIndex(0),
            acceptance: SyntaxAcceptance::Accepted,
        }
    }
}

/// One live cssparser callback session. The input belongs to this request only.
struct CssparserVisit<'a, Tree, V, W, U> {
    /// Records parser decodings.
    view: &'a V,
    /// Resolves stylesheet URLs.
    targets: &'a W,
    /// Matches closing tokens.
    delimiters: &'a U,
    /// Open writer.
    builder: &'a mut Tree,
    /// Worker buffers.
    scratch: &'a mut ParserScratch<CssparserScratch>,
    /// Valid input after any BOM.
    text: CssText<'a>,
    /// Sheet path for URL resolution.
    location: SourcePath<'a>,
    /// Byte offset after the BOM.
    base: TextIndex,
    /// Last significant component.
    content_end: TextIndex,
    /// End of the last lexical interval.
    written: TextIndex,
    /// Verdict from parser diagnostics.
    acceptance: SyntaxAcceptance,
}

impl<
    'i,
    Tree: TreeRead,
    V: FileViewServicePort,
    W: WalkedTargetsServicePort<V::Instruments>,
    U: TokensServicePort,
> QualifiedRuleParser<'i> for CssparserVisit<'_, Tree, V, W, U>
{
    type Prelude = ();
    type QualifiedRule = ();
    type Error = ();

    fn parse_prelude(&mut self, input: &mut Parser<'i>) -> Result<(), ParseError<()>> {
        let at = schemas::place(input);
        self.record_enter(Node::QualifiedRule, at);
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
        if let Some(rule) = self.scratch.adapter.open.last_mut() {
            rule.closing = OpenClosing::AtPlace;
        }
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
> AtRuleParser<'i> for CssparserVisit<'_, Tree, V, W, U>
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
        let at = schemas::place(input);
        let keyword = schemas::keyword_start(self.text, self.written, at);
        self.record_enter(Node::AtRule, keyword);
        self.content_end = at;
        self.components(input);
        Ok(schemas::body_of(NameText::from(name.as_ref())))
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
        if let Some(rule) = self.scratch.adapter.open.last_mut() {
            rule.closing = OpenClosing::AtPlace;
        }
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
> DeclarationParser<'i> for CssparserVisit<'_, Tree, V, W, U>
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
        if !name.starts_with(CUSTOM_PROPERTY) && schemas::contents(input) == Contents::HoldsBlock {
            return Err(ParseError::from_basic_kind(
                BasicParseErrorKind::UnexpectedToken,
            ));
        }
        input.reset(&begin);
        self.record_enter(Node::Declaration, TextIndex(start.position().byte_index()));
        self.content_end = TextIndex(begin.position().byte_index());
        self.components(input);
        self.close(self.content_end);
        Ok(())
    }
}

impl<
    Tree: TreeRead,
    V: FileViewServicePort,
    W: WalkedTargetsServicePort<V::Instruments>,
    U: TokensServicePort,
> RuleBodyItemParser<'_, (), ()> for CssparserVisit<'_, Tree, V, W, U>
{
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        true
    }
}

impl<
    Tree: TreeRead,
    V: FileViewServicePort,
    W: WalkedTargetsServicePort<V::Instruments>,
    U: TokensServicePort,
> CssparserVisit<'_, Tree, V, W, U>
{
    /// Open the node directly at the grammar boundary.
    fn record_enter(&mut self, node: Node, at: TextIndex) {
        self.advance(at);
        let mut field = Field::None;
        if let Some(parent) = self.scratch.adapter.open.last_mut() {
            if parent.node == Node::Declaration {
                field = Field::Value;
            }
            parent.next = ChildOrdinal::from(u32::from(parent.next).saturating_add(1));
        }
        let id = Position::from(u32::try_from(self.builder.kind_codes().len()).unwrap_or(u32::MAX));
        self.builder.enter_node(
            syntax_types::kind_bits(Kind::Node(node)),
            FieldCode::from(field),
            schemas::offset(self.base, at),
        );
        self.scratch.adapter.open.push(OpenFrame {
            node,
            id,
            next: ChildOrdinal::from(0),
            closing: OpenClosing::AtContent,
        });
    }

    /// Finish children before returning to the containing grammar.
    fn close(&mut self, at: TextIndex) {
        let at = at.max(self.written);
        self.advance(at);
        self.builder.leave_node(schemas::offset(self.base, at));
        let _: Option<OpenFrame> = self.scratch.adapter.open.pop();
    }

    /// Close recovered rules at the same boundary as successful rules.
    fn close_to(&mut self, mark: Count, at: TextIndex) {
        while self.scratch.adapter.open.len() > usize::from(mark) {
            let end = match self.scratch.adapter.open.last().map(|frame| frame.closing) {
                Some(OpenClosing::AtPlace) => at,
                Some(OpenClosing::AtContent) | None => self.content_end,
            };
            self.close(end);
            self.content_end = end;
        }
    }

    /// Forward diagnostics while the parser's source window is live.
    fn push_diagnostic(&mut self, diagnostic: ParseDiagnostic) {
        let span =
            schemas::diagnostic_span(self.base, &self.scratch.adapter.error_text, diagnostic);
        self.builder.diagnose(span.from, span.to, span.message);
        self.scratch.adapter.error_text.0.clear();
        self.acceptance = SyntaxAcceptance::Rejected;
    }

    /// Records a recovered rule or declaration error during `cssparser` recovery.
    fn record_recovered(
        &mut self,
        error: &ParseError<()>,
        window: CssText<'_>,
        before: TextIndex,
        slice: Recovered<'_>,
        list: RecoveryList,
    ) {
        let diagnostic = schemas::recovered_diagnostic(
            error,
            window,
            before,
            slice,
            list,
            &mut self.scratch.adapter.error_text,
        );
        self.push_diagnostic(diagnostic);
    }

    /// Walks the component values `input` gives.
    fn components(&mut self, input: &mut Parser<'_>) {
        loop {
            let start = schemas::place(input);
            let Ok(token) = input.next_including_whitespace_and_comments() else {
                break;
            };
            let found = schemas::met(token);
            let end = schemas::place(input);
            match found {
                Met::Trivia => {}
                Met::Opens(node) => {
                    self.record_enter(node, start);
                    let nested: Result<(), ParseError<()>> = input.parse_nested_block(|inner| {
                        self.components(inner);
                        Ok(())
                    });
                    let after = schemas::place(input);
                    if let Err(error) = nested {
                        let message = schemas::append_error_message(
                            &error.kind,
                            &mut self.scratch.adapter.error_text,
                        );
                        self.push_diagnostic(ParseDiagnostic::Error {
                            message,
                            start,
                            end: after,
                        });
                    }
                    self.close(after);
                    self.content_end = after;
                }
                Met::Broken(message) => {
                    self.push_diagnostic(ParseDiagnostic::Static {
                        message,
                        start,
                        end,
                    });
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
            let mark = Count::from(body.parser.scratch.adapter.open.len());
            let before_pos = body.input.position();
            let before = TextIndex(before_pos.byte_index());
            let Some(item) = body.next() else {
                break;
            };
            let at = schemas::place(body.input);
            if let Err((error, slice, _)) = item {
                let window = CssText(body.input.slice_from(before_pos));
                body.parser.record_recovered(
                    &error,
                    window,
                    before,
                    Recovered(slice),
                    RecoveryList::RuleBody,
                );
            }
            body.parser.close_to(mark, at);
        }
    }

    /// Reads the rules of the stylesheet, each closed as the library finishes it.
    fn stylesheet(&mut self, input: &mut Parser<'_>) {
        let mut sheet = StyleSheetParser::new(input, self);
        loop {
            let mark = Count::from(sheet.parser.scratch.adapter.open.len());
            let before_pos = sheet.input.position();
            let before = TextIndex(before_pos.byte_index());
            let Some(item) = sheet.next() else {
                break;
            };
            let at = schemas::place(sheet.input);
            if let Err((error, slice, _)) = item {
                let window = CssText(sheet.input.slice_from(before_pos));
                sheet.parser.record_recovered(
                    &error,
                    window,
                    before,
                    Recovered(slice),
                    RecoveryList::Stylesheet,
                );
            }
            sheet.parser.close_to(mark, at);
        }
    }
    /// Keep a lexical boundary, never an operation on the node writer.
    fn lexeme(&mut self, kind: Kind, end: Offset) {
        if let Some(parent) = self.scratch.adapter.open.last_mut() {
            self.scratch.adapter.lexemes.push(Lexeme {
                kind,
                end,
                parent: parent.id,
                ordinal: parent.next,
            });
            parent.next = ChildOrdinal::from(u32::from(parent.next).saturating_add(1));
        }
    }

    /// Retain parser decodings for relations. The syntax token spells its source.
    fn put(&mut self, kind: Kind, start: TextIndex, end: TextIndex, decoded: Option<NameText<'_>>) {
        let (from, to) = (
            schemas::offset(self.base, start),
            schemas::offset(self.base, end),
        );
        self.lexeme(kind, to);
        if let Some(value) = decoded {
            self.view
                .record(&mut self.scratch.decodings, from, to, value);
        }
    }

    /// Writes every token the library's tokenizer reads of the text `parser` reads, `shift` bytes into `text`, those inside the
    /// blocks it opens too, up to `limit`, and answers where the last one ends.
    fn tokens(&mut self, parser: &mut Parser<'_>, shift: TextIndex, limit: TextIndex) -> TextIndex {
        let mut last = TextIndex(shift.0 + schemas::place(parser).0);
        loop {
            let start = TextIndex(shift.0 + schemas::place(parser).0);
            if start >= limit {
                return last;
            }
            let Ok(token) = parser.next_including_whitespace_and_comments().cloned() else {
                return last;
            };
            let end = TextIndex(shift.0 + schemas::place(parser).0);
            let kind = schemas::token_kind(&token);
            let pointed = schemas::target(parser, &token, &mut self.scratch.adapter.url_text);
            match (schemas::pieces(&token), pointed) {
                (Pieces::TwoDelims, _) => {
                    let middle = TextIndex(start.0 + 1);
                    self.put(kind, start, middle, None);
                    self.put(kind, middle, end, None);
                }
                (Pieces::Whole, Some(written)) => {
                    self.targets.resolve_target_into(
                        self.location,
                        written,
                        &mut self.scratch.adapter.resolved_text,
                        &mut self.scratch.adapter.joined_text,
                        &mut self.scratch.adapter.path_parts,
                    );
                    let (from, to) = (
                        schemas::offset(self.base, start),
                        schemas::offset(self.base, end),
                    );
                    self.lexeme(kind, to);
                    self.view.record(
                        &mut self.scratch.decodings,
                        from,
                        to,
                        NameText::from(self.scratch.adapter.resolved_text.0.as_str()),
                    );
                }
                (Pieces::Whole, None) => {
                    self.put(kind, start, end, schemas::decoded_text(&token));
                }
            }
            last = end;
            if let Kind::Token(lexeme) = kind
                && let MirrorToken::Closing(closed) = self.delimiters.mirror(lexeme)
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
                let after = TextIndex(shift.0 + schemas::place(parser).0);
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

    /// Only requested lexical intervals need a tokenizer.
    fn advance(&mut self, to: TextIndex) {
        if to <= self.written {
            return;
        }
        let from = self.written;
        self.written = to;
        if self.builder.token_demand() == TokenDemand::WithTokens {
            let mut parser = Parser::new(self.text.0.get(from.0..).unwrap_or_default());
            self.written = self.tokens(&mut parser, from, to).max(to);
        }
    }

    /// Visit the stylesheet including BOM and any malformed suffix.
    fn visit(&mut self, length: TextIndex) {
        self.builder.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::Stylesheet)),
            FieldCode::from(Field::None),
            Offset::from(0_u32),
        );
        self.scratch.adapter.open.push(OpenFrame {
            node: Node::Stylesheet,
            id: Position::from(0_u32),
            next: ChildOrdinal::from(0),
            closing: OpenClosing::AtContent,
        });
        if self.base.0 > 0 && self.builder.token_demand() == TokenDemand::WithTokens {
            self.lexeme(
                Kind::Extra(Extra::ByteOrderMark),
                schemas::offset(TextIndex(0), self.base),
            );
        }
        let mut parser = Parser::new(self.text.0);
        self.stylesheet(&mut parser);
        let read = TextIndex(self.text.0.len());
        self.advance(read);
        let end = TextIndex(length.0.saturating_sub(self.base.0));
        if read < end {
            if self.builder.token_demand() == TokenDemand::WithTokens {
                self.lexeme(Kind::Extra(Extra::Error), schemas::offset(self.base, end));
            }
            self.push_diagnostic(ParseDiagnostic::Static {
                message: ReportText::from(NOT_UTF8),
                start: read,
                end,
            });
        }
        self.builder.leave_node(schemas::offset(self.base, end));
    }
}
