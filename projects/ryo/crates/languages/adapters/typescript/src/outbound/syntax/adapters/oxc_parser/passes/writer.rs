//! Write `ESTree` nodes in source order as Oxc visits them.
use super::super::constants::{IMPORT_META, IMPORT_OPTIONS_KEY, NEW_TARGET};
use super::super::schemas;
use super::super::types::{Context, Ownership, OxcAncestor};
use super::OxcBinding;
use super::SyntaxOxcWriterReader;
use crate::domain::fields::types::{ChildFamily, ChildIndex, Field, FieldStart};
use crate::domain::nodes::types::Node;
use crate::domain::numbered_fields::interface::NumberedFieldsServicePort;
use crate::domain::syntax::constants::{
    COOKED_VALUE, FLOAT_NUMBER, INTEGER_NUMBER, LOWERED_FLAG, NUMERIC_KIND, NUMERIC_VALUE,
    RAISED_FLAG, TYPESCRIPT_SYNTAX_FLAG,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use core::cmp::{Ordering, Reverse};
use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionExpression, AssignmentTargetPropertyProperty, BindingProperty, FormalParameter,
    FormalParameterRest, ObjectProperty, TSTemplateLiteralType, TemplateLiteral,
    VariableDeclarator,
};
use oxc_ast_visit::Visit;
use oxc_span::{GetSpan as _, Span};
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::{FloatBits, FloatBuffer};
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::{
    Count, FieldCode, Instruments, NameText, Offset, PointName, Position, TokenDemand,
    TreeReadServicePort as TreeRead,
};

