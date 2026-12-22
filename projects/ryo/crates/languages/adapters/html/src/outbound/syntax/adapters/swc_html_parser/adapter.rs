//! SWC constructs the native DOM. A source wrapper keeps its subtree and the tokenizer's
//! source-ordered leaves separately: repaired DOM order never invents lexical order or ranges.
use super::constants::{HTML_WHITESPACE, LEXICAL_POINT, NOT_UTF8, SMALL_ATTR_LIMIT};
use super::schemas;
use super::types::{HtmlScalar, Properties, PropertyOwner, RecordedToken, SourceLength};
use crate::domain::bases::interface::BasesServicePort;
use crate::domain::bases::types::{BaseHref, Targeting, Whose};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{BASE, EMPTY, HREF, TARGET_PROPERTY};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind, Property, Reference};
use crate::domain::tokens::types::Token;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::PropertyId;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::concepts::targets::types::WrittenTarget;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::{ByteSpan, ChildOrdinal, Position, TokenDemand, TokenProjection, TokenText};
use std::collections::HashSet;
use swc_atoms::Atom;
use swc_common::input::StringInput;
use swc_common::{BytePos, Span};
use swc_html_ast::{Attribute, Child, Element, Namespace, TokenAndSpan};
use swc_html_parser::error::Error;
use swc_html_parser::lexer::{Lexer, State};
use swc_html_parser::parser::input::ParserInput;
use swc_html_parser::parser::{Parser, ParserConfig};

/// The standards-compliant HTML tree builder.
#[derive(Debug)]
pub(super) struct SyntaxSwcHtmlParserAdapter<I, T, B> {
    /// Reads the valid UTF-8 prefix of the source.
    source: T,
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// Resolves URL-valued attributes against the document base.
    resolver: B,
}

impl<I, T, B> SyntaxSwcHtmlParserAdapter<I, T, B> {
    /// Bind the parser inputs selected by the provider.
    pub(super) const fn new(instruments: I, resolver: B, source: T) -> Self {
        Self {
            source,
            instruments,
            resolver,
        }
    }
}

/// The parser's input with its compact tokenizer stream retained for source reconstruction.
struct Recording<'a> {
    /// The tokenizer the parser reads through it.
    input: Lexer<'a, StringInput<'a>>,
    /// Merged lexical tokens recorded in tokenizer order without cloning AST payloads.
    tokens: Option<&'a mut Vec<RecordedToken>>,
}

/// Borrow a tokenizer for one SWC parser invocation.
trait HtmlTokenizerServicePort {
    /// Tokenizer with optional source recording.
    type Input<'a>: ParserInput;

    /// Read a validated prefix with optional lexical capture.
    fn input<'a>(
        &self,
        source: NameText<'a>,
        tokens: Option<&'a mut Vec<RecordedToken>>,
    ) -> Self::Input<'a>;
}

impl<Tree, I, T, B> HtmlTokenizerServicePort for SyntaxSwcHtmlParserReader<'_, Tree, I, T, B> {
    type Input<'a> = Recording<'a>;

    fn input<'a>(
        &self,
        source: NameText<'a>,
        tokens: Option<&'a mut Vec<RecordedToken>>,
    ) -> Self::Input<'a> {
        let text = <&str>::from(source);
        let input = Lexer::new(StringInput::new(
            text,
            BytePos(1),
            BytePos(u32::from(offset(SourceLength(text.len()))).saturating_add(1_u32)),
        ));
        Self::Input { input, tokens }
    }
}

impl Iterator for Recording<'_> {
    type Item = TokenAndSpan;

    fn next(&mut self) -> Option<Self::Item> {
        let token = self.input.next()?;
        if let Some(tokens) = self.tokens.as_deref_mut()
            && let Some(kind) = schemas::token_kind(&token.token)
        {
            let from = start(token.span);
            let to = end(token.span);
            if kind == Token::Characters
                && let Some(last) = tokens.last_mut()
                && last.kind == Token::Characters
                && from <= last.to
            {
                last.to = last.to.max(to);
            } else {
                tokens.push(RecordedToken { kind, from, to });
            }
        }
        Some(token)
    }
}

