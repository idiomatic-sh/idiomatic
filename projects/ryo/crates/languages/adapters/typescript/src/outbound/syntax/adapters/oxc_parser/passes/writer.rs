//! Write `ESTree` nodes in source order as Oxc visits them.
use super::super::constants::{IMPORT_META, IMPORT_OPTIONS_KEY, NEW_TARGET};
use super::super::schemas;
use super::super::types::{Context, OpenNode, Ownership};
use super::Binding;
use super::SyntaxOxcWriterReader;
use crate::domain::fields::types::{ChildFamily, ChildIndex};
use crate::domain::nodes::types::Node;
use crate::domain::numbered_fields::interface::NumberedFieldsServicePort;
use crate::domain::syntax::constants::{
    COOKED_VALUE, FLOAT_NUMBER, INTEGER_NUMBER, LOWERED_FLAG, NUMERIC_KIND, NUMERIC_VALUE,
    RAISED_FLAG, TYPESCRIPT_SYNTAX_FLAG,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionExpression, FormalParameter, FormalParameterRest, TSTemplateLiteralType,
    TemplateLiteral, VariableDeclarator,
};
use oxc_ast_visit::Visit;
use oxc_semantic::NodeId;
use oxc_span::{GetSpan as _, Span};
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::{FloatBits, FloatBuffer};
use ryo_language::{
    FieldCode, Instruments, NameText, PointName, Position, TokenDemand,
    TreeReadServicePort as TreeRead,
};

impl<I, R, D: Decoded, Tree: TreeRead> SyntaxOxcWriterReader<'_, '_, I, R, D, Tree> {
    /// Partition uncovered bytes between children. Equal-span shorthand siblings
    /// leave ownership with the first child, even if both have the same start.
    fn cover(&mut self, end: u32) {
        if end > self.cursor
            && self.demand == TokenDemand::WithTokens
            && let Some(frame) = self.projection.open.last()
        {
            self.projection
                .owners
                .push(Ownership { end, ..frame.owner });
            self.cursor = end;
        }
    }

    /// Open a numbered node and bind its optional parser identity.
    fn begin(&mut self, kind: Node, span: Span, native: Option<NodeId>, context: Context) {
        self.cover(span.start);
        if let Some(parent) = self.projection.open.last_mut() {
            parent.owner.preceding_nodes += 1;
        }
        let parent =
            Position::from(u32::try_from(self.builder.kind_codes().len()).unwrap_or(u32::MAX));
        if let Some(id) = native
            && let Some(place) = self.projection.positions.get_mut(id.index())
        {
            *place = Some(parent);
        }
        self.builder.enter_node(
            syntax_types::kind_bits(Kind::Node(kind)),
            0_u16.into(),
            span.start.into(),
        );
        self.projection.open.push(OpenNode {
            kind,
            owner: Ownership {
                end: span.end,
                parent,
                preceding_nodes: 0,
                context,
            },
        });
    }

    /// Finish the last owned interval before leaving the node.
    fn close(&mut self) {
        let Some(end) = self.projection.open.last().map(|frame| frame.owner.end) else {
            return;
        };
        self.cover(end);
        let _closed = self.projection.open.pop();
        self.builder.leave_node(end.into());
    }

    /// Write an identifier synthesized by the standard grammar.
    fn identifier(&mut self, span: Span) {
        self.begin(Node::Identifier, span, None, Context::Identifier);
        self.close();
    }

    /// Expose both identifiers of a meta property.
    fn meta(&mut self, span: Span, [first, last]: [&str; 2]) {
        self.identifier(Span::new(
            span.start,
            span.start + u32::try_from(first.len()).unwrap_or(0),
        ));
        self.identifier(Span::new(
            span.end
                .saturating_sub(u32::try_from(last.len()).unwrap_or(0)),
            span.end,
        ));
    }

    /// Publish semantic properties while the parser still lends their values.
    fn properties(&mut self, kind: AstKind<'_>) {
        // Syntax rows expose the original lexeme, including delimiters. Semantic
        // readers alone need the cooked value of the containing grammar node.
        if let AstKind::StringLiteral(string) = kind {
            self.builder
                .node_property(COOKED_VALUE, string.value.as_str().into());
        }
        if let AstKind::PrivateIdentifier(private) = kind {
            self.builder
                .node_property(COOKED_VALUE, private.name.as_str().into());
        }
        if let Some(name) = kind.identifier_name()
            && name.as_str() != kind.span().source_text(self.prefix)
        {
            self.builder
                .node_property(COOKED_VALUE, name.as_str().into());
        }
        if let AstKind::TemplateElement(quasi) = kind
            && quasi.tail
            && let Some(cooked) = quasi.value.cooked
            && self
                .projection
                .open
                .iter()
                .rev()
                .nth(1)
                .is_some_and(|entry| {
                    entry.kind == Node::TemplateLiteral && entry.owner.preceding_nodes == 1
                })
            && !self
                .projection
                .open
                .iter()
                .rev()
                .nth(2)
                .is_some_and(|entry| entry.kind == Node::TaggedTemplateExpression)
        {
            self.builder
                .node_property(COOKED_VALUE, cooked.as_str().into());
        }
        if let AstKind::NumericLiteral(number) = kind {
            self.builder
                .node_property(NUMERIC_KIND, FLOAT_NUMBER.into());
            let mut buf = FloatBuffer::default();
            let text = self
                .decoder
                .binary64_text(FloatBits::from(number.value.to_bits()), &mut buf);
            self.builder.node_property(NUMERIC_VALUE, text);
        }
        if let AstKind::BigIntLiteral(number) = kind {
            self.builder
                .node_property(NUMERIC_KIND, INTEGER_NUMBER.into());
            self.builder
                .node_property(NUMERIC_VALUE, number.value.as_str().into());
        }
    }

