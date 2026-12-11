//! Read TypeScript with Oxc and project its typed AST into TypeScript-ESTree nodes.

use super::arena::service::{
    alloc_node, append_child, node_at, node_at_mut, node_handle, push_decoded, push_prop,
};
use super::constants::{
    IMPORT_META, IMPORT_OPTIONS_KEY, NEW_TARGET, NO_INDEX, NOT_UTF8, SCRATCH_RETAIN_LIMIT,
};
use super::flow::service::drafted_flow;
use super::patterns::service::{carried, constructed};
use super::projection::service::{
    annotate, attach, expression_body, gap, insert_leaf, jsx_names, meta_words, node_properties,
    normalized, parameter,
};
use super::schemas::{node_kind, source_type_of, token_kind};
use super::types::{
    ArenaCapacity, BuiltProjection, CarrierNode, Carries, DecodedIndex, DraftedFlow, FlatArena,
    FlowDraft, NodeIndex, NodePositions, OxcDecoded, PropIndex, PropValue, RawLeaf, ScratchHandles,
    SemanticNodeIndex, TextPool, VisitorStack, WrittenNodePosition,
};
use super::writer::service::NumberedWriter;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{LOWERED_FLAG, RAISED_FLAG, TYPESCRIPT_SYNTAX_FLAG};
use crate::domain::syntax::types::{Dialect, Kind};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{
    FlowWant, PatternWant, SemanticWant, SiblingHandle, SyntaxSource, WalkBuffers, Wants,
};
use oxc_allocator::Allocator;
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
    ByteSlice, Count, FileTreeWriter, IdentifierTest, NameText, Offset, SourceWords,
    SyntaxAcceptance, Trees as _, TreesService, WalkError, WordForm,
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

