//! Stream the live `ESTree` grammar with one frame per open production.
use super::super::constants::{IMPORT_META, IMPORT_OPTIONS_KEY, NEW_TARGET};
use super::super::schemas;
use super::super::types::Context;
use super::Visitors;
use super::projection;
use super::writer::{self, source_order};
use super::{Boundary, Frame, Placed, SourceText, Stream, Tag};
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
    ArrowFunctionExpression, AssignmentTargetPropertyProperty, BindingProperty, FormalParameter,
    FormalParameterRest, ObjectProperty, TSAccessibility, TSTemplateLiteralType, TemplateLiteral,
    VariableDeclarator,
};
use oxc_ast_visit::Visit;
use oxc_span::{GetSpan as _, Span};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::{
    interface::SyntaxVisitServicePort,
    schema::{ChildKinds, SyntaxNode},
};
use ryo_language::{Count, FieldCode, Instruments, NameText, Offset, TokenDemand};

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
            lexemes: lexemes.peekable(),
            stack: Vec::new(),
            id: 0,
            binding: None,
            hold: None,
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

/// A mask of possible direct children. Open expression and statement lists
/// span every bit of the modulo-64 vocabulary. Closed productions can rule
/// out entire arms before the matcher materializes a frame.
fn children(node: Node, demand: TokenDemand) -> ChildKinds {
    let bit = |kind| 1_u64 << (u16::from(syntax_types::kind_bits(kind)) % 64);
    let mut mask = if demand == TokenDemand::WithTokens {
        bit(Kind::Extra(Extra::Whitespace))
            | bit(Kind::Token(Token::Line))
            | bit(Kind::Token(Token::Block))
            | bit(Kind::Token(Token::Punctuator))
            | bit(Kind::Token(Token::Keyword))
    } else {
        0
    };
    let possible: &[Node] = match (node, demand) {
        (Node::Literal, TokenDemand::WithTokens) => {
            for token in [
                Token::Boolean,
                Token::Numeric,
                Token::Null,
                Token::String,
                Token::RegularExpression,
                Token::JsxText,
            ] {
                mask |= bit(Kind::Token(token));
            }
            &[]
        }
        (
            Node::Literal
            | Node::EmptyStatement
            | Node::DebuggerStatement
            | Node::ThisExpression
            | Node::Super,
            _,
        ) => &[],
        (Node::VariableDeclaration, _) => &[Node::VariableDeclarator],
        (Node::MetaProperty | Node::BreakStatement | Node::ContinueStatement, _) => {
            &[Node::Identifier]
        }
        (Node::TryStatement, _) => &[Node::BlockStatement, Node::CatchClause],
        (Node::Identifier, _) => {
            if demand == TokenDemand::WithTokens {
                mask |= bit(Kind::Token(Token::Identifier));
            }
            &[Node::Decorator, Node::TSTypeAnnotation]
        }
        _ => return ChildKinds(u64::MAX),
    };
    for child in possible {
        mask |= bit(Kind::Node(*child));
    }
    ChildKinds(mask)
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
        while let Some((span, kind)) = self.lexemes.next_if(|it| it.0.start < end) {
            let kind = projection::lexical_kind(parent.context, kind);
            let bits = syntax_types::kind_bits(kind);
            let trivia = matches!(
                kind,
                Kind::Extra(_) | Kind::Token(Token::Block | Token::Line)
            );
            if self.sink.token_demand(bits) == TokenDemand::WithTokens {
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
                self.sink.enter(SyntaxNode {
                    id: self.id,
                    kind: u16::from(bits).into(),
                    tag: 0,
                    field: u16::from(FieldCode::from(field)).into(),
                    ordinal: parent.ordinal,
                    significant: parent.significant,
                    start: span.start,
                    trivia,
                });
                self.sink.leave(span.end);
            }
            parent.ordinal += 1;
            parent.significant += u32::from(!trivia);
            self.id += 1;
        }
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
        let available = if self.sink.wants_children(bits) {
            children(node, self.demand)
        } else {
            ChildKinds(u64::MAX)
        };
        let requested = self.sink.begin_node(bits, available);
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
        if requested {
            if self.sink.wants_tag(bits) {
                event.tag = tag(native);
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
    estree_children!();
}