    /// Choose the token classification for this grammar position.
    fn context(&self, kind: AstKind<'_>, node: Node) -> Context {
        let mut ancestors = self.projection.open.iter().rev().map(|frame| frame.kind);
        let parent = ancestors.next();
        if node == Node::JSXIdentifier {
            return Context::JsxName;
        }
        if node == Node::Identifier {
            if parent == Some(Node::Property)
                && ancestors.next() == Some(Node::ObjectExpression)
                && ancestors.next() == Some(Node::TSImportType)
                && kind
                    .identifier_name()
                    .is_some_and(|value| value == IMPORT_OPTIONS_KEY)
            {
                return Context::ImportOptions;
            }
            return Context::Identifier;
        }
        if node == Node::Literal && parent == Some(Node::JSXAttribute) {
            return Context::JsxString;
        }
        Context::Ordinary
    }
}

impl<'ast, I, R, D: Decoded, Tree: TreeRead> Visit<'ast>
    for SyntaxOxcWriterReader<'_, 'ast, I, R, D, Tree>
{
    fn enter_node(&mut self, kind: AstKind<'ast>) {
        let Some(mut node) = schemas::node_kind(kind) else {
            return;
        };
        if node == Node::Identifier
            && self.projection.open.last().is_some_and(|frame| {
                matches!(
                    frame.kind,
                    Node::JSXAttribute
                        | Node::JSXOpeningElement
                        | Node::JSXClosingElement
                        | Node::JSXMemberExpression
                        | Node::JSXNamespacedName
                )
            })
        {
            node = Node::JSXIdentifier;
        }
        let mut span = kind.span();
        if node == Node::Program {
            span = Span::new(0, self.length);
        }
        if let AstKind::TemplateElement(quasi) = kind {
            span.start = span.start.saturating_sub(1);
            span.end = span
                .end
                .saturating_add(if quasi.tail { 1 } else { 2 })
                .min(self.length);
        }
        let binding = self.binding.take();
        if let Some(end) = binding.as_ref().and_then(|binding| binding.end) {
            span.end = end;
        }
        let (native, context) = match self.demand {
            TokenDemand::NodesOnly => (None, Context::Ordinary),
            TokenDemand::WithTokens => (Some(kind.node_id()), self.context(kind, node)),
        };
        self.begin(node, span, native, context);
        if let AstKind::Program(program) = kind {
            self.builder.node_property(
                TYPESCRIPT_SYNTAX_FLAG,
                if program.source_type.is_typescript() {
                    RAISED_FLAG
                } else {
                    LOWERED_FLAG
                }
                .into(),
            );
        }
        if let Some(binding) = binding {
            for decorator in binding.decorators {
                self.visit_decorator(decorator);
            }
            self.hold = Some(self.projection.open.len());
        }
        if self.demand == TokenDemand::WithTokens {
            self.properties(kind);
        }
        if let AstKind::ImportMeta(it) = kind {
            self.meta(it.span, IMPORT_META);
        }
        if let AstKind::NewTarget(it) = kind {
            self.meta(it.span, NEW_TARGET);
        }
        if let AstKind::TSGlobalDeclaration(it) = kind {
            self.identifier(it.global_span);
        }
    }

    fn leave_node(&mut self, kind: AstKind<'ast>) {
        if schemas::node_kind(kind).is_some() && self.hold != Some(self.projection.open.len()) {
            self.close();
        }
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'ast>) {
        let it = self.alloc(it);
        self.enter_node(AstKind::VariableDeclarator(it));
        let previous = self.hold;
        self.binding = Some(Binding {
            decorators: &[],
            end: it.type_annotation.as_ref().map(|ty| ty.span.end),
        });
        self.visit_binding_pattern(&it.id);
        self.hold = previous;
        if let Some(ty) = &it.type_annotation {
            self.visit_ts_type_annotation(ty);
        }
        self.close();
        if let Some(init) = &it.init {
            self.visit_expression(init);
        }
        self.close();
    }

    fn visit_formal_parameter(&mut self, it: &FormalParameter<'ast>) {
        let it = self.alloc(it);
        let property = it.accessibility.is_some() || it.readonly || it.r#override;
        if property {
            self.begin(Node::TSParameterProperty, it.span, None, Context::Ordinary);
        }
        let assignment = it.initializer.is_some();
        if property {
            self.visit_decorators(&it.decorators);
        }
        if assignment {
            self.begin(
                Node::AssignmentPattern,
                Span::new(it.pattern.span().start, it.span.end),
                (self.demand == TokenDemand::WithTokens).then(|| it.node_id.get()),
                Context::Ordinary,
            );
            if !property {
                self.visit_decorators(&it.decorators);
            }
        }
        let end = it
            .type_annotation
            .as_ref()
            .map(|ty| ty.span.end)
            .or_else(|| {
                it.optional.then(|| {
                    if assignment {
                        it.pattern.span().end + 1
                    } else {
                        it.span.end
                    }
                })
            });
        let previous = self.hold;
        self.binding = Some(Binding {
            end,
            decorators: if property || assignment {
                &[]
            } else {
                &it.decorators
            },
        });
        self.visit_binding_pattern(&it.pattern);
        self.hold = previous;
        if let Some(ty) = &it.type_annotation {
            self.visit_ts_type_annotation(ty);
        }
        self.close();
        if let Some(value) = &it.initializer {
            self.visit_expression(value);
            self.close();
        }
        if property {
            self.close();
        }
    }

    fn visit_formal_parameter_rest(&mut self, it: &FormalParameterRest<'ast>) {
        self.visit_decorators(&it.decorators);
        let previous = self.hold;
        self.binding = Some(Binding {
            end: it.type_annotation.as_ref().map(|ty| ty.span.end),
            decorators: &[],
        });
        self.visit_binding_rest_element(&it.rest);
        self.hold = previous;
        if let Some(ty) = &it.type_annotation {
            self.visit_ts_type_annotation(ty);
        }
        self.close();
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'ast>) {
        self.enter_node(AstKind::ArrowFunctionExpression(self.alloc(it)));
        if let Some(params) = &it.type_parameters {
            self.visit_ts_type_parameter_declaration(params);
        }
        self.visit_formal_parameters(&it.params);
        if let Some(ty) = &it.return_type {
            self.visit_ts_type_annotation(ty);
        }
        if let Some(expr) = it.get_expression() {
            self.visit_expression(expr);
        } else {
            self.visit_function_body(&it.body);
        }
        self.close();
    }

    fn visit_template_literal(&mut self, it: &TemplateLiteral<'ast>) {
        self.enter_node(AstKind::TemplateLiteral(self.alloc(it)));
        let mut expressions = it.expressions.iter();
        for quasi in &it.quasis {
            self.visit_template_element(quasi);
            if let Some(expr) = expressions.next() {
                self.visit_expression(expr);
            }
        }
        self.close();
    }

    fn visit_ts_template_literal_type(&mut self, it: &TSTemplateLiteralType<'ast>) {
        self.enter_node(AstKind::TSTemplateLiteralType(self.alloc(it)));
        let mut types = it.types.iter();
        for quasi in &it.quasis {
            self.visit_template_element(quasi);
            if let Some(ty) = types.next() {
                self.visit_ts_type(ty);
            }
        }
        self.close();
    }
}

