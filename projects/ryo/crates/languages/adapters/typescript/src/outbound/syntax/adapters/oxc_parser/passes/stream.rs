//! Stream the live `ESTree` grammar with one frame per open production.
use super::super::constants::{IMPORT_META, IMPORT_OPTIONS_KEY, NEW_TARGET};
use super::super::schemas;
use super::super::types::Context;
use super::super::types::NodeMapping;
use super::super::types::Production;
use super::Visitors;
use super::projection;
use super::writer::{self, source_order};
use super::{
    BindingClose, BindingEnd, BindingVisit, Boundary, DeliveryState, Frame, Placed, PropertyPhase,
    Stream,
};
use super::{NativeReader, OxcBinding};
use crate::domain::extras::types::Extra;
use crate::domain::field_holding::interface::FieldHoldingServicePort;
use crate::domain::fields::constants::PARENTHESES;
use crate::domain::fields::types::Field;
use crate::domain::fields::types::Ordinal;
use crate::domain::fields::types::{ClauseStart, Sharing};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use core::cmp::Ordering;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    Argument, ArrowFunctionExpression, AssignmentTargetPropertyProperty, BindingProperty,
    Expression, FormalParameter, FormalParameterRest, ObjectProperty, Program,
    TSImportTypeQualifiedName, TSInterfaceDeclaration, TSQualifiedName, TSTemplateLiteralType,
    TSTypeAliasDeclaration, TSTypeAnnotation, TSTypeParameterDeclaration,
    TSTypeParameterInstantiation, TSTypeReference, TemplateLiteral, VariableDeclarator,
};
use oxc_ast_visit::Visit;
use oxc_span::{GetSpan as _, Span};
use ryo_language::PointName;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::StreamCount;
use ryo_language::walk::concepts::syntax_visit::schema::{SiblingSignificance, SyntaxDemand};
use ryo_language::walk::concepts::syntax_visit::{
    interface::SyntaxVisitServicePort,
    schema::{ChildKinds, SyntaxNode, VisitDecision},
};
use ryo_language::{Count, FieldCode, Instruments, NameText, TokenDemand};

