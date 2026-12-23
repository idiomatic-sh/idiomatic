//! Stream the live `ESTree` grammar with one frame per open production.
use super::super::constants::{IMPORT_META, IMPORT_OPTIONS_KEY, NEW_TARGET};
use super::super::schemas;
use super::super::types::Context;
use super::Visitors;
use super::projection;
use super::writer::{self, source_order};
use super::{Boundary, Criterion, Frame, Placed, SourceText, Stream, Tag};
use super::{NativeReader, OxcBinding};
use crate::domain::extras::types::Extra;
use crate::domain::field_holding::interface::FieldHoldingServicePort;
use crate::domain::fields::constants::PARENTHESES;
use crate::domain::fields::types::Field;
use crate::domain::fields::types::Ordinal;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use core::cmp::Ordering;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    Argument, ArrowFunctionExpression, AssignmentTargetPropertyProperty, BindingProperty,
    Expression, FormalParameter, FormalParameterRest, ObjectProperty, Program, TSAccessibility,
    TSImportTypeQualifiedName, TSInterfaceDeclaration, TSQualifiedName, TSTemplateLiteralType,
    TSTypeAliasDeclaration, TSTypeAnnotation, TSTypeParameterDeclaration,
    TSTypeParameterInstantiation, TSTypeReference, TemplateLiteral, VariableDeclarator,
};
use oxc_ast_visit::Visit;
use oxc_span::{GetSpan as _, Span};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::{
    interface::SyntaxVisitServicePort,
    schema::{ChildKinds, SyntaxNode, VisitDecision},
};
use ryo_language::{Count, FieldCode, Instruments, NameText, Offset, TokenDemand};
use strum::IntoEnumIterator as _;

/// Walk one program before its arena is released.
pub(in super::super) trait StreamServicePort {
    /// Emit a balanced stream in source order.
    fn stream(&mut self, demand: TokenDemand) -> Result<(), WalkError>;
}

impl<I: Instruments, V: SyntaxVisitServicePort, H: FieldHoldingServicePort> StreamServicePort
    for NativeReader<'_, '_, I, V, H>
{
    fn stream(&mut self, demand: TokenDemand) -> Result<(), WalkError> {
        let parsed = self.parsed;
        let program = &parsed.program;
        let source = program.source_text;
        let length = u32::try_from(source.len()).map_err(|_error| WalkError::Library)?;
        let mut comments = program
            .hashbang
            .iter()
            .map(|it| (it.span, Kind::Extra(Extra::Hashbang)))
            .chain(program.comments.iter().map(|it| {
                (
                    it.span,
                    Kind::Token(if it.is_line() {
                        Token::Line
                    } else {
                        Token::Block
                    }),
                )
            }))
            .peekable();
        let mut tokens = parsed
            .tokens
            .iter()
            .filter(|it| it.start() < it.end())
            .peekable();
        let mut cursor = 0;
        let mut status = Ok(());
        let lexemes = std::iter::from_fn(|| {
            let next = tokens.peek().map_or(length, |it| it.start());
            let comment = comments.peek().map_or(length, |it| it.0.start);
            let (span, kind) = if cursor < next.min(comment) {
                (
                    Span::new(cursor, next.min(comment)),
                    Kind::Extra(Extra::Whitespace),
                )
            } else if comment <= next && comments.peek().is_some() {
                comments.next()?
            } else {
                let token = tokens.next()?;
                let Ok(kind) = schemas::token_kind(token.kind()) else {
                    status = Err(WalkError::Library);
                    return None;
                };
                (token.span(), Kind::Token(kind))
            };
            cursor = cursor.max(span.end);
            Some((span, kind))
        });
        let mark = self
            .instruments
            .enter(concat!(module_path!(), stringify!(.), stringify!(stream)).into());
        let mut walk = <Self as Visitors>::Grammar::from((
            &mut *self.sink,
            self.holding,
            source,
            length,
            demand,
            lexemes,
        ));
        walk.visit_program(program);
        self.instruments.leave(mark, &[]);
        status
    }
}