impl ParserInput for Recording<'_> {
    fn start_pos(&mut self) -> BytePos {
        self.input.start_pos()
    }

    fn last_pos(&mut self) -> BytePos {
        self.input.last_pos()
    }

    fn take_errors(&mut self) -> Vec<Error> {
        self.input.take_errors()
    }

    fn set_last_start_tag_name(&mut self, tag_name: &Atom) {
        self.input.set_last_start_tag_name(tag_name);
    }

    fn set_input_state(&mut self, state: State) {
        self.input.set_input_state(state);
    }

    fn set_adjusted_current_node_to_html_namespace(&mut self, value: bool) {
        self.input
            .set_adjusted_current_node_to_html_namespace(value);
    }
}

/// Where `span` starts in the file: the library counts bytes from 1.
fn start(span: Span) -> Offset {
    Offset::from(span.lo.0.saturating_sub(1_u32))
}

/// Where `span` ends in the file: the library counts bytes from 1.
fn end(span: Span) -> Offset {
    Offset::from(span.hi.0.saturating_sub(1_u32))
}

/// The role a node of `kind` has under its parent, as the code the tree holds.
fn field(kind: Kind) -> FieldCode {
    FieldCode::from(Field::from(kind))
}

/// The offset a length of the text reaches.
fn offset(value: SourceLength) -> Offset {
    Offset::from(u32::try_from(value.0).unwrap_or(u32::MAX))
}

/// The `href` of the first `<base>` element of the document that has one, in tree order, template contents left out.
fn base_href(children: &[Child]) -> Option<WrittenTarget<'_>> {
    children.iter().find_map(|item| {
        let Child::Element(value) = item else {
            return None;
        };
        if value.tag_name == BASE
            && let Some(href) = value
                .attributes
                .iter()
                .find(|attribute| attribute.name == HREF && attribute.namespace.is_none())
                .and_then(|attribute| attribute.value.as_deref())
        {
            return Some(WrittenTarget(NameText::from(
                href.trim_matches(HTML_WHITESPACE),
            )));
        }
        base_href(&value.children)
    })
}

impl<I: Instruments, T: Trees + Send + Sync + 'static, B: BasesServicePort + Send + Sync + 'static>
    SyntaxReadServicePort<I> for SyntaxSwcHtmlParserAdapter<I, T, B>
{
    type Scratch = ();
    fn scratch(&self) -> Self::Scratch {}
    type Reader<'a, Tree: TreeRead> = SyntaxSwcHtmlParserReader<'a, Tree, I, T, B>;
}

/// The worker and its destination for one HTML file. SWC keeps no buffers across visits.
pub(super) struct SyntaxSwcHtmlParserReader<'a, Tree, I, T, B> {
    /// The source, base URL and lexical readers configured at the edge.
    worker: &'a SyntaxSwcHtmlParserAdapter<I, T, B>,
    /// Destination selected by the engine for this visit.
    tree: &'a mut Tree,
}

impl<'a, Tree, I, T, B>
    From<(
        &'a SyntaxSwcHtmlParserAdapter<I, T, B>,
        &'a mut Tree,
        &'a mut (),
    )> for SyntaxSwcHtmlParserReader<'a, Tree, I, T, B>
{
    fn from(
        (worker, tree, ()): (
            &'a SyntaxSwcHtmlParserAdapter<I, T, B>,
            &'a mut Tree,
            &'a mut (),
        ),
    ) -> Self {
        Self { worker, tree }
    }
}

