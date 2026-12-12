//! Read TypeScript with Oxc: syntax-only `FileTree` projection during `walk()`, plus independent
//! lazy `oxc_semantic` binding, CFG, and regex-pattern passes invoked only on demand.

use super::arena::service::{
    alloc_node, append_child, clear_and_shrink_arena_scratch, clear_and_shrink_leaf_scratch,
    clear_and_shrink_sorted_idents, node_at, node_at_mut, node_handle, push_decoded, push_prop,
    return_allocator, take_allocator,
};
use super::constants::{
    IMPORT_META, IMPORT_OPTIONS_KEY, NEW_TARGET, NO_INDEX, NOT_UTF8, SCRATCH_RETAIN_LIMIT,
    TYPESCRIPT_SOURCE_WORD_COLUMNS,
};
use super::flow::service::OxcGraphCollection as _;
use super::flow::service::{draft_flow_nodes, finalize_flow_positions};
use super::patterns::service::PatternCollection as _;
use super::projection::service::{
    annotate, attach, expression_body, gap, insert_leaf, jsx_names, meta_words, node_properties,
    normalized, parameter,
};
use super::schemas::{node_kind, parse_options, source_type_of, token_kind};
use super::semantics::service::SemanticAnalysis as _;
use super::semantics::service::{draft_semantics_from_nodes, populate_semantics_from_return};
use super::types::{
    ArenaCapacity, CollectDecoded, DecodedIndex, FlatArena, NodeIndex, OxcDecoded, OxcPasses,
    OxcWalkScratch, PropIndex, PropValue, RawLeaf, ScratchHandles, SemanticNodeIndex, TrackNodes,
    VisitorStack,
};
use super::writer::service::NumberedWriter;
use super::writer::service::TreeProjection as _;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{FlowFacts, PatternFacts, SemanticFacts, TokenSpellings};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{LOWERED_FLAG, RAISED_FLAG, TYPESCRIPT_SYNTAX_FLAG};
use crate::domain::syntax::types::{Dialect, Kind};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{
    FlowInput, FlowScope, SiblingHandle, SyntaxSource, WalkBuffers,
};
use oxc_ast::{
    AstKind,
    ast::{
        ArrowFunctionExpression, FormalParameter, FormalParameterRest, ImportMeta, JSXAttribute,
        JSXClosingElement, JSXMemberExpression, JSXNamespacedName, JSXOpeningElement, NewTarget,
        TSGlobalDeclaration, VariableDeclarator,
    },
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::{Parser, ParserReturn, config::TokensParserConfig};
use oxc_span::{GetSpan as _, Span};
use ryo_language::{
    ByteSlice, Count, FileTree, FileTreeWriter, IdentifierTest, NameText, Offset, SourceWords,
    SyntaxAcceptance, Trees as _, TreesService, WalkError, WordForm,
};

/// The Oxc syntax adapter.
#[derive(Debug)]
pub(crate) struct SyntaxOxcParserAdapter<I> {
    /// File-level passes sharing the adapter instrument kit.
    passes: OxcPasses<I>,
}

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
        if self.collect_decoded == CollectDecoded::Yes {
            collect_decoded_for_node(self, kind);
        }
        let first_prop = if self.collect_decoded == CollectDecoded::Yes {
            node_properties(self.arena, kind)
        } else {
            PropIndex(NO_INDEX)
        };
        let sem_node_id = if self.track_nodes == TrackNodes::Yes {
            SemanticNodeIndex(u32::try_from(kind.node_id().index()).unwrap_or(NO_INDEX))
        } else {
            SemanticNodeIndex(NO_INDEX)
        };
        let index = alloc_node(
            self.arena,
            self.track_nodes,
            node_kind(kind).map_or(Kind::Extra(Extra::Error), Kind::Node),
            kind.span(),
            first_prop,
            sem_node_id,
        );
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
            |arena, _track_nodes, piece| {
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
            |arena, _track_nodes, piece| {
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
            |arena, track_nodes, piece| {
                let global = alloc_node(
                    arena,
                    track_nodes,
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
            |arena, _track_nodes, piece| annotate(arena, piece),
        );
    }
    fn visit_formal_parameter(&mut self, it: &FormalParameter<'a>) {
        normalized(
            self,
            |projection| walk::walk_formal_parameter(projection, it),
            |arena, track_nodes, piece| parameter(arena, track_nodes, piece, it),
        );
    }
    fn visit_formal_parameter_rest(&mut self, it: &FormalParameterRest<'a>) {
        normalized(
            self,
            |projection| walk::walk_formal_parameter_rest(projection, it),
            |arena, _track_nodes, piece| {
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

/// Records parser-decoded spellings for identifiers, private identifiers, templates, and strings.
fn collect_decoded_for_node(stack: &mut VisitorStack<'_>, kind: AstKind<'_>) {
    if let Some(value) = kind.identifier_name() {
        let import_options = value == IMPORT_OPTIONS_KEY
            && stack
                .open
                .iter()
                .rev()
                .take(3)
                .filter_map(|&idx| node_at(stack.arena, NodeIndex(idx.0)).map(|node| node.kind))
                .eq([
                    Kind::Node(Node::Property),
                    Kind::Node(Node::ObjectExpression),
                    Kind::Node(Node::TSImportType),
                ]);
        let range = push_decoded(stack.arena, NameText::from(value.as_str()));
        stack.decoded.push(OxcDecoded {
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
        let range = push_decoded(stack.arena, NameText::from(value.name.as_str()));
        stack.decoded.push(OxcDecoded {
            span: value.span,
            range,
            token_kind: Token::PrivateIdentifier,
        });
    }
    if let AstKind::TemplateLiteral(template) = kind
        && template.expressions.is_empty()
        && !stack.open.last().is_some_and(|&idx| {
            node_at(stack.arena, NodeIndex(idx.0))
                .is_some_and(|node| node.kind == Kind::Node(Node::TaggedTemplateExpression))
        })
        && let [quasi] = template.quasis.as_slice()
        && let Some(cooked) = &quasi.value.cooked
    {
        let range = push_decoded(stack.arena, NameText::from(cooked.as_str()));
        stack.decoded.push(OxcDecoded {
            span: template.span,
            range,
            token_kind: Token::Template,
        });
    }
    if let AstKind::StringLiteral(literal) = kind {
        let range = push_decoded(stack.arena, NameText::from(literal.value.as_str()));
        stack.decoded.push(OxcDecoded {
            span: literal.span,
            range,
            token_kind: Token::String,
        });
    }
}

impl<I: ryo_language::Instruments> SyntaxPort for SyntaxOxcParserAdapter<I> {
    type Scratch = OxcWalkScratch;

    fn read(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        builder: &mut FileTreeWriter<'_>,
        buffers: &mut WalkBuffers,
        scratch: &mut Self::Scratch,
    ) -> Result<(), WalkError> {
        let mark = self
            .passes
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxOxcParserAdapter.read)
            )));
        let mut out = NumberedWriter::new(builder, buffers);
        self.project(text, dialect, &mut out, scratch);
        self.passes.instruments.leave(mark, &[]);
        Ok(())
    }

    fn read_semantics(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        tree: &FileTree,
        scratch: &mut Self::Scratch,
        out: &mut SemanticFacts,
    ) {
        self.passes
            .semantic_facts(text, dialect, tree, scratch, out);
    }

    fn read_flow(
        &self,
        input: FlowInput<'_>,
        tree: &FileTree,
        scratch: &mut Self::Scratch,
        out: &mut FlowFacts,
        semantics_out: Option<&mut SemanticFacts>,
    ) {
        let mark = self
            .passes
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxOxcParserAdapter.read_flow)
            )));
        self.collect_flow(input, tree, scratch, out, semantics_out);
        self.passes.instruments.leave(mark, &[]);
    }

    fn read_patterns(
        &self,
        text: SyntaxSource<'_>,
        tree: &FileTree,
        decoded: &TokenSpellings,
        semantics: Option<&SemanticFacts>,
        out: &mut PatternFacts,
    ) {
        self.passes
            .pattern_facts(ByteSlice::from(text.0), tree, decoded, semantics, out);
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Declared {
            identifier: &TypeScriptIdentifierTest,
            columns: TYPESCRIPT_SOURCE_WORD_COLUMNS,
        }
    }
}

