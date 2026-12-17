//! Emit the repaired DOM and the original source-ordered tokens through the same tree writer.
use super::constants::{HTML_WHITESPACE, LEXICAL_POINT, SMALL_ATTR_LIMIT};
use super::types::{PropertyValue, RecordedToken};
use crate::domain::bases::interface::BasesServicePort;
use crate::domain::bases::types::{Targeting, Whose};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{BASE, EMPTY, TARGET_PROPERTY};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind, Property, Reference};
use ryo_language::ByteSpan;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::PropertyId;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::targets::types::WrittenTarget;
use std::collections::HashSet;
use swc_common::Span;
use swc_html_ast::{Attribute, Child, Element, Namespace};

/// Where `span` starts in the file: the library counts bytes from 1.
pub(super) fn start(span: Span) -> Offset {
    Offset::from(span.lo.0.saturating_sub(1_u32))
}

/// Where `span` ends in the file: the library counts bytes from 1.
pub(super) fn end(span: Span) -> Offset {
    Offset::from(span.hi.0.saturating_sub(1_u32))
}

/// Output bound to one visit and the worker's URL resolution policy.
pub(super) struct Numbered<'a, Tree, I, B> {
    /// Destination selected by the engine.
    tree: &'a mut Tree,
    /// Root recorder shared with the parser.
    instruments: &'a I,
    /// Resolve document links using the same policy that selected the base.
    resolver: &'a B,
}

impl<'a, Tree, I, B> Numbered<'a, Tree, I, B> {
    /// Bind the destination and worker before the first event.
    pub(super) fn new(tree: &'a mut Tree, instruments: &'a I, resolver: &'a B) -> Self {
        Self {
            tree,
            instruments,
            resolver,
        }
    }
}

/// The role a node of `kind` has under its parent, as the code the tree holds.
fn field(kind: Kind) -> FieldCode {
    FieldCode::from(Field::from(kind))
}

