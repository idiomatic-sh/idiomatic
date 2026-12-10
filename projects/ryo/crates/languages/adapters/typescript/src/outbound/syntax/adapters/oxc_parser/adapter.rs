//! Read TypeScript with Oxc and project its typed AST into TypeScript-ESTree nodes.

use super::constants::{IMPORT_META, IMPORT_OPTIONS_KEY, NEW_TARGET, NOT_UTF8};
use super::flow::service::drafted_flow;
use super::patterns::service::{carried, constructed};
use super::projection::service::{
    annotate, attach, expression_body, gap, insert, jsx_names, leaf, meta_words, node_properties,
    normalized, parameter,
};
use super::schemas::{node_kind, source_type_of, token_kind};
use super::types::{
    ChildCursor, FlowDraft, NodePositions, NodeProperty, OxcDecoded, OxcPiece, Text, VisitorStack,
};
use super::writer::service::NumberedWriter;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{LOWERED_FLAG, RAISED_FLAG, TYPESCRIPT_SYNTAX_FLAG};
use crate::domain::syntax::types::{Dialect, Kind};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{FlowWant, SyntaxSource, WalkBuffers, Wants};
use oxc_allocator::{Allocator, Vec as ArenaVec};
use oxc_ast::{
    AstKind,
    ast::{
        ArrowFunctionExpression, FormalParameter, FormalParameterRest, ImportMeta, JSXAttribute,
        JSXClosingElement, JSXMemberExpression, JSXNamespacedName, JSXOpeningElement, NewTarget,
        TSGlobalDeclaration, VariableDeclarator,
    },
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::{ParseOptions, Parser, ParserReturn, config::TokensParserConfig};
use oxc_span::{GetSpan as _, Span};
use ryo_language::{
    ByteSlice, FileTreeWriter, IdentifierTest, NameText, Offset, SourceWords, SyntaxAcceptance,
    Trees as _, TreesService, WalkError, WordForm,
};

/// The Oxc syntax adapter.
#[derive(Debug)]
pub(crate) struct SyntaxOxcParserAdapter;

/// Unit ECMAScript identifier classifier exposed through `SyntaxPort::source_words`.
struct TypeScriptIdentifierTest;

impl IdentifierTest for TypeScriptIdentifierTest {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            *slot = if oxc_syntax::identifier::is_identifier_name(<&str>::from(*text)) {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}

impl<'a> Visit<'a> for VisitorStack<'a> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        if let Some(value) = kind.identifier_name() {
            let import_options = value == IMPORT_OPTIONS_KEY
                && self.open.iter().rev().take(3).map(|piece| piece.kind).eq([
                    Kind::Node(Node::Property),
                    Kind::Node(Node::ObjectExpression),
                    Kind::Node(Node::TSImportType),
                ]);
            self.decoded.push(OxcDecoded {
                span: kind.span(),
                value: NameText::from(value.as_str()),
                token_kind: if import_options {
                    Token::Keyword
                } else {
                    Token::Identifier
                },
            });
        }
        if let Some(value) = kind.as_private_identifier() {
            self.decoded.push(OxcDecoded {
                span: value.span,
                value: NameText::from(value.name.as_str()),
                token_kind: Token::PrivateIdentifier,
            });
        }
        if let AstKind::TemplateLiteral(template) = kind
            && template.expressions.is_empty()
            && !self
                .open
                .last()
                .is_some_and(|piece| piece.kind == Kind::Node(Node::TaggedTemplateExpression))
            && let [quasi] = template.quasis.as_slice()
            && let Some(cooked) = &quasi.value.cooked
        {
            self.decoded.push(OxcDecoded {
                span: template.span,
                value: NameText::from(cooked.as_str()),
                token_kind: Token::Template,
            });
        }
        if let AstKind::StringLiteral(literal) = kind {
            self.decoded.push(OxcDecoded {
                span: literal.span,
                value: NameText::from(literal.value.as_str()),
                token_kind: Token::String,
            });
        }
        constructed(self, kind);
        let carries = carried(self, kind);
        self.open.push(OxcPiece {
            kind: node_kind(kind).map_or(Kind::Extra(Extra::Error), Kind::Node),
            span: kind.span(),
            children: ArenaVec::new_in(&self.allocator),
            text: Text::Source,
            cursor: ChildCursor(0),
            properties: node_properties(self.allocator, &self.scoping, kind),
            carries,
            node: Some(kind.node_id()),
        });
    }

    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
        normalized(
            self,
            |projection| walk::walk_jsx_attribute(projection, it),
            jsx_names,
        );
    }
    fn visit_jsx_opening_element(&mut self, it: &JSXOpeningElement<'a>) {
        normalized(
            self,
            |projection| walk::walk_jsx_opening_element(projection, it),
            jsx_names,
        );
    }
    fn visit_jsx_closing_element(&mut self, it: &JSXClosingElement<'a>) {
        normalized(
            self,
            |projection| walk::walk_jsx_closing_element(projection, it),
            jsx_names,
        );
    }
    fn visit_jsx_member_expression(&mut self, it: &JSXMemberExpression<'a>) {
        normalized(
            self,
            |projection| walk::walk_jsx_member_expression(projection, it),
            jsx_names,
        );
    }
    fn visit_jsx_namespaced_name(&mut self, it: &JSXNamespacedName<'a>) {
        normalized(
            self,
            |projection| walk::walk_jsx_namespaced_name(projection, it),
            jsx_names,
        );
    }
    fn visit_import_meta(&mut self, it: &ImportMeta) {
        let words = meta_words(self, it.span, IMPORT_META.map(NameText::from));
        normalized(
            self,
            |projection| walk::walk_import_meta(projection, it),
            |piece| piece.children.extend(words),
        );
    }
    fn visit_new_target(&mut self, it: &NewTarget) {
        let words = meta_words(self, it.span, NEW_TARGET.map(NameText::from));
        normalized(
            self,
            |projection| walk::walk_new_target(projection, it),
            |piece| piece.children.extend(words),
        );
    }
    fn visit_ts_global_declaration(&mut self, it: &TSGlobalDeclaration<'a>) {
        let allocator = self.allocator;
        normalized(
            self,
            |projection| walk::walk_ts_global_declaration(projection, it),
            |piece| {
                piece.children.push(leaf(
                    allocator,
                    Kind::Node(Node::Identifier),
                    it.global_span,
                ));
            },
        );
    }
    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        normalized(
            self,
            |projection| walk::walk_variable_declarator(projection, it),
            annotate,
        );
    }
    fn visit_formal_parameter(&mut self, it: &FormalParameter<'a>) {
        let allocator = self.allocator;
        normalized(
            self,
            |projection| walk::walk_formal_parameter(projection, it),
            |piece| parameter(allocator, piece, it),
        );
    }
    fn visit_formal_parameter_rest(&mut self, it: &FormalParameterRest<'a>) {
        normalized(
            self,
            |projection| walk::walk_formal_parameter_rest(projection, it),
            |piece| {
                annotate(piece);
                piece.kind = Kind::Extra(Extra::Error);
            },
        );
    }
    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        if it.expression {
            normalized(
                self,
                |projection| walk::walk_arrow_function_expression(projection, it),
                expression_body,
            );
        } else {
            walk::walk_arrow_function_expression(self, it);
        }
    }
    fn leave_node(&mut self, _node: AstKind<'a>) {
        if self
            .deferred
            .as_ref()
            .is_some_and(|depth| self.open.len() == depth.0 + 1)
        {
            return;
        }
        if let Some(piece) = self.open.pop() {
            attach(self, piece);
        }
    }
}