impl<'ast, I, R, D: Decoded, Tree: TreeRead> SyntaxOxcWriterReader<'_, 'ast, I, R, D, Tree> {
    /// Partition uncovered bytes between children. Equal-span shorthand siblings
    /// leave ownership with the first child, even if both have the same start.
    fn cover(&mut self, end: Offset) {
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
    fn begin(&mut self, kind: Node, span: Span, native: Option<AstKind<'ast>>, context: Context) {
        // A parameter's decorators are children even when they start before its
        // binding span. Leave their bytes available to the nested visitor.
        let first = self
            .binding
            .as_ref()
            .and_then(|binding| binding.decorators.first());
        self.cover(
            first
                .map_or(span.start, |decorator| decorator.span.start)
                .into(),
        );
        if let Some(parent) = self.projection.open.last_mut() {
            parent.owner.preceding_nodes = (u32::from(parent.owner.preceding_nodes) + 1).into();
        }
        let parent =
            Position::from(u32::try_from(self.builder.kind_codes().len()).unwrap_or(u32::MAX));
        if self.fills == FillDemand::Wanted || self.fields == FieldRequest::Wanted {
            self.native.push(native);
        }
        self.builder.enter_node(
            syntax_types::kind_bits(Kind::Node(kind)),
            0_u16.into(),
            span.start.into(),
        );
        self.projection.open.push(OxcAncestor {
            kind,
            owner: Ownership {
                end: span.end.into(),
                parent,
                preceding_nodes: 0_u32.into(),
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
        self.builder.leave_node(end);
    }

    /// Write an identifier synthesized by the standard grammar.
    fn identifier(&mut self, span: Span) {
        self.begin(Node::Identifier, span, None, Context::Identifier);
        self.close();
    }

    /// Expose both identifiers of a meta property.
    fn meta(&mut self, span: Span, [first, last]: [NameText<'_>; 2]) {
        self.identifier(Span::new(
            span.start,
            span.start + u32::try_from(<&str>::from(first).len()).unwrap_or(0),
        ));
        self.identifier(Span::new(
            span.end
                .saturating_sub(u32::try_from(<&str>::from(last).len()).unwrap_or(0)),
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
            && name.as_str() != kind.span().source_text(self.prefix.into())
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
                    entry.kind == Node::TemplateLiteral
                        && u32::from(entry.owner.preceding_nodes) == 1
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
            span = Span::new(0, self.length.into());
        }
        if let AstKind::TemplateElement(quasi) = kind {
            span.start = span.start.saturating_sub(1);
            span.end = span
                .end
                .saturating_add(if quasi.tail { 1 } else { 2 })
                .min(u32::try_from(<&str>::from(self.prefix).len()).unwrap_or(u32::MAX));
        }
        if let Some(end) = self.binding.as_ref().and_then(|binding| binding.end) {
            span.end = end.into();
        }
        let context = match self.demand {
            TokenDemand::NodesOnly => Context::Ordinary,
            TokenDemand::WithTokens => self.context(kind, node),
        };
        self.begin(node, span, Some(kind), context);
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
        if let Some(binding) = self.binding.take() {
            for decorator in binding.decorators {
                self.visit_decorator(decorator);
            }
            self.hold = Some(Count::from(self.projection.open.len()));
        }
        if self.demand == TokenDemand::WithTokens {
            self.properties(kind);
        }
        if let AstKind::ImportMeta(it) = kind {
            self.meta(it.span, IMPORT_META.map(NameText::from));
        }
        if let AstKind::NewTarget(it) = kind {
            self.meta(it.span, NEW_TARGET.map(NameText::from));
        }
        if let AstKind::TSGlobalDeclaration(it) = kind {
            self.identifier(it.global_span);
        }
    }

    fn leave_node(&mut self, kind: AstKind<'ast>) {
        if schemas::node_kind(kind).is_some()
            && self.hold != Some(Count::from(self.projection.open.len()))
        {
            self.close();
        }
    }

    fn visit_binding_property(&mut self, it: &BindingProperty<'ast>) {
        self.enter_node(AstKind::BindingProperty(self.alloc(it)));
        if source_order(it.value.span(), it.key.span()) == Ordering::Less {
            self.visit_binding_pattern(&it.value);
            self.visit_property_key(&it.key);
        } else {
            self.visit_property_key(&it.key);
            self.visit_binding_pattern(&it.value);
        }
        self.close();
    }

    fn visit_object_property(&mut self, it: &ObjectProperty<'ast>) {
        self.enter_node(AstKind::ObjectProperty(self.alloc(it)));
        if source_order(it.value.span(), it.key.span()) == Ordering::Less {
            self.visit_expression(&it.value);
            self.visit_property_key(&it.key);
        } else {
            self.visit_property_key(&it.key);
            self.visit_expression(&it.value);
        }
        self.close();
    }

    fn visit_assignment_target_property_property(
        &mut self,
        it: &AssignmentTargetPropertyProperty<'ast>,
    ) {
        self.enter_node(AstKind::AssignmentTargetPropertyProperty(self.alloc(it)));
        if source_order(it.binding.span(), it.name.span()) == Ordering::Less {
            self.visit_assignment_target_maybe_default(&it.binding);
            self.visit_property_key(&it.name);
        } else {
            self.visit_property_key(&it.name);
            self.visit_assignment_target_maybe_default(&it.binding);
        }
        self.close();
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'ast>) {
        let it = self.alloc(it);
        self.enter_node(AstKind::VariableDeclarator(it));
        let previous = self.hold;
        self.binding = Some(OxcBinding {
            decorators: &[],
            end: it.type_annotation.as_ref().map(|ty| ty.span.end.into()),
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
            if !property {
                self.binding = Some(OxcBinding {
                    end: None,
                    decorators: &it.decorators,
                });
            }
            self.begin(
                Node::AssignmentPattern,
                Span::new(it.pattern.span().start, it.span.end),
                Some(AstKind::FormalParameter(it)),
                Context::Ordinary,
            );
            if let Some(binding) = self.binding.take() {
                for decorator in binding.decorators {
                    self.visit_decorator(decorator);
                }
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
        self.binding = Some(OxcBinding {
            end: end.map(Offset::from),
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
        self.binding = Some(OxcBinding {
            end: it.type_annotation.as_ref().map(|ty| ty.span.end.into()),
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

/// Equal spans keep Oxc's property order. A shorthand default encloses its key.
fn source_order(left: Span, right: Span) -> Ordering {
    (left.start, Reverse(left.end)).cmp(&(right.start, Reverse(right.end)))
}

/// Transparent wrappers can put the visible child inside its grammar clause.
fn field_starts(kind: Option<AstKind<'_>>) -> [Option<FieldStart>; 3] {
    let mut starts = [None; 3];
    let start = |field, span: Span| FieldStart {
        field,
        start: span.start.into(),
    };
    match kind {
        Some(AstKind::Function(it)) => starts[0] = Some(start(Field::Params, it.params.span)),
        Some(AstKind::TSMethodSignature(it)) => {
            starts[0] = Some(start(Field::Params, it.params.span));
        }
        Some(AstKind::ArrowFunctionExpression(it)) => {
            starts[0] = Some(start(Field::Body, it.body.span));
        }
        Some(AstKind::Class(it)) => {
            starts[0] = it
                .super_class
                .as_ref()
                .map(|expr| start(Field::SuperClass, expr.span()));
        }
        Some(AstKind::SwitchCase(it)) => {
            starts[0] = it
                .consequent
                .first()
                .map(|stmt| start(Field::Consequent, stmt.span()));
        }
        Some(AstKind::ForStatement(it)) => {
            starts[0] = it.test.as_ref().map(|expr| start(Field::Test, expr.span()));
            starts[1] = it
                .update
                .as_ref()
                .map(|expr| start(Field::Update, expr.span()));
            starts[2] = Some(start(Field::Body, it.body.span()));
        }
        Some(AstKind::ExportNamedDeclaration(it)) => {
            starts[0] = it
                .source
                .as_ref()
                .map(|source| start(Field::Source, source.span));
        }
        Some(AstKind::ExportAllDeclaration(it)) => {
            starts[0] = Some(start(Field::Source, it.source.span));
        }
        Some(AstKind::TSImportType(it)) => {
            starts[0] = it
                .qualifier
                .as_ref()
                .map(|name| start(Field::Qualifier, name.span()));
        }
        Some(AstKind::TSTypeParameter(it)) => {
            starts[0] = it
                .constraint
                .as_ref()
                .map(|ty| start(Field::Constraint, ty.span()));
            starts[1] = it
                .default
                .as_ref()
                .map(|ty| start(Field::Default, ty.span()));
        }
        Some(AstKind::TSMappedType(it)) => {
            starts[0] = Some(start(Field::Constraint, it.constraint.span()));
            starts[1] = it
                .name_type
                .as_ref()
                .map(|ty| start(Field::NameType, ty.span()));
            starts[2] = it
                .type_annotation
                .as_ref()
                .map(|ty| start(Field::TypeAnnotation, ty.span()));
        }
        _ => {}
    }
    starts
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
            stringify!(::),
            stringify!(SyntaxOxcWriterReader.classify)
        )));
        let mut fields = self.builder.take_fields();
        let buffers = &mut *self.buffers;
        for (index, &native) in self.native.iter().enumerate() {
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
                clauses: field_starts(native),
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