impl<Tree: TreeRead, I: Instruments, T: Trees, B: BasesServicePort>
    SyntaxSwcHtmlParserReader<'_, Tree, I, T, B>
{
    /// Forward parser reports in SWC order.
    fn errors(&mut self, errors: Vec<Error>) {
        for error in errors {
            let message = error.message();
            let span = error.into_inner().0;
            let location = if span.is_dummy() {
                ByteSpan::NO_SPAN
            } else {
                ByteSpan {
                    start: start(span),
                    end: end(span),
                }
            };
            self.diagnose(
                NameText::from(message.as_ref()),
                location.start,
                location.end,
            );
        }
    }

    /// Opens a node of `kind` that starts at `start`.
    fn enter(&mut self, kind: Kind, start: Offset) {
        self.tree
            .enter_node(syntax_types::kind_bits(kind), field(kind), start);
    }

    /// Opens a node of `kind` the parser implied: it has no bytes of its own and no location.
    fn imply(&mut self, kind: Kind) {
        self.tree
            .enter_unlocated_node(syntax_types::kind_bits(kind), field(kind));
    }

    /// Gives the node open a property: its number and its value.
    fn property(&mut self, id: PropertyId, value: NameText<'_>) {
        self.tree.node_property(id, value);
    }

    /// Closes the node open where it ends.
    fn leave(&mut self, end: Offset) {
        self.tree.leave_node(end);
    }

    /// Reports what the library said of the file.
    fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset) {
        self.tree.diagnose(start, end, message);
    }

    /// Opens a node of `kind` at `span`, or one the parser implied, with no bytes of its own, when the span is the library's dummy.
    fn enter_dom(&mut self, kind: Node, span: Span) {
        if span.is_dummy() {
            self.imply(Kind::Node(kind));
        } else {
            self.enter(Kind::Node(kind), start(span));
        }
    }

    /// Publish native scalar properties with their node. Only demanded
    /// token views need a reference back to the live DOM.
    fn properties<'dom>(&mut self, owners: &mut Vec<PropertyOwner<'dom>>, owner: Properties<'dom>) {
        for HtmlScalar { key, value } in values(owner) {
            self.property(PropertyId::from(key), value);
        }
        if self.tree.token_demand() == TokenDemand::WithTokens {
            let id = Position::from(
                u32::try_from(self.tree.kind_codes().len().saturating_sub(1)).unwrap_or(u32::MAX),
            );
            owners.push(PropertyOwner { parent: id, owner });
        }
    }

    /// Emits one deduplicated attribute node and its scalar properties.
    fn emit_attribute<'dom>(
        &mut self,
        owners: &mut Vec<PropertyOwner<'dom>>,
        namespace: NameText<'_>,
        tag_name: NameText<'_>,
        attribute: &'dom Attribute,
        at: &Targeting<'_>,
    ) {
        self.enter_dom(Node::Attribute, attribute.span);
        let attribute_namespace = attribute
            .namespace
            .as_ref()
            .map_or(EMPTY, Namespace::as_str);
        let written = attribute.value.as_deref().unwrap_or_default();
        self.properties(owners, Properties::Attribute(attribute));
        // What a URL-valued attribute points at is resolved as a link is; its value as written stays its `value`.
        if Reference::from((
            [namespace, tag_name],
            [
                NameText::from(attribute_namespace),
                NameText::from(attribute.name.as_ref()),
            ],
        )) == Reference::Url
        {
            let whose = if <&str>::from(tag_name) == BASE {
                Whose::Base
            } else {
                Whose::Other
            };
            let target = self.worker.resolver.resolved(
                at,
                WrittenTarget(NameText::from(written.trim_matches(HTML_WHITESPACE))),
                whose,
            );
            self.tree
                .node_property(TARGET_PROPERTY, NameText::from(&target));
        }
        self.leave(end(attribute.span));
    }

    /// Writes an element: its name and namespace, its attributes, the first of each expanded name, a URL-valued one with its target
    /// resolved against `at`, its children and its template contents.
    fn element<'dom>(
        &mut self,
        owners: &mut Vec<PropertyOwner<'dom>>,
        value: &'dom Element,
        at: &Targeting<'_>,
    ) {
        self.enter_dom(Node::Element, value.span);
        let namespace = NameText::from(value.namespace.as_str());
        let tag_name = NameText::from(value.tag_name.as_ref());
        self.properties(owners, Properties::Element(value));
        // SWC retains duplicate source attributes; the DOM keeps the first expanded name.
        if value.attributes.len() <= SMALL_ATTR_LIMIT {
            for (idx, attribute) in value.attributes.iter().enumerate() {
                let duplicate = value.attributes.get(..idx).is_some_and(|prior| {
                    prior.iter().any(|seen| {
                        seen.namespace == attribute.namespace && seen.name == attribute.name
                    })
                });
                if !duplicate {
                    self.emit_attribute(owners, namespace, tag_name, attribute, at);
                }
            }
        } else {
            let mut names = HashSet::with_capacity(value.attributes.len());
            for attribute in &value.attributes {
                if names.insert((attribute.namespace, attribute.name.as_ref())) {
                    self.emit_attribute(owners, namespace, tag_name, attribute, at);
                }
            }
        }
        for item in &value.children {
            self.child(owners, item, at);
        }
        if let Some(fragment) = &value.content {
            self.enter_dom(Node::DocumentFragment, fragment.span);
            for item in &fragment.children {
                self.child(owners, item, at);
            }
            self.leave(end(fragment.span));
        }
        self.leave(end(value.span));
    }

    /// Writes a child of an element or of the document, in the file at `at`: an element, a doctype, a text or a comment.
    fn child<'dom>(
        &mut self,
        owners: &mut Vec<PropertyOwner<'dom>>,
        value: &'dom Child,
        at: &Targeting<'_>,
    ) {
        let kind = schemas::child_kind(value);
        match value {
            Child::Element(elem) => self.element(owners, elem, at),
            Child::DocumentType(doctype) => {
                self.enter_dom(kind, doctype.span);
                self.properties(owners, Properties::Doctype(doctype));
                self.leave(end(doctype.span));
            }
            Child::Text(text) => {
                self.enter_dom(kind, text.span);
                self.properties(owners, Properties::Data(NameText::from(text.data.as_ref())));
                self.leave(end(text.span));
            }
            Child::Comment(comment) => {
                self.enter_dom(kind, comment.span);
                self.properties(
                    owners,
                    Properties::Data(NameText::from(comment.data.as_ref())),
                );
                self.leave(end(comment.span));
            }
        }
    }
}

