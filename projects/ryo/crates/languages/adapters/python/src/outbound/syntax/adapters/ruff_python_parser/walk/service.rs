//! Walk native source into the engine's node table: parse it, run the walker over its tree, report what the library and the
//! language said of the file, and lend the walked tree while the parse lives.
use super::super::annotation::service::AnnotationCheck as _;
use super::super::constants::{
    INVALID_UTF8, NOT_UTF8, PARSER_ERROR, RETAINED_WALK_NODE_CAP, UNSUPPORTED_SYNTAX,
};
use super::super::declaration::service::DeclarationCheck as _;
use super::super::embedded::service::{EmbeddedWriter as _, finish_embedded};
use super::super::future::service::FutureImportsCheck as _;
use super::super::lexical::service::LexicalRecovery as _;
use super::super::lexical::service::{offset, readable};
use super::super::options::service::{ModuleOptions as _, options};
use super::super::scopes::service::ModuleScope as _;
use super::super::types::{
    ByteIndex, Depth, EmbeddedDone, FutureAnnotations, FutureDirectives, Readable, TokenIndex,
    Walker,
};
use super::super::writer::service::ModuleWriter as _;
use crate::domain::model::types::BindingAnnotationTiming;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use crate::domain::node::types::{
    StringSite, WalkBuffers, Walked, WalkedAst, WalkedTree, Wholeness,
};
use crate::outbound::syntax::types::{PythonSourceKind, SyntaxSource};
use ruff_python_ast::{Mod, ModExpression};
use ruff_python_parser::parse_unchecked;
use ruff_text_size::TextRange;
use ryo_language::{
    ByteSlice, Count, DiagnosticMetadata, DiagnosticPhase, FieldRequest, FileTreeWriter, NameText,
    Offset, Position, SyntaxAcceptance, SyntaxCompleteness, TreeImpact, TreeWrite as _,
};
use std::borrow::Cow;

/// One thing said of the file, recorded in the table.
fn report(
    builder: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
    metadata: DiagnosticMetadata,
    said: NameText<'_>,
    at: TextRange,
) {
    builder.diagnose_with_metadata(
        Offset::from(at.start().to_u32()),
        Offset::from(at.end().to_u32()),
        said,
        metadata,
    );
}

/// Reports each interval of bytes that is not UTF-8, where the parser received replacement text; answers how many there are.
fn report_invalid_utf8(
    builder: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
    source: ByteSlice<'_>,
) -> Count {
    let mut at = 0_usize;
    let mut found = 0_usize;
    for chunk in <&[u8]>::from(source).utf8_chunks() {
        at += chunk.valid().len();
        let bad = chunk.invalid().len();
        if bad > 0 {
            found = found.saturating_add(1_usize);
            builder.diagnose_with_metadata(
                offset(ByteIndex(at)),
                offset(ByteIndex(at + bad)),
                NameText::from(NOT_UTF8),
                DiagnosticMetadata {
                    phase: DiagnosticPhase::Parse,
                    impact: TreeImpact::Incomplete,
                    code: INVALID_UTF8,
                },
            );
        }
        at += bad;
    }
    Count::from(found)
}

/// The impact of a refusal of the parser's: the tokens are whole when the lexer read every one.
const fn parse_impact(lexical: SyntaxCompleteness) -> TreeImpact {
    match lexical {
        SyntaxCompleteness::Complete => TreeImpact::LexicallyComplete,
        SyntaxCompleteness::Incomplete => TreeImpact::Incomplete,
    }
}

/// Immutable per-file inputs passed into `visit_parsed`.
pub(crate) struct WalkInput<'a> {
    /// Raw source bytes.
    pub(crate) text: SyntaxSource<'a>,
    /// Python vs stub source kind.
    pub(crate) source_kind: PythonSourceKind,
    /// Whether the caller requested grammar field codes on emitted tree elements.
    pub(crate) emit_fields: FieldRequest,
}