impl SyntaxPort for SyntaxOxcParserAdapter {
    fn read(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        builder: &mut FileTreeWriter<'_>,
        wants: Wants,
        buffers: &mut WalkBuffers,
    ) -> Result<(), WalkError> {
        let mut out = NumberedWriter::new(builder, buffers, wants);
        project(text, dialect, &mut out);
        Ok(())
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Declared {
            identifier: &TypeScriptIdentifierTest,
            columns: &[],
        }
    }
}

/// Creates an empty projection stack backed by `allocator` with `scoping`.
fn visitor_stack(allocator: &Allocator, scoping: oxc_semantic::Scoping) -> VisitorStack<'_> {
    VisitorStack {
        allocator,
        open: ArenaVec::new_in(&allocator),
        roots: ArenaVec::new_in(&allocator),
        decoded: ArenaVec::new_in(&allocator),
        deferred: None,
        scoping,
        carriers: ArenaVec::new_in(&allocator),
        pending: ArenaVec::new_in(&allocator),
    }
}

/// Collects tokens, hashbang, and comments from `parsed` and inserts them with inter-token gaps into `root`.
fn attach_leaves<'a>(
    allocator: &'a Allocator,
    parsed: &ParserReturn<'a>,
    decoded: &[OxcDecoded<'a>],
    source: NameText<'_>,
    length: Offset,
    root: &mut OxcPiece<'a>,
    out: &mut NumberedWriter<'_, '_, '_>,
) {
    let mut leaves = ArenaVec::with_capacity_in(
        parsed.tokens.len()
            + parsed.program.comments.len()
            + usize::from(parsed.program.hashbang.is_some()),
        &allocator,
    );
    for token in &parsed.tokens {
        if token.start() < token.end() {
            let span = Span::new(token.start(), token.end());
            let mapped = match token_kind(token.kind()) {
                Ok(token) => Kind::Token(token),
                Err(unrecognized) => {
                    let message = format!("unrecognized parser token: {unrecognized:?}");
                    out.diagnose(
                        NameText::from(message.as_str()),
                        Offset::from(span.start),
                        Offset::from(span.end),
                    );
                    Kind::Extra(Extra::Error)
                }
            };
            let mut piece = leaf(allocator, mapped, span);
            let found = match decoded.binary_search_by_key(&(span.start, span.end), |entry| {
                (entry.span.start, entry.span.end)
            }) {
                Ok(index) => decoded.get(index),
                Err(_) => None,
            };
            if let Some(entry) = found {
                piece.kind = Kind::Token(entry.token_kind);
                piece.text = Text::Decoded(entry.value);
            }
            leaves.push(piece);
        }
    }
    if let Some(hashbang) = &parsed.program.hashbang {
        leaves.push(leaf(allocator, Kind::Extra(Extra::Hashbang), hashbang.span));
    }
    for comment in &parsed.program.comments {
        leaves.push(leaf(
            allocator,
            Kind::Token(if comment.is_line() {
                Token::Line
            } else {
                Token::Block
            }),
            comment.span,
        ));
    }
    leaves.sort_unstable_by_key(|piece| piece.span.start);
    let mut end = 0;
    for token in leaves {
        if token.span.start > end {
            gap(
                allocator,
                root,
                source,
                Offset::from(end),
                Offset::from(token.span.start),
            );
        }
        end = token.span.end;
        insert(root, token);
    }
    let readable = u32::try_from(<&str>::from(source).len()).unwrap_or(u32::MAX);
    if end < readable {
        gap(
            allocator,
            root,
            source,
            Offset::from(end),
            Offset::from(readable),
        );
    }
    let length_bytes = u32::from(length);
    if readable < length_bytes {
        insert(
            root,
            leaf(
                allocator,
                Kind::Extra(Extra::Error),
                Span::new(readable, length_bytes),
            ),
        );
    }
}