impl<'a, 'ast, V, H, L: Iterator>
    From<(&'a mut V, &'a H, &'ast SourceText, Boundary, TokenDemand, L)>
    for Stream<'a, 'ast, V, H, L>
{
    fn from(
        (sink, holding, source, length, demand, lexemes): (
            &'a mut V,
            &'a H,
            &'ast SourceText,
            Boundary,
            TokenDemand,
            L,
        ),
    ) -> Self {
        Self {
            sink,
            holding,
            source,
            length,
            demand,
            lexical: ChildKinds(
                Token::iter()
                    .map(Kind::Token)
                    .chain(Extra::iter().map(Kind::Extra))
                    .fold(0, |bits, kind| {
                        bits | (1 << (u16::from(syntax_types::kind_bits(kind)) % 64))
                    }),
            ),
            lexemes: lexemes.peekable(),
            stack: Vec::new(),
            id: 0,
            binding: None,
            hold: None,
            leaf: false,
        }
    }
}
impl Frame {
    /// Advance the positional grammar independently of subscriptions.
    fn role(&mut self, child: Node, start: Boundary, positional: Field) -> Field {
        let holder = self.node;
        if child == Node::Decorator {
            return Field::Decorators;
        }
        if child == Node::TSTypeAnnotation {
            return if matches!(
                holder,
                Node::FunctionDeclaration
                    | Node::FunctionExpression
                    | Node::ArrowFunctionExpression
                    | Node::TSDeclareFunction
                    | Node::TSEmptyBodyFunctionExpression
                    | Node::TSCallSignatureDeclaration
                    | Node::TSConstructSignatureDeclaration
                    | Node::TSFunctionType
                    | Node::TSConstructorType
                    | Node::TSMethodSignature
            ) {
                Field::ReturnType
            } else {
                Field::TypeAnnotation
            };
        }
        if child == Node::TSTypeParameterDeclaration {
            return Field::TypeParameters;
        }
        if child == Node::TSTypeParameterInstantiation {
            return if matches!(holder, Node::ClassDeclaration | Node::ClassExpression) {
                Field::SuperTypeArguments
            } else {
                Field::TypeArguments
            };
        }
        let at = self.placed;
        self.placed += 1;
        if positional != Field::None {
            return positional;
        }
        self.compound(child, start, at)
    }
    /// Roles determined by both the holder and its child.
    fn compound(&mut self, child: Node, start: Boundary, at: Placed) -> Field {
        let holder = self.node;
        let clause = |initial| {
            self.clauses
                .iter()
                .rev()
                .flatten()
                .find(|it| u32::from(it.start) <= start)
                .map_or(initial, |it| it.field)
        };
        match (holder, child) {
            (Node::CallExpression | Node::NewExpression, _) => {
                if at == 0 {
                    Field::Callee
                } else {
                    Field::Arguments
                }
            }
            (Node::TemplateLiteral | Node::TSTemplateLiteralType, Node::TemplateElement) => {
                Field::Quasis
            }
            (Node::TemplateLiteral, _) => Field::Expressions,
            (Node::TSTemplateLiteralType, _) => Field::Types,
            (Node::SwitchStatement, Node::SwitchCase) => Field::Cases,
            (Node::SwitchStatement, _) => Field::Discriminant,
            (Node::SwitchCase, _) => clause(Field::Test),
            (
                Node::ImportDeclaration | Node::ExportNamedDeclaration | Node::ExportAllDeclaration,
                Node::ImportAttribute,
            ) => Field::Attributes,
            (Node::ImportDeclaration, Node::Literal) => Field::Source,
            (Node::ImportDeclaration, _)
            | (Node::ExportNamedDeclaration, Node::ExportSpecifier) => Field::Specifiers,
            (Node::ExportNamedDeclaration, _) => clause(Field::Declaration),
            (Node::ExportAllDeclaration, _) => clause(Field::Exported),
            (Node::ExportSpecifier, _) => {
                if (at == 0) == self.shared {
                    Field::Exported
                } else {
                    Field::Local
                }
            }
            (Node::Property, Node::AssignmentPattern) => {
                self.defaulted = true;
                Field::Value
            }
            (Node::Property, _) if self.defaulted => Field::Key,
            (Node::Property | Node::MethodDefinition | Node::TSAbstractMethodDefinition, _) => {
                if at == 0 { Field::Key } else { Field::Value }
            }
            (
                Node::FunctionDeclaration
                | Node::FunctionExpression
                | Node::TSDeclareFunction
                | Node::TSEmptyBodyFunctionExpression
                | Node::CatchClause,
                Node::BlockStatement,
            )
            | (Node::ClassDeclaration | Node::ClassExpression, Node::ClassBody)
            | (Node::TSModuleDeclaration, Node::TSModuleBlock)
            | (Node::TSEnumDeclaration, Node::TSEnumBody)
            | (Node::TSInterfaceDeclaration, Node::TSInterfaceBody) => Field::Body,
            (Node::TSInterfaceDeclaration, Node::TSInterfaceHeritage) => Field::Extends,
            (
                Node::TSModuleDeclaration | Node::TSEnumDeclaration | Node::TSInterfaceDeclaration,
                _,
            ) => Field::Id,
            (Node::CatchClause, _) => Field::Param,
            (Node::TryStatement, Node::CatchClause) => Field::Handler,
            (Node::TryStatement, _) => {
                if at == 0 {
                    Field::Block
                } else {
                    Field::Finalizer
                }
            }
            (Node::ForStatement, _) => clause(Field::Init),
            (Node::ArrowFunctionExpression, _) => clause(Field::Params),
            (Node::ClassDeclaration | Node::ClassExpression, Node::TSClassImplements) => {
                Field::Implements
            }
            (
                Node::ClassDeclaration
                | Node::ClassExpression
                | Node::FunctionDeclaration
                | Node::FunctionExpression
                | Node::TSDeclareFunction
                | Node::TSEmptyBodyFunctionExpression,
                _,
            ) => clause(Field::Id),
            (Node::TSTypeParameter, _) => clause(Field::Name),
            (Node::TSMethodSignature | Node::TSMappedType, _) => clause(Field::Key),
            (Node::TSImportType, Node::ObjectExpression) => Field::Options,
            (Node::TSImportType, _) => clause(Field::Source),
            (Node::JSXElement, Node::JSXOpeningElement) => Field::OpeningElement,
            (Node::JSXElement, Node::JSXClosingElement) => Field::ClosingElement,
            (Node::JSXFragment, Node::JSXOpeningFragment) => Field::OpeningFragment,
            (Node::JSXFragment, Node::JSXClosingFragment) => Field::ClosingFragment,
            (Node::JSXElement | Node::JSXFragment, _) => Field::Children,
            _ => Field::None,
        }
    }
}

/// Direct `ESTree` children of expression productions, including the unwrapped
/// callee and spread arguments. Lexical gaps can contain trivia and punctuation.
fn children(kind: AstKind<'_>) -> ChildKinds {
    let bit = |element| 1_u64 << (u16::from(syntax_types::kind_bits(element)) % 64);
    let node = |it| bit(Kind::Node(it));
    let child = |element: AstKind<'_>| schemas::node_kind(element).map_or(u64::MAX, node);
    let expression = |it: &Expression<'_>| {
        let inner = AstKind::from_expression(it.without_parentheses());
        child(inner)
    };
    let arguments = |args: &[Argument<'_>]| {
        args.iter().fold(0, |mask, arg| {
            mask | arg
                .as_expression()
                .map_or_else(|| node(Node::SpreadElement), expression)
        })
    };
    let nodes = if let AstKind::CallExpression(it) = kind {
        expression(&it.callee)
            | arguments(&it.arguments)
            | it.type_arguments
                .as_deref()
                .map_or(0, |args| child(AstKind::TSTypeParameterInstantiation(args)))
    } else if let AstKind::NewExpression(it) = kind {
        expression(&it.callee)
            | arguments(&it.arguments)
            | it.type_arguments
                .as_deref()
                .map_or(0, |args| child(AstKind::TSTypeParameterInstantiation(args)))
    } else if let AstKind::BinaryExpression(it) = kind {
        expression(&it.left) | expression(&it.right)
    } else if let AstKind::LogicalExpression(it) = kind {
        expression(&it.left) | expression(&it.right)
    } else if let AstKind::StaticMemberExpression(it) = kind {
        expression(&it.object) | child(AstKind::IdentifierName(&it.property))
    } else if let AstKind::ComputedMemberExpression(it) = kind {
        expression(&it.object) | expression(&it.expression)
    } else if let AstKind::PrivateFieldExpression(it) = kind {
        expression(&it.object) | child(AstKind::PrivateIdentifier(&it.field))
    } else if let AstKind::ExpressionStatement(it) = kind {
        expression(&it.expression)
    } else if let AstKind::UnaryExpression(it) = kind {
        expression(&it.argument)
    } else if let AstKind::ConditionalExpression(it) = kind {
        expression(&it.test) | expression(&it.consequent) | expression(&it.alternate)
    } else {
        return ChildKinds(u64::MAX);
    };
    ChildKinds(nodes)
}