/// Creates a projection stack backed by reused `arena`/`decoded` storage and scratch handles.
fn visitor_stack<'buf>(
    track_nodes: TrackNodes,
    collect_decoded: CollectDecoded,
    capacity: ArenaCapacity,
    arena: &'buf mut FlatArena,
    decoded: &'buf mut Vec<OxcDecoded>,
    scratch: &'buf mut ScratchHandles<'_>,
) -> VisitorStack<'buf> {
    let node_cap = usize::from(capacity.nodes);
    let token_count = usize::from(capacity.tokens);
    let source_bytes = usize::from(capacity.source_bytes);
    arena.nodes.clear();
    if arena.nodes.capacity() < node_cap {
        arena.nodes.reserve(node_cap);
    }
    arena.leaves.clear();
    arena.properties.clear();
    if collect_decoded == CollectDecoded::Yes && arena.properties.capacity() < 4_usize {
        arena.properties.reserve(4_usize);
    }
    arena.text_pool.0.clear();
    if collect_decoded == CollectDecoded::Yes && arena.text_pool.0.capacity() < source_bytes {
        arena.text_pool.0.reserve(source_bytes);
    }
    arena.decoded_ranges.clear();
    if collect_decoded == CollectDecoded::Yes && arena.decoded_ranges.capacity() < token_count {
        arena.decoded_ranges.reserve(token_count);
    }
    arena.node_ids.clear();
    if track_nodes == TrackNodes::Yes && arena.node_ids.capacity() < node_cap {
        arena.node_ids.reserve(node_cap);
    }
    decoded.clear();
    if collect_decoded == CollectDecoded::Yes && decoded.capacity() < token_count {
        decoded.reserve(token_count);
    }
    VisitorStack {
        arena,
        open: scratch.open,
        root: None,
        decoded,
        deferred: None,
        sort_scratch: scratch.sibling,
        track_nodes,
        collect_decoded,
    }
}

