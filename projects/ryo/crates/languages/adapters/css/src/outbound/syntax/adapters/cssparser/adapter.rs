//! The syntax port, implemented with `cssparser`, Servo's CSS Syntax Level 3 parser.
use super::constants::{BYTE_ORDER_MARK, CHARSET, CUSTOM_PROPERTY, NOT_UTF8, POINT_SHEET_INTO};
use super::schemas;
use super::types::{
    Body, Contents, CssText, CssparserScratch, DiagnosticIndex, HeldOp, HoldState, Met,
    OpenClosing, OpenFrame, ParseDiagnostic, ParseEvent, Pieces, Recovered, RecoveryList,
    StagedTokenText, WriteCursor,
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
use ryo_language::TableOrdinal;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::types::{ByteSlice, SourcePath};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::{
    ReadServicePort as BoundSyntaxServicePort, SyntaxReadServicePort,
};
use ryo_language::{
    Count, FieldCode, Instruments, NameText, Offset, PointName, ReportText, SyntaxAcceptance,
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
    /// End offset of the last component value met during `cssparser`'s rule walk.
    content_end: TextIndex,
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
            content_end: TextIndex(0),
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
        let mark = self.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxCssparserAdapter.read)
        )));
        self.scratch.decodings.places.clear();
        self.scratch.decodings.text.0.clear();
        self.builder.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::Stylesheet)),
            FieldCode::from(Field::None),
            Offset::from(0_u32),
        );
        let cursor = self.sheet_into(request.source, request.path);
        writer::reset_buffers(&mut self.scratch.adapter);
        let said = usize::from(cursor.said);
        self.builder.set_syntax_acceptance(if said == 0 {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.parser.instruments.leave(mark, &[]);
        Ok(())
    }
}

impl<'i, Tree, I, T, V, W, U> QualifiedRuleParser<'i>
    for SyntaxCssparserReader<'_, Tree, I, T, V, W, U>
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

impl<'i, Tree, I, T, V, W, U> AtRuleParser<'i> for SyntaxCssparserReader<'_, Tree, I, T, V, W, U> {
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
        self.scratch
            .adapter
            .parse_events
            .push(ParseEvent::EnterAtRule(at));
        self.scratch.adapter.open.push(OpenFrame {
            node: Node::AtRule,
            closing: OpenClosing::AtContent,
        });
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

impl<'i, Tree, I, T, V, W, U> DeclarationParser<'i>
    for SyntaxCssparserReader<'_, Tree, I, T, V, W, U>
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
        self.scratch
            .adapter
            .parse_events
            .push(ParseEvent::Leave(self.content_end));
        let _: Option<OpenFrame> = self.scratch.adapter.open.pop();
        Ok(())
    }
}

impl<Tree, I, T, V, W, U> RuleBodyItemParser<'_, (), ()>
    for SyntaxCssparserReader<'_, Tree, I, T, V, W, U>
{
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        true
    }
}

impl<Tree, I, T, V, W, U> SyntaxCssparserReader<'_, Tree, I, T, V, W, U> {
    /// Records opening a node at `at` during the structural parse pass.
    fn record_enter(&mut self, node: Node, at: TextIndex) {
        self.scratch
            .adapter
            .parse_events
            .push(ParseEvent::Enter(node, at));
        self.scratch.adapter.open.push(OpenFrame {
            node,
            closing: OpenClosing::AtContent,
        });
    }

    /// Records one diagnostic into `parse_diagnostics` and appends its index to `parse_events`.
    fn push_diagnostic(&mut self, diagnostic: ParseDiagnostic) {
        let index = DiagnosticIndex(self.scratch.adapter.parse_diagnostics.len());
        self.scratch.adapter.parse_diagnostics.push(diagnostic);
        self.scratch
            .adapter
            .parse_events
            .push(ParseEvent::Diagnose(index));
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
                    self.scratch
                        .adapter
                        .parse_events
                        .push(ParseEvent::Leave(after));
                    let _: Option<OpenFrame> = self.scratch.adapter.open.pop();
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
            writer::close_to(
                &mut body.parser.scratch.adapter.open,
                &mut body.parser.scratch.adapter.parse_events,
                &mut body.parser.content_end,
                mark,
                at,
            );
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
            writer::close_to(
                &mut sheet.parser.scratch.adapter.open,
                &mut sheet.parser.scratch.adapter.parse_events,
                &mut sheet.parser.content_end,
                mark,
                at,
            );
        }
    }
}