/// Native scalars in property order. Empty values remain present for named
/// attributes, text and comments even when the source has no written bytes.
fn values(owner: Properties<'_>) -> impl Iterator<Item = HtmlScalar<'_>> {
    let entries = match owner {
        Properties::Document(doc) => [
            Some((Property::DocumentMode, doc.mode.as_str())),
            None,
            None,
            None,
        ],
        Properties::Element(element) => [
            Some((Property::Name, element.tag_name.as_ref())),
            Some((Property::Namespace, element.namespace.as_str())),
            None,
            None,
        ],
        Properties::Attribute(attribute) => [
            Some((Property::Name, attribute.name.as_ref())),
            Some((
                Property::Namespace,
                attribute
                    .namespace
                    .as_ref()
                    .map_or(EMPTY, Namespace::as_str),
            )),
            Some((
                Property::Prefix,
                attribute.prefix.as_deref().unwrap_or_default(),
            )),
            Some((
                Property::Value,
                attribute.value.as_deref().unwrap_or_default(),
            )),
        ],
        Properties::Doctype(doctype) => [
            Some((Property::Name, doctype.name.as_deref().unwrap_or_default())),
            Some((
                Property::PublicId,
                doctype.public_id.as_deref().unwrap_or_default(),
            )),
            Some((
                Property::SystemId,
                doctype.system_id.as_deref().unwrap_or_default(),
            )),
            None,
        ],
        Properties::Data(value) => [
            Some((Property::Value, <&str>::from(value))),
            None,
            None,
            None,
        ],
    };
    entries.into_iter().flatten().map(|(key, text)| HtmlScalar {
        key,
        value: NameText::from(text),
    })
}

/// Merge the tokenizer's source spans with uncovered bytes. The repaired DOM
/// is the source wrapper's first child whenever SWC returned a document.
fn lexical(
    tokens: &[RecordedToken],
    readable: Offset,
    length: Offset,
    first: ChildOrdinal,
) -> impl Iterator<Item = TokenProjection<'_>> {
    let mut cursor = Offset::from(0_u32);
    tokens
        .iter()
        .map(Some)
        .chain(std::iter::once(None))
        .flat_map(move |each| {
            let from = each.map_or(readable, |token| token.from);
            let gap = (cursor < from).then_some((Kind::Extra(Extra::Error), cursor, from));
            let token = each.and_then(|token| {
                let written = (cursor <= from && from < token.to).then_some((
                    Kind::Token(token.kind),
                    from,
                    token.to,
                ));
                cursor = cursor.max(token.to);
                written
            });
            [gap, token].into_iter().flatten()
        })
        .chain((readable < length).then_some((Kind::Extra(Extra::Error), readable, length)))
        .enumerate()
        .map(move |(index, (kind, start, end))| TokenProjection {
            parent: Position::from(0_u32),
            ordinal: ChildOrdinal::from(
                u32::from(first).saturating_add(u32::try_from(index).unwrap_or(u32::MAX)),
            ),
            kind: syntax_types::kind_bits(kind),
            field: field(kind),
            span: ByteSpan { start, end },
            text: TokenText::AsWritten,
        })
}

