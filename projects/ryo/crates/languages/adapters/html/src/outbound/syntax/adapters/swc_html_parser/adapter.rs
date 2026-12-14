//! SWC constructs the native DOM. A source wrapper keeps its subtree and the tokenizer's
//! source-ordered leaves separately: repaired DOM order never invents lexical order or ranges.

use super::{
    constants::{HTML_WHITESPACE, NOT_UTF8, SMALL_ATTR_LIMIT},
    types::{LexicalWriter, PropertyValue, RecordedToken, Recording, SourceLength},
    writer::service::{Numbered, Output},
};
use crate::domain::{
    bases::{
        interface::{Bases as _, ReadBase as _},
        service::BasesService,
        types::{BaseReader, Targeting, UrlBuffer, Whose},
    },
    extras::types::Extra,
    nodes::types::Node,
    syntax::{
        constants::{BASE, EMPTY, HREF, TARGET_PROPERTY},
        service::{property_id, property_node, url_valued},
        types::{Kind, Property, Reference},
    },
    tokens::types::Token,
};
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{
    ByteSpan, FileTreeWriter, NO_SPAN, NameText, Offset, Trees, WalkError, WalkRequest,
    WrittenTarget,
};
use std::collections::HashSet;
use swc_atoms::Atom;
use swc_common::{BytePos, Span, input::StringInput};
use swc_html_ast::{Attribute, Child, Element, Namespace, TokenAndSpan};
use swc_html_parser::{
    error::Error,
    lexer::{Lexer, State},
    parser::{Parser, ParserConfig, input::ParserInput},
};

/// The standards-compliant HTML tree builder.
#[derive(Debug)]
pub(super) struct SyntaxSwcHtmlParserAdapter<I, T> {
    /// Reads the valid UTF-8 prefix of the source.
    source: T,
    /// The instrument kit supplied by the language composition root.
    writer: LexicalWriter<I>,
    /// Determines the document base before URL resolution.
    bases: BaseReader<I>,
}

impl<I, T> SyntaxSwcHtmlParserAdapter<I, T> {
    /// Bind the parser inputs selected by the provider.
    pub(super) const fn new(instruments: I, bases: BaseReader<I>, source: T) -> Self {
        Self {
            source,
            writer: LexicalWriter { instruments },
            bases,
        }
    }
}

impl<I: ParserInput> Iterator for Recording<'_, I> {
    type Item = TokenAndSpan;

    fn next(&mut self) -> Option<Self::Item> {
        let token = self.input.next()?;
        if let Some(kind) = super::schemas::token_kind(&token.token) {
            let from = start(token.span);
            let to = end(token.span);
            if kind == Token::Characters
                && let Some(last) = self.tokens.last_mut()
                && last.kind == Token::Characters
                && from <= last.to
            {
                last.to = last.to.max(to);
            } else {
                self.tokens.push(RecordedToken { kind, from, to });
            }
        }
        Some(token)
    }
}

impl<I: ParserInput> ParserInput for Recording<'_, I> {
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

/// The offset a length of the text reaches.
fn offset(value: SourceLength) -> Offset {
    Offset::from(u32::try_from(value.0).unwrap_or(u32::MAX))
}

/// Where `span` starts in the file: the library counts bytes from 1.
fn start(span: Span) -> Offset {
    Offset::from(span.lo.0.saturating_sub(1_u32))
}

/// Where `span` ends in the file: the library counts bytes from 1.
fn end(span: Span) -> Offset {
    Offset::from(span.hi.0.saturating_sub(1_u32))
}

/// Opens a node of `kind` at `span`, or one the parser implied, with no bytes of its own, when the span is the library's dummy.
fn enter(out: &mut impl Output, kind: Node, span: Span) {
    if span.is_dummy() {
        out.imply(Kind::Node(kind));
    } else {
        out.enter(Kind::Node(kind), start(span));
    }
}