impl<Tree: TreeRead, I: Instruments, B: BasesServicePort> Numbered<'_, Tree, I, B> {
    /// Opens a node of `kind` that starts at `start`.
    pub(super) fn enter(&mut self, kind: Kind, start: Offset) {
        self.tree
            .enter_node(syntax_types::kind_bits(kind), field(kind), start);
    }

    /// Opens a node of `kind` the parser implied: it has no bytes of its own and no location.
    fn imply(&mut self, kind: Kind) {
        self.tree
            .enter_unlocated_node(syntax_types::kind_bits(kind), field(kind));
    }

    /// Writes a leaf with no bytes of its own whose text is `value`: a property of the node open, as its own element.
    fn leaf(&mut self, kind: Kind, value: NameText<'_>) {
        // A token of its own: the decoded text is its word, and it has no place in the file's bytes.
        self.tree.decoded_token(
            syntax_types::kind_bits(kind),
            field(kind),
            ByteSpan::NO_SPAN.start,
            ByteSpan::NO_SPAN.end,
            value,
        );
    }

    /// Gives the node open a property: its number and its value.
    fn property(&mut self, id: PropertyId, value: NameText<'_>) {
        self.tree.node_property(id, value);
    }

    /// Closes the node open where it ends.
    pub(super) fn leave(&mut self, end: Offset) {
        self.tree.leave_node(end);
    }

    /// Writes a token or an extra, a node with no children.
    pub(super) fn token(&mut self, kind: Kind, start: Offset, end: Offset) {
        self.tree
            .token(syntax_types::kind_bits(kind), field(kind), start, end);
    }

    /// Reports what the library said of the file.
    pub(super) fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset) {
        self.tree.diagnose(start, end, message);
    }
    /// Opens a node of `kind` at `span`, or one the parser implied, with no bytes of its own, when the span is the library's dummy.
    pub(super) fn enter_dom(&mut self, kind: Node, span: Span) {
        if span.is_dummy() {
            self.imply(Kind::Node(kind));
        } else {
            self.enter(Kind::Node(kind), start(span));
        }
    }

    /// The typed fields readers use come directly from SWC. Each property is also a node of its
    /// own under the node, with no bytes of its own, whose value is the property's: the structure a rule reads the name or the value
    /// of an element or an attribute by. A property the DOM leaves empty has none, except a value, which an attribute, a text and a
    /// comment always have.
    pub(super) fn properties(&mut self, values: &[PropertyValue<'_>]) {
        for PropertyValue { key, value } in values {
            self.property(PropertyId::from(*key), *value);
        }
        for PropertyValue { key, value } in values {
            if <&str>::from(*value).is_empty() && *key != Property::Value {
                continue;
            }
            self.leaf(Kind::Node(Node::from(*key)), *value);
        }
    }

    /// Emits one deduplicated attribute node and its scalar properties.
    fn emit_attribute(
        &mut self,
        namespace: NameText<'_>,
        tag_name: NameText<'_>,
        attribute: &Attribute,
        at: &Targeting<'_>,
    ) {
        self.enter_dom(Node::Attribute, attribute.span);
        let attribute_namespace = attribute
            .namespace
            .as_ref()
            .map_or(EMPTY, Namespace::as_str);
        let written = attribute.value.as_deref().unwrap_or_default();
        self.properties(&[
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
        ]);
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
            let target = self.resolver.resolved(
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
    fn element(&mut self, value: &Element, at: &Targeting<'_>) {
        self.enter_dom(Node::Element, value.span);
        let namespace = NameText::from(value.namespace.as_str());
        let tag_name = NameText::from(value.tag_name.as_ref());
        self.properties(&[
            PropertyValue {
                key: Property::Name,
                value: tag_name,
            },
            PropertyValue {
                key: Property::Namespace,
                value: namespace,
            },
        ]);
        // SWC retains duplicate source attributes; the DOM keeps the first expanded name.
        if value.attributes.len() <= SMALL_ATTR_LIMIT {
            for (idx, attribute) in value.attributes.iter().enumerate() {
                let duplicate = value.attributes.get(..idx).is_some_and(|prior| {
                    prior.iter().any(|seen| {
                        seen.namespace == attribute.namespace && seen.name == attribute.name
                    })
                });
                if !duplicate {
                    self.emit_attribute(namespace, tag_name, attribute, at);
                }
            }
        } else {
            let mut names = HashSet::with_capacity(value.attributes.len());
            for attribute in &value.attributes {
                if names.insert((attribute.namespace, attribute.name.as_ref())) {
                    self.emit_attribute(namespace, tag_name, attribute, at);
                }
            }
        }
        for item in &value.children {
            self.child(item, at);
        }
        if let Some(fragment) = &value.content {
            self.enter_dom(Node::DocumentFragment, fragment.span);
            for item in &fragment.children {
                self.child(item, at);
            }
            self.leave(end(fragment.span));
        }
        self.leave(end(value.span));
    }

    /// Writes a child of an element or of the document, in the file at `at`: an element, a doctype, a text or a comment.
    pub(super) fn child(&mut self, value: &Child, at: &Targeting<'_>) {
        let kind = super::schemas::child_kind(value);
        match value {
            Child::Element(elem) => self.element(elem, at),
            Child::DocumentType(doctype) => {
                self.enter_dom(kind, doctype.span);
                self.properties(&[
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
                ]);
                self.leave(end(doctype.span));
            }
            Child::Text(text) => {
                self.enter_dom(kind, text.span);
                self.properties(&[PropertyValue {
                    key: Property::Value,
                    value: NameText::from(text.data.as_ref()),
                }]);
                self.leave(end(text.span));
            }
            Child::Comment(comment) => {
                self.enter_dom(kind, comment.span);
                self.properties(&[PropertyValue {
                    key: Property::Value,
                    value: NameText::from(comment.data.as_ref()),
                }]);
                self.leave(end(comment.span));
            }
        }
    }

    /// Writes the compact lexical tokens recorded during parsing and the bytes no token covers as text
    /// the parser could not read.
    pub(super) fn lexical(&mut self, tokens: &[RecordedToken], length: Offset) {
        let mark = self.instruments.enter(PointName::from(LEXICAL_POINT));
        let mut cursor = Offset::from(0_u32);
        for &RecordedToken { kind, from, to } in tokens {
            if cursor < from {
                self.token(Kind::Extra(Extra::Error), cursor, from);
            }
            if cursor <= from && from < to {
                self.token(Kind::Token(kind), from, to);
            }
            cursor = cursor.max(to);
        }
        if cursor < length {
            self.token(Kind::Extra(Extra::Error), cursor, length);
        }
        self.instruments.leave(mark, &[]);
    }
}