/// Collects lexed tokens, hashbang, and comments from `parsed` into sorted `RawLeaf` entries.
fn collect_raw_leaves(
    parsed: &ParserReturn<'_>,
    decoded: &[OxcDecoded],
    out: &mut NumberedWriter<'_, '_, '_>,
    leaves: &mut Vec<RawLeaf>,
) {
    leaves.clear();
    let needed = parsed.tokens.len()
        + parsed.program.comments.len()
        + usize::from(parsed.program.hashbang.is_some());
    if leaves.capacity() < needed {
        leaves.reserve(needed);
    }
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
}

/// Collects tokens, hashbang, and comments from `parsed` and inserts them with inter-token gaps into `arena`.
fn attach_leaves(
    parsed: &ParserReturn<'_>,
    source: NameText<'_>,
    length: Offset,
    root: NodeIndex,
    scratch: &mut OxcWalkScratch,
    out: &mut NumberedWriter<'_, '_, '_>,
) {
    collect_raw_leaves(parsed, &scratch.decoded, out, &mut scratch.raw_leaves);
    let arena = &mut scratch.arena;
    let cursors = out.sibling_scratch();
    cursors.clear();
    cursors.extend(
        arena
            .nodes
            .iter()
            .map(|node| SiblingHandle(node.first_child.0)),
    );
    let needed_leaves = scratch.raw_leaves.len().saturating_mul(2_usize);
    if arena.leaves.capacity() < needed_leaves {
        arena.leaves.reserve(needed_leaves);
    }
    let mut end = 0_u32;
    for &token in &scratch.raw_leaves {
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

/// Reports syntax acceptance and all parser and non-UTF-8 diagnostics onto `out`.
fn report_parser_diagnostics(
    parsed: &ParserReturn<'_>,
    readable: Offset,
    length: Offset,
    out: &mut NumberedWriter<'_, '_, '_>,
) {
    let readable_bytes = u32::from(readable);
    out.accept(if parsed.diagnostics.is_empty() && readable == length {
        SyntaxAcceptance::Accepted
    } else {
        SyntaxAcceptance::Rejected
    });
    for diagnostic in &parsed.diagnostics {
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

/// Projects an already-parsed Oxc `ParserReturn` into reused `scratch.arena` and attaches leaves.
fn project_program(
    parsed: &ParserReturn<'_>,
    source: NameText<'_>,
    source_type: oxc_span::SourceType,
    length: Offset,
    out: &mut NumberedWriter<'_, '_, '_>,
    scratch: &mut OxcWalkScratch,
) -> NodeIndex {
    let source_str = <&str>::from(source);
    let root = {
        let mut handles = out.scratch_handles();
        let token_count = parsed.tokens.len();
        let node_cap = token_count
            .saturating_add(token_count / 2_usize)
            .saturating_add(16_usize);
        let mut projection = visitor_stack(
            TrackNodes::No,
            CollectDecoded::Yes,
            ArenaCapacity {
                nodes: Count::from(node_cap),
                tokens: Count::from(token_count),
                source_bytes: Count::from(source_str.len()),
            },
            &mut scratch.arena,
            &mut scratch.decoded,
            &mut handles,
        );
        projection.visit_program(&parsed.program);
        projection.root.unwrap_or(NodeIndex(0_u32))
    };
    scratch
        .decoded
        .sort_unstable_by_key(|entry| (entry.span.start, entry.span.end));
    let root_prop_head =
        node_at(&scratch.arena, root).map_or(PropIndex(NO_INDEX), |node| node.first_prop);
    let flag_prop = push_prop(
        &mut scratch.arena,
        root_prop_head,
        TYPESCRIPT_SYNTAX_FLAG,
        PropValue::Static(NameText::from(if source_type.is_typescript() {
            RAISED_FLAG
        } else {
            LOWERED_FLAG
        })),
    );
    if let Some(root_node) = node_at_mut(&mut scratch.arena, root) {
        root_node.span = Span::new(0_u32, u32::from(length));
        root_node.first_prop = flag_prop;
    }
    attach_leaves(parsed, source, length, root, scratch, out);
    root
}

/// Projects `program` into `scratch.arena` with `TrackNodes::Yes` to record semantic `NodeId`s.
fn project_flow_root(
    program: &oxc_ast::ast::Program<'_>,
    node_count: Count,
    scratch: &mut OxcWalkScratch,
) -> NodeIndex {
    scratch.flow_open.clear();
    scratch.flow_sibling.clear();
    let mut handles = ScratchHandles {
        open: &mut scratch.flow_open,
        sibling: &mut scratch.flow_sibling,
    };
    let mut projection = visitor_stack(
        TrackNodes::Yes,
        CollectDecoded::No,
        ArenaCapacity {
            nodes: Count::from(usize::from(node_count).saturating_add(16_usize)),
            tokens: Count::from(0_usize),
            source_bytes: Count::from(0_usize),
        },
        &mut scratch.arena,
        &mut scratch.decoded,
        &mut handles,
    );
    projection.visit_program(program);
    projection.root.unwrap_or(NodeIndex(0_u32))
}

impl<I: ryo_language::Instruments> SyntaxOxcParserAdapter<I> {
    /// Bind all Oxc passes to the kit supplied by the composition root.
    pub(crate) const fn new(instruments: I) -> Self {
        Self {
            passes: OxcPasses { instruments },
        }
    }

    /// Reads TypeScript text into reused `scratch`, drops parser memory before writing `FileTreeWriter`,
    /// and shrinks oversized scratch allocations back to soft caps before returning.
    fn project(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        out: &mut NumberedWriter<'_, '_, '_>,
        scratch: &mut OxcWalkScratch,
    ) {
        let source = TreesService.readable_text(ByteSlice::from(text.0)).0;
        let source_str = <&str>::from(source);
        let source_type = source_type_of(dialect);
        let readable = Offset::from(u32::try_from(source_str.len()).unwrap_or(u32::MAX));
        let length = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
        let root = {
            let allocator = take_allocator(scratch);
            let parsed = Parser::new(&allocator, source_str, source_type)
                .with_options(parse_options())
                .with_config(TokensParserConfig)
                .parse();
            report_parser_diagnostics(&parsed, readable, length, out);
            let root = project_program(&parsed, source, source_type, length, out, scratch);
            drop(parsed);
            return_allocator(scratch, allocator);
            root
        };
        clear_and_shrink_leaf_scratch(scratch);
        self.passes.write_tree(out, &scratch.arena, root, source);
        clear_and_shrink_arena_scratch(scratch);
    }

    /// Lazily computes `oxc_semantic` CFG facts at `input.scope` (`GraphOnly` skips the second `FlatArena`).
    fn collect_flow(
        &self,
        input: FlowInput<'_>,
        tree: &FileTree,
        scratch: &mut OxcWalkScratch,
        out: &mut FlowFacts,
        semantics_out: Option<&mut SemanticFacts>,
    ) {
        let readable = TreesService.readable_text(ByteSlice::from(input.text.0)).0;
        let allocator = take_allocator(scratch);
        let parsed = Parser::new(
            &allocator,
            <&str>::from(readable),
            source_type_of(input.dialect),
        )
        .with_options(parse_options())
        .parse();
        let semantic = oxc_semantic::SemanticBuilder::new()
            .with_check_syntax_error(semantics_out.is_some())
            .with_build_nodes(true)
            .with_cfg(true)
            .build(&parsed.program);
        match input.scope {
            FlowScope::GraphOnly => {
                self.passes.project_graph(&semantic.semantic, out);
                let populated_semantics = if let Some(sem_out) = semantics_out {
                    populate_semantics_from_return(
                        readable,
                        &parsed.program,
                        &semantic,
                        tree,
                        &mut scratch.sorted_idents,
                        sem_out,
                    );
                    true
                } else {
                    false
                };
                drop(semantic);
                drop(parsed);
                return_allocator(scratch, allocator);
                if populated_semantics {
                    clear_and_shrink_sorted_idents(scratch);
                }
                return;
            }
            FlowScope::Full => self.passes.project_graph(&semantic.semantic, out),
            FlowScope::NodesOnly => {}
        }
        out.steps.clear();
        out.members.clear();
        scratch.flow_draft.cfg_steps.clear();
        scratch.flow_draft.node_blocks.clear();
        scratch.flow_draft.references.clear();
        scratch.flow_draft.redeclarations.clear();
        let mut semantics_target = semantics_out;
        if let Some(sem_out) = semantics_target.as_deref_mut() {
            draft_semantics_from_nodes(readable, &semantic, &mut scratch.flow_draft, sem_out);
        }
        draft_flow_nodes(&semantic.semantic, &mut scratch.flow_draft);
        let node_count = Count::from(semantic.semantic.nodes().len());
        drop(semantic);
        let root = project_flow_root(&parsed.program, node_count, scratch);
        drop(parsed);
        return_allocator(scratch, allocator);
        finalize_flow_positions(
            input,
            tree,
            root,
            node_count,
            scratch,
            out,
            semantics_target,
        );
    }
}