impl<'a> Visit<'a> for VisitorStack<'_> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        if let Some(value) = kind.identifier_name() {
            let import_options = value == IMPORT_OPTIONS_KEY
                && self
                    .open
                    .iter()
                    .rev()
                    .take(3)
                    .filter_map(|&idx| node_at(&self.arena, NodeIndex(idx.0)).map(|node| node.kind))
                    .eq([
                        Kind::Node(Node::Property),
                        Kind::Node(Node::ObjectExpression),
                        Kind::Node(Node::TSImportType),
                    ]);
            let range = push_decoded(&mut self.arena, NameText::from(value.as_str()));
            self.decoded.push(OxcDecoded {
                span: kind.span(),
                range,
                token_kind: if import_options {
                    Token::Keyword
                } else {
                    Token::Identifier
                },
            });
        }
        if let Some(value) = kind.as_private_identifier() {
            let range = push_decoded(&mut self.arena, NameText::from(value.name.as_str()));
            self.decoded.push(OxcDecoded {
                span: value.span,
                range,
                token_kind: Token::PrivateIdentifier,
            });
        }
        if let AstKind::TemplateLiteral(template) = kind
            && template.expressions.is_empty()
            && !self.open.last().is_some_and(|&idx| {
                node_at(&self.arena, NodeIndex(idx.0))
                    .is_some_and(|node| node.kind == Kind::Node(Node::TaggedTemplateExpression))
            })
            && let [quasi] = template.quasis.as_slice()
            && let Some(cooked) = &quasi.value.cooked
        {
            let range = push_decoded(&mut self.arena, NameText::from(cooked.as_str()));
            self.decoded.push(OxcDecoded {
                span: template.span,
                range,
                token_kind: Token::Template,
            });
        }
        if let AstKind::StringLiteral(literal) = kind {
            let range = push_decoded(&mut self.arena, NameText::from(literal.value.as_str()));
            self.decoded.push(OxcDecoded {
                span: literal.span,
                range,
                token_kind: Token::String,
            });
        }
        constructed(self, kind);
        let carries = carried(self, kind);
        let first_prop = node_properties(&mut self.arena, self.scoping.as_ref(), kind);
        let sem_node_id = if self.flow == FlowWant::Needed {
            SemanticNodeIndex(u32::try_from(kind.node_id().index()).unwrap_or(NO_INDEX))
        } else {
            SemanticNodeIndex(NO_INDEX)
        };
        let index = alloc_node(
            &mut self.arena,
            self.flow,
            node_kind(kind).map_or(Kind::Extra(Extra::Error), Kind::Node),
            kind.span(),
            first_prop,
            sem_node_id,
        );
        if let Carries::Pattern(carrier) = carries {
            self.arena.carrier_nodes.push(CarrierNode {
                node: index,
                carrier,
            });
        }
        self.open.push(SiblingHandle(index.0));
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
            |arena, _flow, piece| {
                for word in words {
                    append_child(arena, piece, node_handle(word));
                }
            },
        );
    }
    fn visit_new_target(&mut self, it: &NewTarget) {
        let words = meta_words(self, it.span, NEW_TARGET.map(NameText::from));
        normalized(
            self,
            |projection| walk::walk_new_target(projection, it),
            |arena, _flow, piece| {
                for word in words {
                    append_child(arena, piece, node_handle(word));
                }
            },
        );
    }
    fn visit_ts_global_declaration(&mut self, it: &TSGlobalDeclaration<'a>) {
        normalized(
            self,
            |projection| walk::walk_ts_global_declaration(projection, it),
            |arena, flow, piece| {
                let global = alloc_node(
                    arena,
                    flow,
                    Kind::Node(Node::Identifier),
                    it.global_span,
                    PropIndex(NO_INDEX),
                    SemanticNodeIndex(NO_INDEX),
                );
                append_child(arena, piece, node_handle(global));
            },
        );
    }
    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        normalized(
            self,
            |projection| walk::walk_variable_declarator(projection, it),
            |arena, _flow, piece| annotate(arena, piece),
        );
    }
    fn visit_formal_parameter(&mut self, it: &FormalParameter<'a>) {
        normalized(
            self,
            |projection| walk::walk_formal_parameter(projection, it),
            |arena, flow, piece| parameter(arena, flow, piece, it),
        );
    }
    fn visit_formal_parameter_rest(&mut self, it: &FormalParameterRest<'a>) {
        normalized(
            self,
            |projection| walk::walk_formal_parameter_rest(projection, it),
            |arena, _flow, piece| {
                annotate(arena, piece);
                if let Some(node) = node_at_mut(arena, piece) {
                    node.kind = Kind::Extra(Extra::Error);
                }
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
            .is_some_and(|depth| self.open.len() == depth.0 + 1_usize)
        {
            return;
        }
        if let Some(piece) = self.open.pop() {
            attach(self, NodeIndex(piece.0));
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

/// Creates a pre-sized projection stack backed by flat owned vectors, reused scratch handles, and optional `scoping`.
fn visitor_stack<'buf>(
    scoping: Option<oxc_semantic::Scoping>,
    flow: FlowWant,
    patterns: PatternWant,
    capacity: ArenaCapacity,
    scratch: &'buf mut ScratchHandles<'_>,
) -> VisitorStack<'buf> {
    let token_count = usize::from(capacity.tokens);
    let source_bytes = usize::from(capacity.source_bytes);
    let node_cap = token_count
        .saturating_add(token_count / 2_usize)
        .saturating_add(16_usize);
    let prop_cap = if scoping.is_some() {
        token_count
    } else {
        4_usize
    };
    let node_id_cap = if flow == FlowWant::Needed {
        node_cap
    } else {
        0_usize
    };
    VisitorStack {
        arena: FlatArena {
            nodes: Vec::with_capacity(node_cap),
            leaves: Vec::new(),
            properties: Vec::with_capacity(prop_cap),
            text_pool: TextPool(String::with_capacity(source_bytes)),
            decoded_ranges: Vec::with_capacity(token_count),
            node_ids: Vec::with_capacity(node_id_cap),
            carriers: Vec::new(),
            carrier_nodes: Vec::new(),
        },
        open: scratch.open,
        root: None,
        decoded: Vec::with_capacity(token_count),
        deferred: None,
        scoping,
        pending: Vec::new(),
        sort_scratch: scratch.sibling,
        flow,
        patterns,
    }
}

/// Collects lexed tokens, hashbang, and comments from `parsed` into sorted `RawLeaf` entries.
fn collect_raw_leaves(
    parsed: &ParserReturn<'_>,
    decoded: &[OxcDecoded],
    out: &mut NumberedWriter<'_, '_, '_>,
) -> Vec<RawLeaf> {
    let mut leaves = Vec::with_capacity(
        parsed.tokens.len()
            + parsed.program.comments.len()
            + usize::from(parsed.program.hashbang.is_some()),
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
            let mut raw = RawLeaf {
                kind: mapped,
                span,
                decoded: DecodedIndex(NO_INDEX),
            };
            let found = match decoded.binary_search_by_key(&(span.start, span.end), |entry| {
                (entry.span.start, entry.span.end)
            }) {
                Ok(index) => decoded.get(index),
                Err(_) => None,
            };
            if let Some(entry) = found {
                raw.kind = Kind::Token(entry.token_kind);
                raw.decoded = entry.range;
            }
            leaves.push(raw);
        }
    }
    if let Some(hashbang) = &parsed.program.hashbang {
        leaves.push(RawLeaf {
            kind: Kind::Extra(Extra::Hashbang),
            span: hashbang.span,
            decoded: DecodedIndex(NO_INDEX),
        });
    }
    for comment in &parsed.program.comments {
        leaves.push(RawLeaf {
            kind: Kind::Token(if comment.is_line() {
                Token::Line
            } else {
                Token::Block
            }),
            span: comment.span,
            decoded: DecodedIndex(NO_INDEX),
        });
    }
    leaves.sort_unstable_by_key(|leaf| leaf.span.start);
    leaves
}

/// Collects tokens, hashbang, and comments from `parsed` and inserts them with inter-token gaps into `arena`.
fn attach_leaves(
    parsed: &ParserReturn<'_>,
    decoded: &[OxcDecoded],
    source: NameText<'_>,
    length: Offset,
    root: NodeIndex,
    arena: &mut FlatArena,
    out: &mut NumberedWriter<'_, '_, '_>,
) {
    let leaves = collect_raw_leaves(parsed, decoded, out);
    let cursors = out.sibling_scratch();
    cursors.clear();
    cursors.extend(
        arena
            .nodes
            .iter()
            .map(|node| SiblingHandle(node.first_child.0)),
    );
    arena.leaves.reserve(leaves.len().saturating_mul(2_usize));
    let mut end = 0_u32;
    for token in leaves {
        if token.span.start > end {
            gap(
                arena,
                cursors,
                root,
                source,
                Offset::from(end),
                Offset::from(token.span.start),
            );
        }
        end = token.span.end;
        insert_leaf(arena, cursors, root, token);
    }
    let readable = u32::try_from(<&str>::from(source).len()).unwrap_or(u32::MAX);
    if end < readable {
        gap(
            arena,
            cursors,
            root,
            source,
            Offset::from(end),
            Offset::from(readable),
        );
    }
    let length_bytes = u32::from(length);
    if readable < length_bytes {
        insert_leaf(
            arena,
            cursors,
            root,
            RawLeaf {
                kind: Kind::Extra(Extra::Error),
                span: Span::new(readable, length_bytes),
                decoded: DecodedIndex(NO_INDEX),
            },
        );
    }
    if cursors.capacity() > SCRATCH_RETAIN_LIMIT {
        *cursors = Vec::new();
    } else {
        cursors.clear();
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
            .map_or(Span::new(0_u32, readable_bytes), |label| {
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

/// Parses `source` into an owned `BuiltProjection`, dropping Oxc parser and semantic memory before returning.
fn build_flat_arena(
    source: NameText<'_>,
    dialect: Dialect,
    length: Offset,
    out: &mut NumberedWriter<'_, '_, '_>,
) -> BuiltProjection {
    let source_str = <&str>::from(source);
    let source_type = source_type_of(dialect);
    let readable = Offset::from(u32::try_from(source_str.len()).unwrap_or(u32::MAX));
    let flow_want = out.needs_flow();
    let pattern_want = out.needs_patterns();
    let semantic_want = out.needs_semantics();

    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source_str, source_type)
        .with_options(ParseOptions {
            preserve_parens: false,
            ..ParseOptions::default()
        })
        .with_config(TokensParserConfig)
        .parse();

    let needs_flow = flow_want == FlowWant::Needed;
    let (scoping, flow) = {
        let semantic = oxc_semantic::SemanticBuilder::new()
            .with_check_syntax_error(true)
            .with_build_nodes(needs_flow)
            .with_cfg(needs_flow)
            .build(&parsed.program);
        let flow = needs_flow.then(|| {
            let mut draft = FlowDraft::default();
            drafted_flow(&semantic.semantic, &mut draft);
            DraftedFlow {
                draft,
                positions: NodePositions(vec![
                    WrittenNodePosition(NO_INDEX);
                    semantic.semantic.nodes().len()
                ]),
            }
        });
        report_diagnostics(&parsed, &semantic, readable, length, out);
        let scoping =
            (semantic_want == SemanticWant::Needed).then(|| semantic.semantic.into_scoping());
        (scoping, flow)
    };

    let (mut arena, mut decoded, root) = {
        let mut scratch = out.scratch_handles();
        let mut projection = visitor_stack(
            scoping,
            flow_want,
            pattern_want,
            ArenaCapacity {
                tokens: Count::from(parsed.tokens.len()),
                source_bytes: Count::from(source_str.len()),
            },
            &mut scratch,
        );
        projection.visit_program(&parsed.program);
        // Drop `scoping` before leaf attachment so semantic tables do not coexist with leaves.
        drop(projection.scoping.take());
        let root = projection.root.unwrap_or(NodeIndex(0_u32));
        (projection.arena, projection.decoded, root)
    };
    decoded.sort_unstable_by_key(|entry| (entry.span.start, entry.span.end));
    let root_prop_head = node_at(&arena, root).map_or(PropIndex(NO_INDEX), |node| node.first_prop);
    let flag_prop = push_prop(
        &mut arena,
        root_prop_head,
        TYPESCRIPT_SYNTAX_FLAG,
        PropValue::Static(NameText::from(if source_type.is_typescript() {
            RAISED_FLAG
        } else {
            LOWERED_FLAG
        })),
    );
    if let Some(root_node) = node_at_mut(&mut arena, root) {
        root_node.span = Span::new(0_u32, u32::from(length));
        root_node.first_prop = flag_prop;
    }
    attach_leaves(&parsed, &decoded, source, length, root, &mut arena, out);
    BuiltProjection { arena, root, flow }
}

/// Reads the text with Oxc into a compact flat arena, drops parser/semantic state, and writes the numbered tree.
fn project(text: SyntaxSource<'_>, dialect: Dialect, out: &mut NumberedWriter<'_, '_, '_>) {
    let source = TreesService.readable_text(ByteSlice::from(text.0)).0;
    let length = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
    let pattern_want = out.needs_patterns();
    let BuiltProjection {
        mut arena,
        root,
        mut flow,
    } = build_flat_arena(source, dialect, length, out);

    let positions = flow
        .as_mut()
        .map_or(&mut [][..], |drafted| drafted.positions.0.as_mut_slice());
    out.tree(&mut arena, root, positions, source);
    if let Some(drafted) = flow {
        out.flow(&drafted.draft, &drafted.positions);
    }
    let FlatArena {
        carriers,
        text_pool,
        ..
    } = arena;
    if pattern_want == PatternWant::Needed && !carriers.is_empty() {
        let pattern_allocator = Allocator::default();
        out.patterns(&pattern_allocator, source, &carriers, &text_pool);
    }
}
