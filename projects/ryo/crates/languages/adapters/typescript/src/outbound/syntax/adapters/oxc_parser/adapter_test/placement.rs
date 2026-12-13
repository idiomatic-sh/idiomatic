//! Test composition for independent placement, writing and flow passes.

use super::{OxcPassLog, elements_of};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind_bits, kind_of};
use crate::domain::syntax::types::{Dialect, Kind, PatternNode};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{FlowInput, FlowScope, SyntaxSource, WalkBuffers};
use ryo_language::{Count, PointName, TreeRead as _, finished, writer};
use std::sync::{Arc, Mutex};
use strum::EnumCount as _;

/// Count acquisitions of the same semantic service by the standalone and flow passes.
struct BindingHandle<'a, T> {
    service: &'a T,
    calls: &'a std::sync::atomic::AtomicUsize,
}
impl<T> std::ops::Deref for BindingHandle<'_, T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        let _previous = self
            .calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.service
    }
}

/// Attach every leaf to the program, even punctuation nested in a statement.
struct FlatPlacement<'a>(&'a Mutex<Vec<Kind>>);

impl super::super::arena::service::LeafPlacement for FlatPlacement<'_> {
    fn insert_leaf(
        &self,
        target: &mut super::super::arena::service::LeafTarget<'_>,
        raw: super::super::types::RawLeaf,
    ) {
        use super::super::arena::service::LeafOutput as _;
        target.append(target.root(), raw);
        self.0.lock().unwrap().push(raw.kind);
    }
}

/// Exercise an alternative leaf placement policy through the production parser.
pub(super) fn check_placement() -> String {
    use super::super::{
        arena::service::ArenaService, flow::service::OxcFlowService,
        patterns::service::OxcPatternsService, projection::service::ProjectionService,
        semantics::service::SemanticsService, types::ParserPasses,
        writer::service::OxcWriterService,
    };
    let seen = Mutex::new(Vec::new());
    let arena = ArenaService::new(QuietKit);
    let lazy = Arc::new(ryo_language::TreesService);
    let semantics = SemanticsService::new(QuietKit, Arc::clone(&lazy));
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let handle = || BindingHandle {
        service: &semantics,
        calls: &calls,
    };
    let writer_log = OxcPassLog::default();
    let mapped = std::sync::atomic::AtomicUsize::new(0);
    let passes = ParserPasses {
        arena: arena.clone(),
        flow: OxcFlowService::new(
            QuietKit,
            Arc::clone(&lazy),
            CommentFlowArena(&mapped),
            handle(),
        ),
        patterns: OxcPatternsService::new(QuietKit, lazy),
        projection: ProjectionService::new(QuietKit, FlatPlacement(&seen)),
        semantics: handle(),
        writer: OxcWriterService::new(
            writer_log.clone(),
            crate::domain::fields::service::FieldsService::new(QuietKit),
            crate::numbered_fields(QuietKit),
            ryo_language::DecodedService,
            arena,
        ),
    };
    let adapter =
        crate::outbound::syntax::factory::oxc_parser(QuietKit, ryo_language::TreesService, passes);
    for comment in ["/* one */", "/* two */"] {
        let source = format!("{comment} ;");
        let elements = elements_of(&adapter, &source);
        let points = writer_log.completed();
        if points
            != [PointName::from(
                "ryo_typescript::outbound::syntax::adapters::oxc_parser::writer::service::OxcPasses.write_tree",
            )]
        {
            return format!("expected one selected tree writer call, got {points:?}");
        }
        let placed = std::mem::take(&mut *seen.lock().expect("placement log"));
        if placed
            != [
                Kind::Token(Token::Block),
                Kind::Extra(Extra::Whitespace),
                Kind::Token(Token::Punctuator),
            ]
        {
            return format!("unexpected leaf placement order for {source}: {placed:?}");
        }
        let leaves = elements
            .into_iter()
            .filter(|(kind, _)| !matches!(kind, Kind::Node(_)))
            .collect::<Vec<_>>();
        if leaves
            != [
                (Kind::Token(Token::Block), comment.to_owned()),
                (Kind::Extra(Extra::Whitespace), " ".to_owned()),
                (Kind::Token(Token::Punctuator), ";".to_owned()),
            ]
        {
            return format!("unexpected rendered leaves for {source}: {leaves:?}");
        }
    }
    check_semantic_recovery(&adapter, &calls, &mapped)
        .err()
        .unwrap_or_default()
}