/// The grammar names operator tokens by lexical category.
fn tag(kind: Option<AstKind<'_>>) -> Tag {
    let visibility = |access| match access {
        TSAccessibility::Private => Node::TSPrivateKeyword,
        TSAccessibility::Protected => Node::TSProtectedKeyword,
        TSAccessibility::Public => Node::TSPublicKeyword,
    };
    let tag = match kind {
        Some(AstKind::BinaryExpression(it)) if it.operator.is_keyword() => {
            Kind::Token(Token::Keyword)
        }
        Some(AstKind::UnaryExpression(it)) if it.operator.is_keyword() => {
            Kind::Token(Token::Keyword)
        }
        Some(AstKind::VariableDeclaration(it)) if it.declare => Kind::Node(Node::TSDeclareKeyword),
        Some(AstKind::PrivateInExpression(_) | AstKind::VariableDeclaration(_)) => {
            Kind::Token(Token::Keyword)
        }
        Some(
            AstKind::BinaryExpression(_)
            | AstKind::LogicalExpression(_)
            | AstKind::UnaryExpression(_)
            | AstKind::UpdateExpression(_)
            | AstKind::AssignmentExpression(_),
        ) => Kind::Token(Token::Punctuator),
        Some(AstKind::Function(it)) if it.declare => Kind::Node(Node::TSDeclareKeyword),
        Some(AstKind::Function(it)) if it.r#async => Kind::Node(Node::TSAsyncKeyword),
        Some(AstKind::ArrowFunctionExpression(it)) if it.r#async => {
            Kind::Node(Node::TSAsyncKeyword)
        }
        Some(AstKind::Function(it)) if it.generator => Kind::Token(Token::Punctuator),
        Some(AstKind::Class(it)) if it.declare => Kind::Node(Node::TSDeclareKeyword),
        Some(AstKind::Class(it)) if it.r#abstract => Kind::Node(Node::TSAbstractKeyword),
        Some(AstKind::MethodDefinition(it)) if it.r#static => Kind::Node(Node::TSStaticKeyword),
        Some(AstKind::PropertyDefinition(it)) if it.r#static => Kind::Node(Node::TSStaticKeyword),
        Some(AstKind::PropertyDefinition(it)) if it.readonly => Kind::Node(Node::TSReadonlyKeyword),
        Some(AstKind::PropertyDefinition(it)) if it.declare => Kind::Node(Node::TSDeclareKeyword),
        Some(AstKind::MethodDefinition(it)) => {
            return it.accessibility.map_or(0, |value| {
                syntax_types::kind_bits(Kind::Node(visibility(value))).into()
            });
        }
        Some(AstKind::PropertyDefinition(it)) => {
            return it.accessibility.map_or(0, |value| {
                syntax_types::kind_bits(Kind::Node(visibility(value))).into()
            });
        }
        Some(
            AstKind::ExportNamedDeclaration(_)
            | AstKind::ExportAllDeclaration(_)
            | AstKind::ExportDefaultDeclaration(_),
        ) => Kind::Node(Node::TSExportKeyword),
        _ => return 0,
    };
    syntax_types::kind_bits(tag).into()
}