/// Reports syntax acceptance and all parser, semantic, and non-UTF-8 diagnostics onto `out`.
fn report_diagnostics(
    parsed: &ParserReturn<'_>,
    semantic: &oxc_semantic::SemanticBuilderReturn<'_>,
    readable: Offset,
    length: Offset,
    out: &mut NumberedWriter<'_, '_, '_>,
) {
    let readable_bytes = u32::from(readable);
    out.accept(
        if parsed.diagnostics.is_empty() && semantic.diagnostics.is_empty() && readable == length {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        },
    );
    for diagnostic in parsed.diagnostics.iter().chain(semantic.diagnostics.iter()) {
        let span = diagnostic
            .labels
            .as_slice()
            .first()
            .map_or(Span::new(0, readable_bytes), |label| {
                Span::new(label.offset(), label.offset().saturating_add(label.len()))
            });
        let message = diagnostic.to_string();
        out.diagnose(
            NameText::from(message.as_str()),
            Offset::from(span.start),
            Offset::from(span.end),
        );
    }
    if readable < length {
        out.diagnose(NameText::from(NOT_UTF8), readable, length);
    }
}

/// Reads the text with Oxc and projects it into the standard tree, which `out` writes.
fn project(text: SyntaxSource<'_>, dialect: Dialect, out: &mut NumberedWriter<'_, '_, '_>) {
    let source = TreesService.readable_text(ByteSlice::from(text.0)).0;
    let source_str = <&str>::from(source);
    let allocator = Allocator::default();
    let source_type = source_type_of(dialect);
    let parsed = Parser::new(&allocator, source_str, source_type)
        .with_options(ParseOptions {
            preserve_parens: false,
            ..ParseOptions::default()
        })
        .with_config(TokensParserConfig)
        .parse();
    let needs_flow = out.needs_flow() == FlowWant::Needed;
    let semantic = oxc_semantic::SemanticBuilder::new()
        .with_check_syntax_error(true)
        .with_build_nodes(true)
        .with_cfg(needs_flow)
        .build(&parsed.program);
    let mut flow = needs_flow.then(|| {
        let mut draft = FlowDraft::default();
        drafted_flow(&semantic.semantic, &mut draft);
        (
            draft,
            NodePositions(vec![None; semantic.semantic.nodes().len()]),
        )
    });
    let length = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
    let readable = Offset::from(u32::try_from(source_str.len()).unwrap_or(u32::MAX));
    report_diagnostics(&parsed, &semantic, readable, length, out);
    let mut projection = visitor_stack(&allocator, semantic.semantic.into_scoping());
    projection.visit_program(&parsed.program);
    projection
        .decoded
        .sort_unstable_by_key(|decoded| (decoded.span.start, decoded.span.end));
    let mut root = projection.roots.remove(0);
    root.span = Span::new(0, u32::from(length));
    root.properties.push(NodeProperty {
        id: TYPESCRIPT_SYNTAX_FLAG,
        value: NameText::from(if source_type.is_typescript() {
            RAISED_FLAG
        } else {
            LOWERED_FLAG
        }),
    });
    attach_leaves(
        &allocator,
        &parsed,
        &projection.decoded,
        source,
        length,
        &mut root,
        out,
    );
    let positions = flow.as_mut().map_or(&mut [][..], |(_, node_positions)| {
        node_positions.0.as_mut_slice()
    });
    out.tree(&mut root, &mut projection.carriers, positions, source);
    if let Some((draft, node_positions)) = flow {
        out.flow(&draft, &node_positions);
    }
    out.patterns(
        &allocator,
        source,
        &projection.carriers,
        &projection.scoping,
    );
}