/// Verify the shared semantic worker handles independent, piggybacked and fallback reads.
fn check_semantic_recovery(
    adapter: &impl SyntaxPort<QuietKit>,
    calls: &std::sync::atomic::AtomicUsize,
    mapped: &std::sync::atomic::AtomicUsize,
) -> Result<(), String> {
    let source = SyntaxSource(b"/* flow */");
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut output = writer(
        &mut tree,
        Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT),
    );
    let mut scratch = Default::default();
    let mut buffers = WalkBuffers::default();
    let dialect = Dialect::TypeScript;
    adapter
        .read(source, dialect, &mut output, &mut buffers, &mut scratch)
        .expect("read comment");
    adapter.read_semantics(
        source,
        dialect,
        finished(&mut output),
        &mut scratch,
        &mut buffers.semantics,
    );
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    adapter.read_flow(
        FlowInput {
            text: source,
            dialect,
            scope: FlowScope::Full,
        },
        finished(&mut output),
        &mut scratch,
        &mut buffers.flow,
        Some(&mut buffers.semantics),
    );
    assert_eq!(mapped.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(buffers.flow.blocks.len(), 2);
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 2);
    // A tree from another input has an extra statement. Verify semantic recovery
    // before the debug invariant reports the mismatch.
    let mut other = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut mismatch = writer(
        &mut other,
        Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT),
    );
    adapter
        .read(
            SyntaxSource(b";"),
            dialect,
            &mut mismatch,
            &mut buffers,
            &mut scratch,
        )
        .expect("read statement");
    let table = finished(&mut mismatch);
    let [semi] = table.ids_of_kind(kind_bits(Kind::Token(Token::Punctuator))) else {
        return Err("expected exactly one semicolon in the placement fixture".to_owned());
    };
    let parent = kind_of(table.kind_of(table.parent_of(*semi)));
    if parent != Kind::Node(Node::Program) {
        return Err(format!(
            "selected flat placement should put the semicolon under Program, got {parent:?}"
        ));
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        adapter.read_flow(
            FlowInput {
                text: source,
                dialect,
                scope: FlowScope::Full,
            },
            table,
            &mut scratch,
            &mut buffers.flow,
            Some(&mut buffers.semantics),
        );
    }));
    assert_eq!(result.is_err(), cfg!(debug_assertions));
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 4);
    assert_eq!(mapped.load(std::sync::atomic::Ordering::Relaxed), 2);
    assert_eq!(buffers.flow.blocks, []);
    assert_eq!(buffers.flow.edges, []);
    Ok(())
}

/// The only syntax node in a comment-only file is its program.
/// Translate the single semantic identifier directly without an AST walk.
struct CommentFlowArena<'a>(&'a std::sync::atomic::AtomicUsize);

impl super::super::arena::service::FlowArena for CommentFlowArena<'_> {
    fn project_flow_root(
        &self,
        program: &oxc_ast::ast::Program<'_>,
        node_count: Count,
        scratch: &mut super::super::types::OxcWalkScratch,
    ) -> super::super::types::NodeIndex {
        assert!(program.body.is_empty());
        assert_eq!(usize::from(node_count), 1);
        assert!(scratch.arena.nodes.is_empty());
        super::super::types::NodeIndex(0_u32)
    }
    fn assign_positions(
        &self,
        scratch: &mut super::super::types::OxcWalkScratch,
        root: super::super::types::NodeIndex,
        node_count: Count,
    ) -> ryo_language::Position {
        assert_eq!(root.0, 0);
        assert_eq!(usize::from(node_count), 1);
        scratch.flow_positions.0.clear();
        scratch
            .flow_positions
            .0
            .push(super::super::types::WrittenNodePosition(0));
        let _previous = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ryo_language::Position::from(1_u32)
    }
}