impl<'ast, V: SyntaxVisitServicePort, H: FieldHoldingServicePort, L: Iterator<Item = (Span, Kind)>>
    Stream<'_, 'ast, V, H, L>
{
    /// Merge uncovered lexemes before opening a child or closing its parent.
    fn cover(&mut self, end: Boundary) {
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
        let Some(parent) = self.stack.last_mut() else {
            return;
        };
        if self
            .lexemes
            .peek()
            .is_none_or(|(span, _)| span.start >= end)
        {
            return;
        }
        let mut wanted = self.sink.token_kinds();
        while let Some((span, kind)) = self.lexemes.next_if(|it| it.0.start < end) {
            let kind = projection::lexical_kind(parent.context, kind);
            let bits = syntax_types::kind_bits(kind);
            let trivia = matches!(
                kind,
                Kind::Extra(_) | Kind::Token(Token::Block | Token::Line)
            );
            if wanted.0 & (1 << (u16::from(bits) % 64)) != 0
                && self.sink.token_demand(bits, span.start, span.end) == TokenDemand::WithTokens
            {
                let operator = parent.fields
                    && !trivia
                    && matches!(
                        parent.node,
                        Node::AssignmentExpression
                            | Node::BinaryExpression
                            | Node::LogicalExpression
                            | Node::UnaryExpression
                            | Node::UpdateExpression
                    )
                    && !PARENTHESES
                        .iter()
                        .any(|marker| marker.0 == span.source_text(self.source));
                let field = if operator {
                    Field::Operator
                } else {
                    Field::None
                };
                self.sink.visit_leaf(
                    SyntaxNode {
                        id: self.id,
                        kind: u16::from(bits).into(),
                        tag: 0,
                        field: u16::from(FieldCode::from(field)).into(),
                        ordinal: parent.ordinal,
                        significant: parent.significant,
                        start: span.start,
                        trivia,
                    },
                    span.end,
                );
                wanted = self.sink.token_kinds();
            }
            parent.ordinal += 1;
            parent.significant += u32::from(!trivia);
            self.id += 1;
        }
    }

    /// A native leaf may still own a requested lexical child. An index
    /// signature name wraps its annotation despite projecting as Identifier.
    fn leaf_event(&mut self, node: Node, span: Span, context: Context) -> Criterion {
        let needs_children = self
            .sink
            .wants_children(syntax_types::kind_bits(Kind::Node(node)));
        self.binding.is_none()
            && matches!(
                node,
                Node::Identifier
                    | Node::Literal
                    | Node::ThisExpression
                    | Node::Super
                    | Node::EmptyStatement
                    | Node::DebuggerStatement
            )
            && (self.demand == TokenDemand::NodesOnly
                || (!needs_children
                    && self.lexemes.peek().is_some_and(|(token, kind)| {
                        if *token != span {
                            return false;
                        }
                        let lexical =
                            syntax_types::kind_bits(projection::lexical_kind(context, *kind));
                        self.sink.token_kinds().0 & (1 << (u16::from(lexical) % 64)) == 0
                    })))
    }
    /// Open a grammar production, even when only its descendants are observable.
    fn begin(&mut self, node: Node, span: Span, native: Option<AstKind<'ast>>, context: Context) {
        self.cover(
            self.binding
                .as_ref()
                .and_then(|it| it.decorators.first())
                .map_or(span.start, |it| it.span.start),
        );
        let bits = syntax_types::kind_bits(Kind::Node(node));
        let leaf = !matches!(native, Some(AstKind::TSIndexSignatureName(_)))
            && self.leaf_event(node, span, context);
        let decision = if leaf {
            VisitDecision::Enter
        } else {
            let nodes = native.map_or(ChildKinds(u64::MAX), children);
            self.sink
                .begin_node(bits, ChildKinds(nodes.0 | self.lexical.0))
        };
        let requested = decision == VisitDecision::Enter;
        let mut event = SyntaxNode {
            id: self.id,
            kind: u16::from(bits).into(),
            start: span.start,
            ordinal: 0,
            significant: 0,
            trivia: false,
            tag: 0,
            field: 0,
        };
        self.id += 1;
        if let Some(parent) = self.stack.last_mut() {
            event.ordinal = parent.ordinal;
            event.significant = parent.significant;
            parent.ordinal += 1;
            parent.significant += 1;
            if parent.fields {
                event.field = u16::from(FieldCode::from(parent.role(
                    node,
                    span.start,
                    self.holding.positional(parent.node, Ordinal(parent.placed)),
                )))
                .into();
            }
        }
        if decision == VisitDecision::SkipSubtree {
            if self.demand == TokenDemand::WithTokens {
                while self
                    .lexemes
                    .next_if(|(token, _)| token.start < span.end)
                    .is_some()
                {
                    self.id += 1;
                }
            }
            self.leaf = true;
            return;
        }
        if requested {
            if self.sink.wants_tag(bits) {
                event.tag = tag(native);
            }
            if leaf {
                self.sink.visit_leaf(event, span.end);
                if self.demand == TokenDemand::WithTokens {
                    let _covered = self.lexemes.next();
                    self.id += 1;
                }
                self.leaf = true;
                return;
            }
            self.sink.enter(event);
        }
        let fields = requested && self.sink.wants_fields(bits);
        let shared = fields
            && matches!(native, Some(AstKind::ExportSpecifier(it)) if it.local.span().start==it.exported.span().start);
        self.stack.push(Frame {
            node,
            end: span.end,
            context,
            fields,
            clauses: if fields {
                writer::field_starts(native)
            } else {
                [None; 3]
            },
            shared,
            defaulted: false,
            placed: 0,
            ordinal: 0,
            significant: 0,
        });
    }
    /// Consume the last tokens owned by this frame.
    fn close(&mut self) {
        if std::mem::take(&mut self.leaf) {
            return;
        }
        if let Some(frame) = self.stack.last() {
            let end = frame.end;
            self.cover(end);
            let _closed = self.stack.pop();
            self.sink.leave(end);
        }
    }
    /// Synthetic names of meta properties and global declarations.
    fn identifier(&mut self, span: Span) {
        self.begin(Node::Identifier, span, None, Context::Identifier);
        self.close();
    }
    /// Both names have fixed spellings in the grammar.
    fn meta(&mut self, span: Span, [first, last]: [NameText<'_>; 2]) {
        self.identifier(Span::new(
            span.start,
            span.start + u32::try_from(<&str>::from(first).len()).unwrap_or(0),
        ));
        self.identifier(Span::new(
            span.end - u32::try_from(<&str>::from(last).len()).unwrap_or(0),
            span.end,
        ));
    }
}
impl<'ast, V: SyntaxVisitServicePort, H: FieldHoldingServicePort, L: Iterator<Item = (Span, Kind)>>
    Visit<'ast> for Stream<'_, 'ast, V, H, L>
{
    fn enter_node(&mut self, kind: AstKind<'ast>) {
        let Some(mut node) = schemas::node_kind(kind) else {
            return;
        };
        let mut ancestors = self.stack.iter().rev().map(|frame| frame.node);
        let parent = ancestors.next();
        if node == Node::Identifier
            && matches!(
                parent,
                Some(
                    Node::JSXAttribute
                        | Node::JSXOpeningElement
                        | Node::JSXClosingElement
                        | Node::JSXMemberExpression
                        | Node::JSXNamespacedName
                )
            )
        {
            node = Node::JSXIdentifier;
        }
        let mut span = kind.span();
        if node == Node::Program {
            span = Span::new(0, self.length);
        }
        if let AstKind::TemplateElement(it) = kind {
            span.start = span.start.saturating_sub(1);
            span.end = (span.end + if it.tail { 1 } else { 2 }).min(self.length);
        }
        if let Some(end) = self.binding.as_ref().and_then(|it| it.end) {
            span.end = end.into();
        }
        let context = match (node, parent) {
            (Node::Identifier, Some(Node::Property))
                if ancestors.next() == Some(Node::ObjectExpression)
                    && ancestors.next() == Some(Node::TSImportType)
                    && kind
                        .identifier_name()
                        .is_some_and(|name| name == IMPORT_OPTIONS_KEY) =>
            {
                Context::ImportOptions
            }
            (Node::Identifier, _) => Context::Identifier,
            (Node::JSXIdentifier, _) => Context::JsxName,
            (Node::Literal, Some(Node::JSXAttribute)) => Context::JsxString,
            _ => Context::Ordinary,
        };
        self.begin(node, span, Some(kind), context);
        if self.leaf {
            return;
        }
        if let Some(binding) = self.binding.take() {
            for decorator in binding.decorators {
                self.visit_decorator(decorator);
            }
            self.hold = Some(Count::from(self.stack.len()));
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
        if schemas::node_kind(kind).is_some() && self.hold != Some(Count::from(self.stack.len())) {
            self.close();
        }
    }
    // Oxc's default enter_node callback cannot cancel recursion. Own the
    // child calls for productions with a closed, non-leaf grammar.
    fn visit_program(&mut self, it: &Program<'ast>) {
        self.enter_node(AstKind::Program(self.alloc(it)));
        if !self.leaf {
            if let Some(hashbang) = &it.hashbang {
                self.visit_hashbang(hashbang);
            }
            self.visit_directives(&it.directives);
            self.visit_statements(&it.body);
        }
        self.close();
    }
    fn visit_ts_type_annotation(&mut self, it: &TSTypeAnnotation<'ast>) {
        self.enter_node(AstKind::TSTypeAnnotation(self.alloc(it)));
        if !self.leaf {
            self.visit_ts_type(&it.type_annotation);
        }
        self.close();
    }
    fn visit_ts_type_parameter_instantiation(&mut self, it: &TSTypeParameterInstantiation<'ast>) {
        self.enter_node(AstKind::TSTypeParameterInstantiation(self.alloc(it)));
        if !self.leaf {
            self.visit_ts_types(&it.params);
        }
        self.close();
    }
    fn visit_ts_type_parameter_declaration(&mut self, it: &TSTypeParameterDeclaration<'ast>) {
        self.enter_node(AstKind::TSTypeParameterDeclaration(self.alloc(it)));
        if !self.leaf {
            self.visit_ts_type_parameters(&it.params);
        }
        self.close();
    }
    fn visit_ts_type_reference(&mut self, it: &TSTypeReference<'ast>) {
        self.enter_node(AstKind::TSTypeReference(self.alloc(it)));
        if !self.leaf {
            self.visit_ts_type_name(&it.type_name);
            if let Some(args) = &it.type_arguments {
                self.visit_ts_type_parameter_instantiation(args);
            }
        }
        self.close();
    }
    fn visit_ts_qualified_name(&mut self, it: &TSQualifiedName<'ast>) {
        self.enter_node(AstKind::TSQualifiedName(self.alloc(it)));
        if !self.leaf {
            self.visit_ts_type_name(&it.left);
            self.visit_identifier_name(&it.right);
        }
        self.close();
    }
    fn visit_ts_import_type_qualified_name(&mut self, it: &TSImportTypeQualifiedName<'ast>) {
        self.enter_node(AstKind::TSImportTypeQualifiedName(self.alloc(it)));
        if !self.leaf {
            self.visit_ts_import_type_qualifier(&it.left);
            self.visit_identifier_name(&it.right);
        }
        self.close();
    }
    fn visit_ts_type_alias_declaration(&mut self, it: &TSTypeAliasDeclaration<'ast>) {
        self.enter_node(AstKind::TSTypeAliasDeclaration(self.alloc(it)));
        if !self.leaf {
            self.visit_binding_identifier(&it.id);
            if let Some(params) = &it.type_parameters {
                self.visit_ts_type_parameter_declaration(params);
            }
            self.visit_ts_type(&it.type_annotation);
        }
        self.close();
    }
    fn visit_ts_interface_declaration(&mut self, it: &TSInterfaceDeclaration<'ast>) {
        self.enter_node(AstKind::TSInterfaceDeclaration(self.alloc(it)));
        if !self.leaf {
            self.visit_binding_identifier(&it.id);
            if let Some(params) = &it.type_parameters {
                self.visit_ts_type_parameter_declaration(params);
            }
            self.visit_ts_interface_heritages(&it.extends);
            self.visit_ts_interface_body(&it.body);
        }
        self.close();
    }
    estree_children!();
}