/// The typed fields readers use come directly from SWC. Each property is also a node of its
/// own under the node, with no bytes of its own, whose value is the property's: the structure a rule reads the name or the value
/// of an element or an attribute by. A property the DOM leaves empty has none, except a value, which an attribute, a text and a
/// comment always have.
fn properties(out: &mut impl Output, values: &[PropertyValue<'_>]) {
    for PropertyValue { key, value } in values {
        out.property(property_id(*key), *value);
    }
    for PropertyValue { key, value } in values {
        if <&str>::from(*value).is_empty() && *key != Property::Value {
            continue;
        }
        out.leaf(Kind::Node(property_node(*key)), *value);
    }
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

/// Emits one deduplicated attribute node and its scalar properties.
fn emit_attribute(
    out: &mut impl Output,
    namespace: NameText<'_>,
    tag_name: NameText<'_>,
    attribute: &Attribute,
    at: &Targeting<'_>,
    url_scratch: &mut UrlBuffer,
) {
    enter(out, Node::Attribute, attribute.span);
    let attribute_namespace = attribute
        .namespace
        .as_ref()
        .map_or(EMPTY, Namespace::as_str);
    let written = attribute.value.as_deref().unwrap_or_default();
    properties(
        out,
        &[
            PropertyValue {
                key: Property::Name,
                value: NameText::from(attribute.name.as_ref()),
            },
            PropertyValue {
                key: Property::Namespace,
                value: NameText::from(attribute_namespace),
            },
            PropertyValue {
                key: Property::Prefix,
                value: NameText::from(attribute.prefix.as_deref().unwrap_or_default()),
            },
            PropertyValue {
                key: Property::Value,
                value: NameText::from(written),
            },
        ],
    );
    // What a URL-valued attribute points at is resolved as a link is; its value as written stays its `value`.
    if url_valued(
        [namespace, tag_name],
        [
            NameText::from(attribute_namespace),
            NameText::from(attribute.name.as_ref()),
        ],
    ) == Reference::Url
    {
        let whose = if <&str>::from(tag_name) == BASE {
            Whose::Base
        } else {
            Whose::Other
        };
        let target = BasesService.resolved(
            at,
            WrittenTarget(NameText::from(written.trim_matches(HTML_WHITESPACE))),
            whose,
            url_scratch,
        );
        out.property(TARGET_PROPERTY, target);
    }
    out.leave(end(attribute.span));
}

/// Writes an element: its name and namespace, its attributes, the first of each expanded name, a URL-valued one with its target
/// resolved against `at`, its children and its template contents.
fn element(
    out: &mut impl Output,
    value: &Element,
    at: &Targeting<'_>,
    url_scratch: &mut UrlBuffer,
) {
    enter(out, Node::Element, value.span);
    let namespace = NameText::from(value.namespace.as_str());
    let tag_name = NameText::from(value.tag_name.as_ref());
    properties(
        out,
        &[
            PropertyValue {
                key: Property::Name,
                value: tag_name,
            },
            PropertyValue {
                key: Property::Namespace,
                value: namespace,
            },
        ],
    );
    // SWC retains duplicate source attributes; the DOM keeps the first expanded name.
    if value.attributes.len() <= SMALL_ATTR_LIMIT {
        for (idx, attribute) in value.attributes.iter().enumerate() {
            let duplicate = value.attributes.get(..idx).is_some_and(|prior| {
                prior.iter().any(|seen| {
                    seen.namespace == attribute.namespace && seen.name == attribute.name
                })
            });
            if !duplicate {
                emit_attribute(out, namespace, tag_name, attribute, at, url_scratch);
            }
        }
    } else {
        let mut names = HashSet::with_capacity(value.attributes.len());
        for attribute in &value.attributes {
            if names.insert((attribute.namespace, attribute.name.as_ref())) {
                emit_attribute(out, namespace, tag_name, attribute, at, url_scratch);
            }
        }
    }
    for item in &value.children {
        child(out, item, at, url_scratch);
    }
    if let Some(fragment) = &value.content {
        enter(out, Node::DocumentFragment, fragment.span);
        for item in &fragment.children {
            child(out, item, at, url_scratch);
        }
        out.leave(end(fragment.span));
    }
    out.leave(end(value.span));
}

/// Writes a child of an element or of the document, in the file at `at`: an element, a doctype, a text or a comment.
fn child(out: &mut impl Output, value: &Child, at: &Targeting<'_>, url_scratch: &mut UrlBuffer) {
    let kind = super::schemas::child_kind(value);
    match value {
        Child::Element(elem) => element(out, elem, at, url_scratch),
        Child::DocumentType(doctype) => {
            enter(out, kind, doctype.span);
            properties(
                out,
                &[
                    PropertyValue {
                        key: Property::Name,
                        value: NameText::from(doctype.name.as_deref().unwrap_or_default()),
                    },
                    PropertyValue {
                        key: Property::PublicId,
                        value: NameText::from(doctype.public_id.as_deref().unwrap_or_default()),
                    },
                    PropertyValue {
                        key: Property::SystemId,
                        value: NameText::from(doctype.system_id.as_deref().unwrap_or_default()),
                    },
                ],
            );
            out.leave(end(doctype.span));
        }
        Child::Text(text) => {
            enter(out, kind, text.span);
            properties(
                out,
                &[PropertyValue {
                    key: Property::Value,
                    value: NameText::from(text.data.as_ref()),
                }],
            );
            out.leave(end(text.span));
        }
        Child::Comment(comment) => {
            enter(out, kind, comment.span);
            properties(
                out,
                &[PropertyValue {
                    key: Property::Value,
                    value: NameText::from(comment.data.as_ref()),
                }],
            );
            out.leave(end(comment.span));
        }
    }
}

impl<I: ryo_language::Instruments, T: Trees + Send + Sync + 'static> SyntaxOutboundPort<I>
    for SyntaxSwcHtmlParserAdapter<I, T>
{
    type Scratch = ();
    type Reader<'a, 'tree: 'a> = SyntaxSwcHtmlParserReader<'a, 'tree, I, T>;
}

/// The worker and its destination for one HTML file. SWC keeps no buffers across visits.
pub(super) struct SyntaxSwcHtmlParserReader<'a, 'tree, I, T> {
    /// The source, base URL and lexical readers configured at the edge.
    worker: &'a SyntaxSwcHtmlParserAdapter<I, T>,
    /// The numbered file tree for this visit.
    writer: Numbered<'a, 'tree, I>,
}

impl<'a, 'tree, I, T>
    From<(
        &'a SyntaxSwcHtmlParserAdapter<I, T>,
        &'a mut FileTreeWriter<'tree, I>,
        &'a mut (),
    )> for SyntaxSwcHtmlParserReader<'a, 'tree, I, T>
{
    fn from(
        (worker, writer, ()): (
            &'a SyntaxSwcHtmlParserAdapter<I, T>,
            &'a mut FileTreeWriter<'tree, I>,
            &'a mut (),
        ),
    ) -> Self {
        Self {
            worker,
            writer: Numbered(writer),
        }
    }
}

impl<I: ryo_language::Instruments, T: Trees> SyntaxReadServicePort
    for SyntaxSwcHtmlParserReader<'_, '_, I, T>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let worker = self.worker;
        let mark = worker
            .writer
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxSwcHtmlParserAdapter.read)
            )));
        let out = &mut self.writer;
        let text: &[u8] = request.source.into();
        let source = <&str>::from(worker.source.readable_text(request.source).0);
        let readable = source.len();
        let lexer = Lexer::new(StringInput::new(
            source,
            BytePos(1),
            BytePos(u32::from(offset(SourceLength(readable))).saturating_add(1_u32)),
        ));
        let mut tokens = Vec::with_capacity((readable / 4_usize).max(32_usize));
        let mut parser = Parser::new(
            Recording {
                input: lexer,
                tokens: &mut tokens,
            },
            ParserConfig {
                scripting_enabled: true,
                ..ParserConfig::default()
            },
        );
        let document = parser.parse_document();
        let mut errors = parser.take_errors();
        drop(parser);
        out.enter(Kind::Node(Node::SourceFile), Offset::from(0_u32));
        match document {
            Ok(document) => {
                enter(out, Node::Document, document.span);
                properties(
                    out,
                    &[PropertyValue {
                        key: Property::DocumentMode,
                        value: NameText::from(document.mode.as_str()),
                    }],
                );
                let targeting = worker
                    .bases
                    .based(request.path, base_href(&document.children));
                let mut url_scratch = UrlBuffer::default();
                for item in &document.children {
                    child(out, item, &targeting, &mut url_scratch);
                }
                out.leave(end(document.span));
            }
            Err(error) => errors.push(error),
        }
        for error in errors {
            let message = error.message();
            let span = error.into_inner().0;
            let location = if span.is_dummy() {
                NO_SPAN
            } else {
                ByteSpan {
                    start: start(span),
                    end: end(span),
                }
            };
            out.diagnose(
                NameText::from(message.as_ref()),
                location.start,
                location.end,
            );
        }
        worker
            .writer
            .lexical(out, &tokens, offset(SourceLength(readable)));
        if readable < text.len() {
            out.token(
                Kind::Extra(Extra::Error),
                offset(SourceLength(readable)),
                offset(SourceLength(text.len())),
            );
            out.diagnose(
                NameText::from(NOT_UTF8),
                offset(SourceLength(readable)),
                offset(SourceLength(text.len())),
            );
        }
        out.leave(offset(SourceLength(text.len())));
        worker.writer.instruments.leave(mark, &[]);
        Ok(())
    }
}