/// Classify the merged node and token children.
pub(in super::super) trait SiblingFieldsServicePort {
    /// Resolve sibling-dependent roles on the merged columns.
    fn classify(&mut self, source: NameText<'_>);
}

impl<I: Instruments, R: NumberedFieldsServicePort, D, Tree: TreeRead> SiblingFieldsServicePort
    for SyntaxOxcWriterReader<'_, '_, I, R, D, Tree>
{
    fn classify(&mut self, source: NameText<'_>) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            "::",
            stringify!(SyntaxOxcWriterReader.classify)
        )));
        let mut fields = self.builder.take_fields();
        let buffers = &mut *self.buffers;
        for index in 0..usize::from(self.builder.node_count()) {
            let parent = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
            let Kind::Node(holder) = syntax_types::kind_of(self.builder.kind_of(parent)) else {
                continue;
            };
            let children = self.builder.children_of(parent);
            buffers.sibling_kinds.clear();
            buffers.sibling_starts.clear();
            buffers.sibling_ends.clear();
            for &child in children {
                let span = self.builder.span_of(child);
                buffers
                    .sibling_kinds
                    .push(syntax_types::kind_of(self.builder.kind_of(child)));
                buffers.sibling_starts.push(span.start);
                buffers.sibling_ends.push(span.end);
            }
            let family = ChildFamily {
                holder,
                source,
                kinds: &buffers.sibling_kinds,
                starts: &buffers.sibling_starts,
                ends: &buffers.sibling_ends,
            };
            for (at, child) in children.iter().enumerate() {
                if let Some(slot) = fields
                    .0
                    .get_mut(usize::try_from(u32::from(*child)).unwrap_or(usize::MAX))
                {
                    *slot = FieldCode::from(self.roles.field_of_child(&family, ChildIndex(at)));
                }
            }
        }
        self.builder.publish_fields(fields);
        self.instruments.leave(mark, &[]);
    }
}