/// Flattens reverse-ordered embedded rounds into segment write order without extra allocation in
/// the common 0-round and 1-round cases.
fn flatten_embedded_rounds(mut rounds: Vec<Vec<ModExpression>>) -> Vec<ModExpression> {
    if rounds.len() <= 1 {
        return rounds.pop().unwrap_or_default();
    }
    let total = rounds.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(total);
    for round in rounds.into_iter().rev() {
        out.extend(round);
    }
    out
}

/// Result of walking the top-level module into `builder` before dropping `Parsed<Mod>`'s tokens.
struct ModuleWalkDone {
    /// Parent position per module syntax node.
    parents: Vec<Position>,
    /// Subtree end position per module syntax node.
    ends: Vec<Position>,
    /// String literal sites discovered in the module.
    strings: Vec<StringSite>,
    /// Imported alias positions discovered in the module.
    imports: Vec<Position>,
    /// Embedded segment buffer carried through from `WalkBuffers`.
    segments: Vec<crate::domain::model_lexical::types::EmbeddedSite>,
    /// Open node end offsets carried through from `WalkBuffers`.
    open_ends: Vec<Offset>,
    /// Host position scratch buffer carried through from `WalkBuffers`.
    hosts: Vec<Position>,
    /// Whether the module postpones annotation evaluation.
    annotations: BindingAnnotationTiming,
    /// Whether declarations without values bind names.
    declarations: crate::domain::model::types::AnnotatedDeclarations,
    /// Syntax and lexical completeness of the module.
    completeness: Wholeness,
}

/// Clears `buf` and retains its allocation only if capacity stays within `RETAINED_WALK_NODE_CAP`.
fn return_bounded<T>(mut buf: Vec<T>) -> Vec<T> {
    if buf.capacity() > RETAINED_WALK_NODE_CAP {
        Vec::new()
    } else {
        buf.clear();
        buf
    }
}

/// Walker and carried scratch buffers returned from `module_walker`.
struct ModuleWalkSetup<'b, 'w, 't, I> {
    /// Configured AST walker for the module.
    walker: Walker<'b, 'w, 't, I>,
    /// Reusable embedded-site scratch buffer.
    segments: Vec<crate::domain::model_lexical::types::EmbeddedSite>,
    /// Reusable host-position scratch buffer.
    hosts: Vec<Position>,
}

/// Scratch vectors carried from one round of nested string annotations to the next.
struct StringBuffers<'p> {
    /// Unclosed nodes while the segment is written.
    open_ends: Vec<Offset>,
    /// Positions selected by the language for this round.
    hosts: Vec<Position>,
    /// Borrowed source texts used by nested segments.
    texts: Vec<NameText<'p>>,
}