impl<
    Tree: TreeRead,
    I: Instruments,
    T: Trees,
    V: FileViewServicePort<Instruments = I>,
    W: WalkedTargetsServicePort<I>,
    U: TokensServicePort,
> SyntaxCssparserReader<'_, Tree, I, T, V, W, U>
{
    /// Writes what a closed declaration held, each of its parts in its role, and closes it at `at`.
    fn flush_declaration(&mut self, source: ByteSlice<'_>, at: Offset) {
        let ParserScratch { decodings, adapter } = &mut *self.scratch;
        writer::assign_roles(
            source,
            &adapter.held_ops,
            &adapter.held_text,
            &mut adapter.decl_parts,
            &mut adapter.decl_roles,
        );
        for (place_idx, op) in adapter.held_ops.iter().enumerate() {
            let field = FieldCode::from(
                adapter
                    .decl_roles
                    .get(place_idx)
                    .copied()
                    .unwrap_or(Field::None),
            );
            match *op {
                HeldOp::Enter(kind, start) => {
                    self.builder
                        .enter_node(syntax_types::kind_bits(kind), field, start);
                }
                HeldOp::Leave(end) => self.builder.leave_node(end),
                HeldOp::Token(kind, from, to, None) => {
                    self.builder
                        .token(syntax_types::kind_bits(kind), field, from, to);
                }
                HeldOp::Token(kind, from, to, Some(range)) => {
                    self.builder
                        .token(syntax_types::kind_bits(kind), field, from, to);
                    if let Some(decoded) = adapter.held_text.0.get(range.start.0..range.end.0) {
                        self.parser
                            .view
                            .record(decodings, from, to, NameText::from(decoded));
                    }
                }
            }
        }
        adapter.held_ops.clear();
        adapter.held_text.0.clear();
        self.builder.leave_node(at);
    }

    /// Opens a node in the numbered tree, holding its children until declaration roles are available.
    fn numbered_enter(&mut self, cursor: &mut WriteCursor, kind: Kind, at: Offset) {
        let adapter = &mut self.scratch.adapter;
        if cursor.holding == HoldState::Buffering {
            adapter.held_ops.push(HeldOp::Enter(kind, at));
            cursor.held_depth = Count::from(usize::from(cursor.held_depth).saturating_add(1));
            return;
        }
        self.builder.enter_node(
            syntax_types::kind_bits(kind),
            FieldCode::from(Field::None),
            at,
        );
        if kind == Kind::Node(Node::Declaration) {
            cursor.holding = HoldState::Buffering;
            cursor.held_depth = Count::from(0_usize);
            adapter.held_ops.clear();
            adapter.held_text.0.clear();
        }
    }

    /// Closes a node in the numbered tree and flushes a complete declaration.
    fn numbered_leave(&mut self, cursor: &mut WriteCursor, source: ByteSlice<'_>, at: Offset) {
        if cursor.holding == HoldState::Buffering {
            let depth = usize::from(cursor.held_depth);
            if depth > 0 {
                self.scratch.adapter.held_ops.push(HeldOp::Leave(at));
                cursor.held_depth = Count::from(depth.saturating_sub(1));
            } else {
                cursor.holding = HoldState::Direct;
                self.flush_declaration(source, at);
            }
            return;
        }
        self.builder.leave_node(at);
    }

    /// Records a token and its decoded spelling when available.
    fn numbered_token(
        &mut self,
        cursor: &WriteCursor,
        kind: Kind,
        from: Offset,
        to: Offset,
        text: StagedTokenText<'_>,
    ) {
        let ParserScratch { decodings, adapter } = &mut *self.scratch;
        let decoded = match text {
            StagedTokenText::Inline(value) => value,
            StagedTokenText::StagedResolved => {
                Some(NameText::from(adapter.resolved_text.0.as_str()))
            }
        };
        if cursor.holding == HoldState::Buffering {
            writer::buffer_token(
                &mut adapter.held_ops,
                &mut adapter.held_text,
                kind,
                from,
                to,
                decoded,
            );
            return;
        }
        self.builder.token(
            syntax_types::kind_bits(kind),
            FieldCode::from(Field::None),
            from,
            to,
        );
        if let Some(value) = decoded {
            self.parser.view.record(decodings, from, to, value);
        }
    }

    /// Writes one token of `kind` from `start` to `end` of `text`, with the text the library decoded from it.
    fn put(
        &mut self,
        cursor: &WriteCursor,
        base: TextIndex,
        kind: Kind,
        start: TextIndex,
        end: TextIndex,
        decoded: Option<NameText<'_>>,
    ) {
        let (from, to) = (schemas::offset(base, start), schemas::offset(base, end));
        self.numbered_token(cursor, kind, from, to, StagedTokenText::Inline(decoded));
    }

    /// Writes every token the library's tokenizer reads of the text `parser` reads, `shift` bytes into `text`, those inside the
    /// blocks it opens too, up to `limit`, and answers where the last one ends.
    fn tokens(
        &mut self,
        cursor: &WriteCursor,
        parser: &mut Parser<'_>,
        location: SourcePath<'_>,
        base: TextIndex,
        shift: TextIndex,
        limit: TextIndex,
    ) -> TextIndex {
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
                    self.put(cursor, base, kind, start, middle, None);
                    self.put(cursor, base, kind, middle, end, None);
                }
                (Pieces::Whole, Some(written)) => {
                    self.parser.targets.resolve_target_into(
                        location,
                        written,
                        &mut self.scratch.adapter.resolved_text,
                        &mut self.scratch.adapter.joined_text,
                        &mut self.scratch.adapter.path_parts,
                    );
                    let (from, to) = (schemas::offset(base, start), schemas::offset(base, end));
                    self.numbered_token(cursor, kind, from, to, StagedTokenText::StagedResolved);
                }
                (Pieces::Whole, None) => {
                    self.put(
                        cursor,
                        base,
                        kind,
                        start,
                        end,
                        schemas::decoded_text(&token),
                    );
                }
            }
            last = end;
            if let Kind::Token(lexeme) = kind
                && let MirrorToken::Closing(closed) = self.parser.tokens.mirror(lexeme)
            {
                let closing = Kind::Token(closed);
                let mut inside = None;
                let nested: Result<(), ParseError<()>> = parser.parse_nested_block(|inner| {
                    inside = Some(self.tokens(cursor, inner, location, base, shift, limit));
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
                        self.put(cursor, base, closing, inside_end, after, None);
                    }
                    (Err(_), None) if after > end => {
                        self.put(cursor, base, Kind::Extra(Extra::Error), end, after, None);
                    }
                    (Ok(()) | Err(_), Some(_) | None) => {}
                }
                last = after;
            }
        }
    }

    /// Writes the tokens of `text` up to `to`.
    fn advance(
        &mut self,
        cursor: &mut WriteCursor,
        text: CssText<'_>,
        location: SourcePath<'_>,
        base: TextIndex,
        to: TextIndex,
    ) {
        if to <= cursor.written {
            return;
        }
        let from = cursor.written;
        let mut parser = Parser::new(text.0.get(from.0..).unwrap_or_default());
        let reached = self.tokens(cursor, &mut parser, location, base, from, to);
        cursor.written = reached.max(to);
    }

    /// Emits one diagnostic and records it against `cursor.said`.
    fn emit_diagnostic(
        &mut self,
        cursor: &mut WriteCursor,
        base: TextIndex,
        diagnostic: ParseDiagnostic,
    ) {
        let span = schemas::diagnostic_span(base, &self.scratch.adapter.error_text, diagnostic);
        self.builder.diagnose(span.from, span.to, span.message);
        cursor.said = Count::from(usize::from(cursor.said).saturating_add(1));
    }

    /// Replays recorded structural parse events while interleaving tokens and diagnostics.
    fn replay_events(
        &mut self,
        cursor: &mut WriteCursor,
        source: ByteSlice<'_>,
        text: CssText<'_>,
        location: SourcePath<'_>,
        base: TextIndex,
    ) {
        for index in 0..self.scratch.adapter.parse_events.len() {
            let Some(event) = self.scratch.adapter.parse_events.get(index).copied() else {
                break;
            };
            match event {
                ParseEvent::Enter(node, at) => {
                    self.advance(cursor, text, location, base, at);
                    self.numbered_enter(cursor, Kind::Node(node), schemas::offset(base, at));
                }
                ParseEvent::EnterAtRule(at) => {
                    let keyword = schemas::keyword_start(text, cursor.written, at);
                    self.advance(cursor, text, location, base, keyword);
                    self.numbered_enter(
                        cursor,
                        Kind::Node(Node::AtRule),
                        schemas::offset(base, keyword),
                    );
                }
                ParseEvent::Leave(at) => {
                    let at = at.max(cursor.written);
                    self.advance(cursor, text, location, base, at);
                    self.numbered_leave(cursor, source, schemas::offset(base, at));
                }
                ParseEvent::Diagnose(diag_index) => {
                    if let Some(diagnostic) = self
                        .scratch
                        .adapter
                        .parse_diagnostics
                        .get(diag_index.0)
                        .copied()
                    {
                        self.emit_diagnostic(cursor, base, diagnostic);
                    }
                }
            }
        }
    }

    /// Reads `text` into the open stylesheet node and closes the stylesheet.
    fn sheet_into(&mut self, text: ByteSlice<'_>, at: SourcePath<'_>) -> WriteCursor {
        let mark = self
            .parser
            .instruments
            .enter(PointName::from(POINT_SHEET_INTO));
        let readable: &str = self.parser.trees.readable_text(text).0.into();
        let (base_len, sheet) = match readable.strip_prefix(BYTE_ORDER_MARK) {
            Some(rest) => (BYTE_ORDER_MARK.len_utf8(), rest),
            None => (0, readable),
        };
        let base = TextIndex(base_len);
        let raw_len = <&[u8]>::from(text).len();
        let length = Offset::from(TableOrdinal::from_index(raw_len).0);
        let adapter = &mut self.scratch.adapter;
        adapter.open.clear();
        adapter.open.push(OpenFrame {
            node: Node::Stylesheet,
            closing: OpenClosing::AtContent,
        });
        adapter.parse_events.clear();
        adapter.parse_diagnostics.clear();
        adapter.error_text.0.clear();
        self.content_end = TextIndex(0);

        let mut parser = Parser::new(sheet);
        self.stylesheet(&mut parser);

        let mut cursor = WriteCursor::default();
        writer::clear_replay_buffers(&mut self.scratch.adapter);

        if base.0 > 0 {
            let zero = TextIndex(0);
            self.put(
                &cursor,
                zero,
                Kind::Extra(Extra::ByteOrderMark),
                zero,
                base,
                None,
            );
        }
        let css_text = CssText(sheet);
        self.replay_events(&mut cursor, text, css_text, at, base);
        self.advance(&mut cursor, css_text, at, base, TextIndex(sheet.len()));
        let read = schemas::offset(base, TextIndex(sheet.len()));
        if read < length {
            let start = TextIndex(sheet.len());
            let end = TextIndex(raw_len.saturating_sub(base.0));
            self.put(&cursor, base, Kind::Extra(Extra::Error), start, end, None);
            let diagnostic = ParseDiagnostic::Static {
                message: ReportText::from(NOT_UTF8),
                start,
                end,
            };
            self.emit_diagnostic(&mut cursor, base, diagnostic);
        }
        self.numbered_leave(&mut cursor, text, length);
        self.parser.instruments.leave(mark, &[]);
        cursor
    }
}