/// File measurement owned by this operation.
enum StreamPoint {
    /// One invocation including rejected inputs.
    Deliver,
}
impl From<StreamPoint> for PointName {
    fn from(point: StreamPoint) -> Self {
        match point {
            StreamPoint::Deliver => concat!(module_path!(), stringify!(.stream)).into(),
        }
    }
}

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
        let mut scanned = 0;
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
            if I::COUNTS {
                scanned += 1;
            }
            cursor = cursor.max(span.end);
            Some((span, kind))
        });
        let mark = self.instruments.enter(StreamPoint::Deliver.into());
        let mut walk = <Self as Visitors>::Grammar::from((
            &mut *self.sink,
            self.holding,
            source,
            length,
            demand,
            lexemes,
        ));
        walk.visit_program(program);
        let mut totals = walk.totals;
        totals.lexemes_scanned = scanned;
        self.instruments.leave(
            mark,
            &[
                StreamCount::LexemesScanned(totals.lexemes_scanned).into(),
                StreamCount::TokensDelivered(totals.tokens_delivered).into(),
                StreamCount::SubtreesSkipped(totals.subtrees_skipped).into(),
            ],
        );
        status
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
    /// Last clause starting no later than the current child.
    fn clause(&self, start: Boundary, initial: Field) -> Field {
        self.clauses
            .iter()
            .rev()
            .find_map(|clause| match clause {
                ClauseStart::At(it) if u32::from(it.start) <= start => Some(it.field),
                ClauseStart::Omitted | ClauseStart::At(_) => None,
            })
            .unwrap_or(initial)
    }
    /// Roles determined by both the holder and its child.
    fn compound(&mut self, child: Node, start: Boundary, at: Placed) -> Field {
        let holder = self.node;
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
            (Node::SwitchCase, _) => self.clause(start, Field::Test),
            (
                Node::ImportDeclaration | Node::ExportNamedDeclaration | Node::ExportAllDeclaration,
                Node::ImportAttribute,
            ) => Field::Attributes,
            (Node::ImportDeclaration, Node::Literal) => Field::Source,
            (Node::ImportDeclaration, _)
            | (Node::ExportNamedDeclaration, Node::ExportSpecifier) => Field::Specifiers,
            (Node::ExportNamedDeclaration, _) => self.clause(start, Field::Declaration),
            (Node::ExportAllDeclaration, _) => self.clause(start, Field::Exported),
            (Node::ExportSpecifier, _) => {
                if (at == 0) == (self.shared == Sharing::Shared) {
                    Field::Exported
                } else {
                    Field::Local
                }
            }
            (Node::Property, Node::AssignmentPattern) => {
                self.defaulted = PropertyPhase::Defaulted;
                Field::Value
            }
            (Node::Property, _) if self.defaulted == PropertyPhase::Defaulted => Field::Key,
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
            (Node::ForStatement, _) => self.clause(start, Field::Init),
            (Node::ArrowFunctionExpression, _) => self.clause(start, Field::Params),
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
            ) => self.clause(start, Field::Id),
            (Node::TSTypeParameter, _) => self.clause(start, Field::Name),
            (Node::TSMethodSignature | Node::TSMappedType, _) => self.clause(start, Field::Key),
            (Node::TSImportType, Node::ObjectExpression) => Field::Options,
            (Node::TSImportType, _) => self.clause(start, Field::Source),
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
    let child = |element: AstKind<'_>| match schemas::node_kind(element) {
        NodeMapping::Emit(it) => node(it),
        NodeMapping::Transparent => u64::MAX,
    };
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
                let operator = parent.fields == SyntaxDemand::Resolve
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
                self.totals.tokens_delivered += 1;
                self.sink.visit_leaf(
                    SyntaxNode {
                        id: self.id,
                        kind: u16::from(bits).into(),
                        tag: 0,
                        field: u16::from(FieldCode::from(field)).into(),
                        ordinal: parent.ordinal,
                        significant: parent.significant,
                        start: span.start,
                        significance: if trivia {
                            SiblingSignificance::Trivia
                        } else {
                            SiblingSignificance::Significant
                        },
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
    fn leaf_event(&mut self, node: Node, span: Span, context: Context) -> DeliveryState {
        let needs_children = self
            .sink
            .wants_children(syntax_types::kind_bits(Kind::Node(node)));
        if matches!(self.binding, BindingVisit::Idle)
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
                || (needs_children == SyntaxDemand::Skip
                    && self.lexemes.peek().is_some_and(|(token, kind)| {
                        if *token != span {
                            return false;
                        }
                        let lexical =
                            syntax_types::kind_bits(projection::lexical_kind(context, *kind));
                        self.sink.token_kinds().0 & (1 << (u16::from(lexical) % 64)) == 0
                    })))
        {
            DeliveryState::Complete
        } else {
            DeliveryState::Open
        }
    }
    /// Open a grammar production, even when only its descendants are observable.
    fn begin(&mut self, node: Node, span: Span, native: Production<'ast>, context: Context) {
        self.cover(
            match &self.binding {
                BindingVisit::Idle => None,
                BindingVisit::Pending(it) => it.decorators.first(),
            }
            .map_or(span.start, |it| it.span.start),
        );
        let bits = syntax_types::kind_bits(Kind::Node(node));
        let leaf = !matches!(native, Production::Native(AstKind::TSIndexSignatureName(_)))
            && self.leaf_event(node, span, context) == DeliveryState::Complete;
        let decision = if leaf {
            VisitDecision::Enter
        } else {
            let nodes = match native {
                Production::Native(kind) => children(kind),
                Production::Synthetic => ChildKinds(u64::MAX),
            };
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
            significance: SiblingSignificance::Significant,
            tag: 0,
            field: 0,
        };
        self.id += 1;
        if let Some(parent) = self.stack.last_mut() {
            event.ordinal = parent.ordinal;
            event.significant = parent.significant;
            parent.ordinal += 1;
            parent.significant += 1;
            if parent.fields == SyntaxDemand::Resolve {
                event.field = u16::from(FieldCode::from(parent.role(
                    node,
                    span.start,
                    self.holding.positional(parent.node, Ordinal(parent.placed)),
                )))
                .into();
            }
        }
        if decision == VisitDecision::SkipSubtree {
            self.skip_subtree(span);
            return;
        }
        if requested {
            if self.sink.wants_tag(bits) == SyntaxDemand::Resolve {
                event.tag = schemas::tag(native);
            }
            if leaf {
                self.sink.visit_leaf(event, span.end);
                if self.demand == TokenDemand::WithTokens {
                    let _covered = self.lexemes.next();
                    self.id += 1;
                }
                self.leaf = DeliveryState::Complete;
                return;
            }
            self.sink.enter(event);
        }
        let fields = if requested {
            self.sink.wants_fields(bits)
        } else {
            SyntaxDemand::Skip
        };
        let shared = fields == SyntaxDemand::Resolve
            && matches!(native, Production::Native(AstKind::ExportSpecifier(it)) if it.local.span().start==it.exported.span().start);
        self.stack.push(Frame {
            node,
            end: span.end,
            context,
            fields,
            clauses: if fields == SyntaxDemand::Resolve {
                writer::field_starts(native)
            } else {
                [ClauseStart::Omitted; 3]
            },
            shared: if shared {
                Sharing::Shared
            } else {
                Sharing::Apart
            },
            defaulted: PropertyPhase::Initial,
            placed: 0,
            ordinal: 0,
            significant: 0,
        });
    }
    /// Advance the lexical cursor over the skipped production.
    fn skip_subtree(&mut self, span: Span) {
        self.totals.subtrees_skipped += 1;
        if self.demand == TokenDemand::WithTokens {
            while self
                .lexemes
                .next_if(|(token, _)| token.start < span.end)
                .is_some()
            {
                self.id += 1;
            }
        }
        self.leaf = DeliveryState::Complete;
    }
    /// Consume the last tokens owned by this frame.
    fn close(&mut self) {
        if std::mem::take(&mut self.leaf) == DeliveryState::Complete {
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
        self.begin(
            Node::Identifier,
            span,
            Production::Synthetic,
            Context::Identifier,
        );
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
        let NodeMapping::Emit(mut node) = schemas::node_kind(kind) else {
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
        if let BindingVisit::Pending(OxcBinding {
            end: BindingEnd::Extended(end),
            ..
        }) = &self.binding
        {
            span.end = (*end).into();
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
        self.begin(node, span, Production::Native(kind), context);
        if self.leaf == DeliveryState::Complete {
            return;
        }
        if let BindingVisit::Pending(binding) = std::mem::take(&mut self.binding) {
            for decorator in binding.decorators {
                self.visit_decorator(decorator);
            }
            self.hold = BindingClose::Annotation(Count::from(self.stack.len()));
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
        if matches!(schemas::node_kind(kind), NodeMapping::Emit(_))
            && self.hold != BindingClose::Annotation(Count::from(self.stack.len()))
        {
            self.close();
        }
    }
    // Oxc's default enter_node callback cannot cancel recursion. Own the
    // child calls for productions with a closed, non-leaf grammar.
    fn visit_program(&mut self, it: &Program<'ast>) {
        self.enter_node(AstKind::Program(self.alloc(it)));
        if self.leaf == DeliveryState::Open {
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
        if self.leaf == DeliveryState::Open {
            self.visit_ts_type(&it.type_annotation);
        }
        self.close();
    }
    fn visit_ts_type_parameter_instantiation(&mut self, it: &TSTypeParameterInstantiation<'ast>) {
        self.enter_node(AstKind::TSTypeParameterInstantiation(self.alloc(it)));
        if self.leaf == DeliveryState::Open {
            self.visit_ts_types(&it.params);
        }
        self.close();
    }
    fn visit_ts_type_parameter_declaration(&mut self, it: &TSTypeParameterDeclaration<'ast>) {
        self.enter_node(AstKind::TSTypeParameterDeclaration(self.alloc(it)));
        if self.leaf == DeliveryState::Open {
            self.visit_ts_type_parameters(&it.params);
        }
        self.close();
    }
    fn visit_ts_type_reference(&mut self, it: &TSTypeReference<'ast>) {
        self.enter_node(AstKind::TSTypeReference(self.alloc(it)));
        if self.leaf == DeliveryState::Open {
            self.visit_ts_type_name(&it.type_name);
            if let Some(args) = &it.type_arguments {
                self.visit_ts_type_parameter_instantiation(args);
            }
        }
        self.close();
    }
    fn visit_ts_qualified_name(&mut self, it: &TSQualifiedName<'ast>) {
        self.enter_node(AstKind::TSQualifiedName(self.alloc(it)));
        if self.leaf == DeliveryState::Open {
            self.visit_ts_type_name(&it.left);
            self.visit_identifier_name(&it.right);
        }
        self.close();
    }
    fn visit_ts_import_type_qualified_name(&mut self, it: &TSImportTypeQualifiedName<'ast>) {
        self.enter_node(AstKind::TSImportTypeQualifiedName(self.alloc(it)));
        if self.leaf == DeliveryState::Open {
            self.visit_ts_import_type_qualifier(&it.left);
            self.visit_identifier_name(&it.right);
        }
        self.close();
    }
    fn visit_ts_type_alias_declaration(&mut self, it: &TSTypeAliasDeclaration<'ast>) {
        self.enter_node(AstKind::TSTypeAliasDeclaration(self.alloc(it)));
        if self.leaf == DeliveryState::Open {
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
        if self.leaf == DeliveryState::Open {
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