impl<I: ryo_language::Instruments> super::super::types::RuffPasses<I> {
    /// Builds a `Walker` for the top-level module of `parsed`, reusing the capacities in `buffers`.
    fn module_walker<'b, 'w, 't>(
        &'b self,
        builder: &'b mut FileTreeWriter<'w, I>,
        parsed: &'t ruff_python_parser::Parsed<Mod>,
        input: &WalkInput<'_>,
        future_annotations: FutureAnnotations,
        mut buffers: WalkBuffers,
    ) -> ModuleWalkSetup<'b, 'w, 't, I> {
        buffers.parents.clear();
        buffers.ends.clear();
        buffers.strings.clear();
        buffers.imports.clear();
        buffers.segments.clear();
        buffers.open_ends.clear();
        buffers.hosts.clear();
        let fields_capacity = if input.emit_fields == FieldRequest::Wanted {
            64_usize
        } else {
            0_usize
        };
        let walker = Walker {
            node_fields: crate::domain::node_fields::service::NodeFieldsService::new(
                &self.instruments,
            ),
            builder,
            tokens: parsed.tokens(),
            next: TokenIndex(0),
            written: Offset::from(0),
            ends: buffers.open_ends,
            strings: Vec::new(),
            parsed_tokens: parsed.tokens(),
            refused: Vec::new(),
            future_annotations,
            annotations_deferred: super::super::future::service::annotations_deferred(
                future_annotations,
                input.source_kind,
            ),
            declarations: super::super::future::service::annotated_declarations(input.source_kind),
            length: offset(ByteIndex(input.text.0.len())),
            parents: buffers.parents,
            subtree_ends: buffers.ends,
            open: Vec::with_capacity(32),
            fields: Vec::with_capacity(fields_capacity),
            origin: Offset::from(0),
            host: None,
            annotating: Depth(0),
            literals: buffers.strings,
            imports: buffers.imports,
            emit_fields: input.emit_fields,
        };
        ModuleWalkSetup {
            walker,
            segments: buffers.segments,
            hosts: buffers.hosts,
        }
    }

    /// Emits parser, unsupported-syntax, semantic, and walker-refusal diagnostics into `builder`.
    fn emit_diagnostics(
        &self,
        source_kind: PythonSourceKind,
        builder: &mut FileTreeWriter<'_, I>,
        parsed: &ruff_python_parser::Parsed<Mod>,
        future: FutureDirectives,
        refused: &[super::super::types::ParserRefusal],
        lexical: SyntaxCompleteness,
    ) {
        for error in parsed.errors() {
            let message = error.error.to_string();
            report(
                builder,
                DiagnosticMetadata {
                    phase: DiagnosticPhase::Parse,
                    impact: parse_impact(lexical),
                    code: PARSER_ERROR,
                },
                NameText::from(message.as_str()),
                error.location,
            );
        }
        for error in parsed.unsupported_syntax_errors() {
            let message = error.to_string();
            report(
                builder,
                DiagnosticMetadata {
                    phase: DiagnosticPhase::Validation,
                    impact: TreeImpact::Preserved,
                    code: UNSUPPORTED_SYNTAX,
                },
                NameText::from(message.as_str()),
                error.range,
            );
        }
        let mut semantic = Vec::new();
        if parsed.errors().is_empty()
            && let Mod::Module(module) = parsed.syntax()
        {
            let target = options(source_kind, self.settings).target_version();
            let scope = self.module_scope(module);
            semantic = self.declarations(module, scope);
            semantic.extend(self.annotations(module, target, future.annotations));
        }
        semantic.extend(future.errors);
        for error in semantic {
            report(
                builder,
                DiagnosticMetadata {
                    phase: error.phase,
                    impact: error.impact,
                    code: error.code,
                },
                NameText::from(error.message.0.as_str()),
                error.range,
            );
        }
        for refusal in refused {
            let metadata = if refusal.metadata.impact == TreeImpact::Incomplete
                && refusal.metadata.phase == DiagnosticPhase::Parse
            {
                DiagnosticMetadata {
                    phase: refusal.metadata.phase,
                    impact: parse_impact(lexical),
                    code: refusal.metadata.code,
                }
            } else {
                refusal.metadata
            };
            report(
                builder,
                metadata,
                NameText::from(refusal.said.0.as_str()),
                refusal.at,
            );
        }
    }

    /// Selects the host strings for this round and keeps the enclosing AST alive
    /// while nested annotations borrow from it.
    fn embedded<'p, F>(
        &self,
        builder: &mut FileTreeWriter<'_, I>,
        mut tree: WalkedTree<'p>,
        buffers: StringBuffers<'p>,
        emit_fields: FieldRequest,
        read: &mut F,
    ) -> EmbeddedDone
    where
        F: FnMut(Walked<'_, '_, '_, I>, &mut Vec<Position>),
    {
        let StringBuffers {
            mut open_ends,
            mut hosts,
            mut texts,
        } = buffers;
        hosts.clear();
        read(Walked::Strings(&tree), &mut hosts);
        tree.strings.clear();
        if hosts.is_empty() {
            return finish_embedded(tree, open_ends, hosts, Vec::new());
        }
        let round_exprs = self.write_round(
            builder,
            &mut tree,
            &mut open_ends,
            &hosts,
            &mut texts,
            emit_fields,
        );
        if round_exprs.is_empty() || tree.strings.is_empty() {
            let embedded_rounds = if round_exprs.is_empty() {
                Vec::new()
            } else {
                vec![round_exprs]
            };
            return finish_embedded(tree, open_ends, hosts, embedded_rounds);
        }
        let mut tree: WalkedTree<'_> = tree;
        tree.nodes
            .reserve_exact(tree.parents.len().saturating_sub(tree.nodes.len()));
        NodeService.collect_expr_nodes(&round_exprs, &mut tree.nodes);
        let mut done = self.embedded(
            builder,
            tree,
            StringBuffers {
                open_ends,
                hosts,
                texts,
            },
            emit_fields,
            read,
        );
        done.embedded_rounds.push(round_exprs);
        done
    }

    /// Parses the complete module under the configured target version.
    fn parse_module(
        &self,
        source: &super::super::types::DecodedSource<'_>,
        kind: PythonSourceKind,
    ) -> ruff_python_parser::Parsed<Mod> {
        #[cfg(test)]
        let _previous = self
            .file_parses
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RuffPasses.parse_module)
            )));
        let result = parse_unchecked(&source.0, self.module_options(kind));
        self.instruments.leave(mark, &[]);
        result
    }

    /// Walks `input.text` into `builder`'s table, reports diagnostics in order, drops the module's
    /// token stream BEFORE string-annotation embedding and `FileTree` finalization, and lends the
    /// walked AST.
    pub(crate) fn walked<F>(
        &self,
        input: &WalkInput<'_>,
        builder: &mut FileTreeWriter<'_, I>,
        buffers: WalkBuffers,
        read: &mut F,
    ) -> WalkBuffers
    where
        F: FnMut(Walked<'_, '_, '_, I>, &mut Vec<Position>),
    {
        let Readable(source) = readable(input.text);
        let decoded = super::super::types::DecodedSource(source);
        let parsed = self.parse_module(&decoded, input.source_kind);
        let module_done = self.walk_module(input, builder, buffers, &decoded, &parsed);
        // Drop the module's token stream and parser diagnostics immediately, before string-annotation
        // embedding writes into `builder` and before `FileTree` finalization runs inside `Walked::Whole`.
        let module = parsed.into_syntax();
        let text = NameText::from(decoded.0.as_ref());
        let EmbeddedDone {
            embedded_rounds,
            node_count,
            parents,
            ends,
            segments,
            annotations,
            declarations,
            completeness,
            buffers: mut walk_buffers,
        } = if module_done.strings.is_empty() {
            let node_count = Count::from(module_done.parents.len());
            EmbeddedDone {
                embedded_rounds: Vec::new(),
                node_count,
                parents: module_done.parents,
                ends: module_done.ends,
                segments: module_done.segments,
                annotations: module_done.annotations,
                declarations: module_done.declarations,
                completeness: module_done.completeness,
                buffers: WalkBuffers {
                    parents: Vec::new(),
                    ends: Vec::new(),
                    strings: return_bounded(module_done.strings),
                    imports: return_bounded(module_done.imports),
                    segments: Vec::new(),
                    open_ends: return_bounded(module_done.open_ends),
                    hosts: return_bounded(module_done.hosts),
                },
            }
        } else {
            let mut nodes = Vec::with_capacity(module_done.parents.len());
            NodeService.collect_mod_nodes(&module, &mut nodes);
            let tree = WalkedTree {
                nodes,
                parents: module_done.parents,
                ends: module_done.ends,
                annotations: module_done.annotations,
                declarations: module_done.declarations,
                strings: module_done.strings,
                imports: module_done.imports,
                segments: module_done.segments,
                text,
                completeness: module_done.completeness,
            };
            self.embedded(
                builder,
                tree,
                StringBuffers {
                    open_ends: module_done.open_ends,
                    hosts: module_done.hosts,
                    texts: Vec::new(),
                },
                input.emit_fields,
                read,
            )
        };
        let embedded_exprs = flatten_embedded_rounds(embedded_rounds);
        let ast = WalkedAst {
            module: Some(module),
            embedded: embedded_exprs,
            node_count,
            parents,
            ends,
            segments,
            annotations,
            declarations,
            text,
            completeness,
        };
        let mut unused_hosts = Vec::new();
        read(Walked::Whole(builder, &ast), &mut unused_hosts);
        walk_buffers.parents = return_bounded(ast.parents);
        walk_buffers.ends = return_bounded(ast.ends);
        walk_buffers.segments = return_bounded(ast.segments);
        walk_buffers
    }

    /// Computes syntax and lexical completeness after walking `parsed`.
    fn wholeness_of(
        &self,
        parsed: &ruff_python_parser::Parsed<Mod>,
        text: ByteSlice<'_>,
        utf8: ryo_language::Flag,
        refused: &[super::super::types::ParserRefusal],
        unreadable: Count,
    ) -> Wholeness {
        let has_impacting_refusal = refused
            .iter()
            .any(|refusal| refusal.metadata.impact != TreeImpact::Preserved);
        let lexical = if !parsed.errors().is_empty() || has_impacting_refusal {
            if utf8 == ryo_language::Flag::Raised && self.complete(parsed, text).0 {
                SyntaxCompleteness::Complete
            } else {
                SyntaxCompleteness::Incomplete
            }
        } else if usize::from(unreadable) > 0 {
            SyntaxCompleteness::Incomplete
        } else {
            SyntaxCompleteness::Complete
        };
        let syntax =
            if parsed.errors().is_empty() && !has_impacting_refusal && usize::from(unreadable) == 0
            {
                SyntaxCompleteness::Complete
            } else {
                SyntaxCompleteness::Incomplete
            };
        Wholeness { syntax, lexical }
    }

    /// Walks an already-parsed module into `builder` and emits diagnostics, returning the collected
    /// metadata without retaining any borrow on `parsed`.
    fn walk_module(
        &self,
        input: &WalkInput<'_>,
        builder: &mut FileTreeWriter<'_, I>,
        buffers: WalkBuffers,
        source: &super::super::types::DecodedSource<'_>,
        parsed: &ruff_python_parser::Parsed<Mod>,
    ) -> ModuleWalkDone {
        let source = &source.0;
        let WalkInput {
            text, source_kind, ..
        } = *input;
        let utf8 = matches!(source, Cow::Borrowed(_));
        builder.set_syntax_acceptance(if utf8 && parsed.errors().is_empty() {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        let future = if parsed.errors().is_empty()
            && let Mod::Module(module) = parsed.syntax()
        {
            self.directives(module)
        } else {
            FutureDirectives {
                annotations: FutureAnnotations(false),
                errors: Vec::new(),
            }
        };
        let future_annotations = future.annotations;
        let ModuleWalkSetup {
            mut walker,
            segments,
            hosts,
        } = self.module_walker(builder, parsed, input, future_annotations, buffers);
        self.write_module(&mut walker, parsed.syntax());
        let Walker {
            builder: walked_builder,
            ends: open_ends,
            parents,
            subtree_ends,
            refused,
            literals,
            imports,
            ..
        } = walker;
        let unreadable = if source.len() == text.0.len() && !utf8 {
            report_invalid_utf8(walked_builder, ByteSlice::from(text.0))
        } else {
            Count::from(0_usize)
        };
        let utf8_flag = if utf8 {
            ryo_language::Flag::Raised
        } else {
            ryo_language::Flag::Lowered
        };
        let completeness = self.wholeness_of(
            parsed,
            ByteSlice::from(text.0),
            utf8_flag,
            &refused,
            unreadable,
        );
        self.emit_diagnostics(
            source_kind,
            walked_builder,
            parsed,
            future,
            &refused,
            completeness.lexical,
        );
        let annotations =
            if super::super::future::service::annotations_deferred(future_annotations, source_kind)
                == ryo_language::Flag::Raised
            {
                BindingAnnotationTiming::Deferred
            } else {
                BindingAnnotationTiming::Immediate
            };
        ModuleWalkDone {
            parents,
            ends: subtree_ends,
            strings: literals,
            imports,
            segments,
            open_ends,
            hosts,
            annotations,
            declarations: super::super::future::service::annotated_declarations(source_kind),
            completeness,
        }
    }
}