impl<Tree: TreeRead, I: Instruments, T: Trees, B: BasesServicePort> BoundSyntaxServicePort
    for SyntaxSwcHtmlParserReader<'_, Tree, I, T, B>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let worker = self.worker;
        let mark = worker.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxSwcHtmlParserAdapter.read)
        )));
        let text: &[u8] = request.source.into();
        let source = <&str>::from(worker.source.readable_text(request.source).0);
        let readable = source.len();
        let demand = self.tree.token_demand();
        self.tree.defer_tokens();
        let mut tokens = Vec::new();
        let recording = (demand == TokenDemand::WithTokens).then(|| {
            tokens.reserve((readable / 4).max(32));
            &mut tokens
        });
        let input = self.input(NameText::from(source), recording);
        let mut parser = Parser::new(
            input,
            ParserConfig {
                scripting_enabled: true,
                ..ParserConfig::default()
            },
        );
        let parsed = parser.parse_document();
        let mut errors = parser.take_errors();
        drop(parser);
        self.enter(Kind::Node(Node::SourceFile), Offset::from(0_u32));
        let document = match parsed {
            Ok(document) => Some(document),
            Err(error) => {
                errors.push(error);
                None
            }
        };
        let mut owners = Vec::new();
        if let Some(document) = &document {
            self.enter_dom(Node::Document, document.span);
            self.properties(&mut owners, Properties::Document(document));
            let targeting = worker.resolver.based(
                request.path,
                base_href(&document.children).map_or(BaseHref::Absent, BaseHref::Declared),
            );
            for item in &document.children {
                self.child(&mut owners, item, &targeting);
            }
            self.leave(end(document.span));
        }
        self.errors(errors);
        if readable < text.len() {
            self.diagnose(
                NameText::from(NOT_UTF8),
                offset(SourceLength(readable)),
                offset(SourceLength(text.len())),
            );
        }
        let length = offset(SourceLength(text.len()));
        self.leave(length);
        if demand == TokenDemand::WithTokens {
            let lexical_mark = worker.instruments.enter(PointName::from(LEXICAL_POINT));
            let properties = owners
                .into_iter()
                .flat_map(|PropertyOwner { parent, owner }| {
                    values(owner)
                        .filter(|HtmlScalar { key, value }| {
                            *key == Property::Value || !<&str>::from(*value).is_empty()
                        })
                        .enumerate()
                        .map(move |(index, HtmlScalar { key, value })| {
                            let kind = Kind::Node(Node::from(key));
                            TokenProjection {
                                parent,
                                ordinal: ChildOrdinal::from(
                                    u32::try_from(index).unwrap_or(u32::MAX),
                                ),
                                kind: syntax_types::kind_bits(kind),
                                field: field(kind),
                                span: ByteSpan::NO_SPAN,
                                text: TokenText::Decoded(value),
                            }
                        })
                });
            let first = ChildOrdinal::from(u32::from(document.is_some()));
            let source_tokens = lexical(&tokens, offset(SourceLength(readable)), length, first);
            let _mixed = self
                .tree
                .materialize_tokens(properties.chain(source_tokens));
            worker.instruments.leave(lexical_mark, &[]);
        }
        worker.instruments.leave(mark, &[]);
        Ok(())
    }
}
