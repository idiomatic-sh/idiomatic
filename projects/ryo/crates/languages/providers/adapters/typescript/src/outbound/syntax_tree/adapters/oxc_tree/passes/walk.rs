//! Explicit iterative preorder traversal over live Oxc AST nodes.

use super::super::constants::WALK_STACK_INIT_CAP;
use super::super::schemas;
use super::super::types::{
    InterestTable, LazySemantic, NativeLookup, NodeIdx, OxcKind, OxcNode, SourceText, WalkFrame,
};
use super::children;
use super::facts::{self, ScopingStats};
use super::scratch::LazyScoping;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use oxc_ast::ast::Program;
use oxc_semantic::NodeId;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, NodeInterest, WalkDecision};
use ryo_language::{Flag, KindBits, Offset};

/// Next preorder traversal event yielded by [`OxcPreorderTraversal::next_step`].
pub(in super::super) enum OxcWalkStep<'ast> {
    /// Traversal stack is exhausted.
    Done,
    /// Post-order exit notification for a previously entered branch node.
    Leave(OxcNode<'ast>),
    /// Terminal leaf node requiring a `visit_leaf` callback.
    VisitLeaf {
        /// Borrowed AST node handle.
        node: OxcNode<'ast>,
        /// Precomputed structural facts for `visit_leaf`.
        facts: NodeFacts,
    },
    /// Non-leaf ancestor node requiring an `enter_ancestor` callback.
    EnterAncestor {
        /// Borrowed AST node handle.
        node: OxcNode<'ast>,
        /// Precomputed vocabulary kind bits.
        kind: KindBits,
    },
    /// Non-leaf branch node requiring an `enter` callback.
    EnterBranch {
        /// Borrowed AST node handle.
        node: OxcNode<'ast>,
        /// Precomputed structural facts for `enter`.
        facts: NodeFacts,
    },
}

/// Nesting depth inside `WalkDecision::DescendStructuralOnly` subtrees.
#[repr(transparent)]
#[derive(Clone, Copy)]
struct StructuralDepth(usize);

/// Visitor-free explicit iterative preorder traversal cursor over a live Oxc AST.
pub(in super::super) struct OxcPreorderTraversal<'a, 'ast> {
    /// Source byte length for child span clamping.
    source_len: Offset,
    /// Active per-kind interest table outside structural-only subtrees.
    active_table: &'a InterestTable,
    /// Structural-only per-kind interest table inside `DescendStructuralOnly` subtrees.
    structural_table: &'a InterestTable,
    /// Currently selected per-kind interest table.
    cur_table: &'a InterestTable,
    /// Explicit iterative traversal frame stack.
    frames: Vec<WalkFrame<'ast>>,
    /// Nesting count of open `DescendStructuralOnly` frames.
    structural_only_depth: StructuralDepth,
}

impl<'a, 'ast> OxcPreorderTraversal<'a, 'ast> {
    /// Initialize an iterative preorder traversal cursor rooted at `root`.
    pub(in super::super) fn new(
        root: OxcNode<'ast>,
        source_len: Offset,
        active_table: &'a InterestTable,
        structural_table: &'a InterestTable,
    ) -> Self {
        let root_bits = syntax_types::kind_bits(Kind::Node(root.node));
        let root_interest = match active_table.0.get(usize::from(u16::from(root_bits))) {
            Some(&entry) => entry,
            None => NodeInterest::Visit,
        };
        let mut frames = if root_interest == NodeInterest::SkipSubtree {
            Vec::new()
        } else {
            Vec::with_capacity(WALK_STACK_INIT_CAP)
        };
        match root_interest {
            NodeInterest::DescendOnly => frames.push(WalkFrame::Descend(root)),
            NodeInterest::AncestorsOnly => {
                frames.push(WalkFrame::EnterAncestor {
                    node: root,
                    kind: root_bits,
                });
            }
            NodeInterest::Visit => frames.push(WalkFrame::EnterBranch(root)),
            NodeInterest::SkipSubtree => {}
        }
        Self {
            source_len,
            active_table,
            structural_table,
            cur_table: active_table,
            frames,
            structural_only_depth: StructuralDepth(0_usize),
        }
    }

    /// Advance the explicit stack until the next visitor callback event or completion.
    #[inline]
    pub(in super::super) fn next_step(&mut self) -> OxcWalkStep<'ast> {
        while let Some(frame) = self.frames.pop() {
            match frame {
                WalkFrame::Leave(node) => return OxcWalkStep::Leave(node),
                WalkFrame::LeaveStructural(node) => {
                    self.structural_only_depth.0 =
                        self.structural_only_depth.0.saturating_sub(1_usize);
                    if self.structural_only_depth.0 == 0_usize {
                        self.cur_table = self.active_table;
                    }
                    return OxcWalkStep::Leave(node);
                }
                WalkFrame::VisitLeaf(node) => {
                    return OxcWalkStep::VisitLeaf {
                        node,
                        facts: facts::node_facts_of(node),
                    };
                }
                WalkFrame::Descend(node) => {
                    children::push_walk_frames(
                        node,
                        self.source_len,
                        self.cur_table,
                        &mut self.frames,
                    );
                }
                WalkFrame::EnterAncestor { node, kind } => {
                    return OxcWalkStep::EnterAncestor { node, kind };
                }
                WalkFrame::EnterBranch(node) => {
                    return OxcWalkStep::EnterBranch {
                        node,
                        facts: facts::node_facts_of(node),
                    };
                }
            }
        }
        OxcWalkStep::Done
    }

    /// Apply the visitor's [`WalkDecision`] for the branch just entered.
    #[inline]
    pub(in super::super) fn descend(&mut self, node: OxcNode<'ast>, decision: WalkDecision) {
        match decision {
            WalkDecision::Descend => {
                self.frames.push(WalkFrame::Leave(node));
                children::push_walk_frames(node, self.source_len, self.cur_table, &mut self.frames);
            }
            WalkDecision::DescendStructuralOnly => {
                self.structural_only_depth.0 = self.structural_only_depth.0.saturating_add(1_usize);
                self.cur_table = self.structural_table;
                self.frames.push(WalkFrame::LeaveStructural(node));
                children::push_walk_frames(node, self.source_len, self.cur_table, &mut self.frames);
            }
            WalkDecision::SkipSubtree => {}
        }
    }
}

/// Validated UTF-8 source text and bounded byte length for `OxcTreeSessionService::open_tree`.
pub(in super::super) struct ValidatedUtf8Source<'a> {
    /// Validated UTF-8 source slice.
    pub text: SourceText<'a>,
    /// Exact byte length of `text` fitting in `u32`.
    pub len: Offset,
}

/// Validate raw input bytes as UTF-8 with byte length representable as `Offset`.
pub(in super::super) fn validate_utf8_source(
    source: ByteSlice<'_>,
) -> Result<ValidatedUtf8Source<'_>, WalkError> {
    let Ok(text) = str::from_utf8(source.into()) else {
        return Err(WalkError::Rejected);
    };
    let Ok(len) = u32::try_from(text.len()) else {
        return Err(WalkError::Library);
    };
    Ok(ValidatedUtf8Source {
        text: SourceText(text),
        len: Offset::from(len),
    })
}

/// Stats harvested when dropping a `LazyScoping` model prior to full `Semantic` + CFG build.
pub(in super::super) struct PrevScopingState {
    /// Measured scoping counts if a lazy scoping model existed.
    pub stats: ScopingStats,
    /// Raised when a prior `LazyScoping` existed and symbol-indexed caches must be cleared.
    pub had_scoping: Flag,
}

/// Take and drop any previously built `LazyScoping`, harvesting its measured `Stats`.
pub(in super::super) fn take_prev_scoping_stats(
    slot: &mut LazyScoping<'_>,
    source_len: Offset,
) -> PrevScopingState {
    match core::mem::replace(slot, LazyScoping::Unbuilt) {
        LazyScoping::Built(sem) => PrevScopingState {
            stats: ScopingStats::Recorded(facts::scoping_stats_of(&sem, source_len)),
            had_scoping: Flag::Raised,
        },
        LazyScoping::Unbuilt => PrevScopingState {
            stats: ScopingStats::Unmeasured,
            had_scoping: Flag::Lowered,
        },
    }
}

/// Materialize all program comments in byte order as `RawComment` records.
pub(in super::super) fn collect_comments(
    program: &Program<'_>,
    source: SourceText<'_>,
) -> Vec<RawComment> {
    program
        .comments
        .iter()
        .map(|comment| schemas::raw_comment(comment, source.0))
        .collect()
}

/// Resolved CFG region owner handle and dense cache key for `OxcTreeReader::flow_region`.
pub(in super::super) struct FlowOwner {
    /// Semantic AST node id of the flow region owner.
    pub id: NodeId,
    /// Dense `NodeId::index()` key into `OxcReaderScratch::flow_regions`.
    pub key: NodeIdx,
}

/// Resolve the native semantic `NodeId` and cache key for a `flow_region` entry node.
pub(in super::super) fn resolve_flow_owner<'ast>(
    sem: &LazySemantic<'ast>,
    entry_kind: OxcKind<'ast>,
) -> Result<FlowOwner, WalkError> {
    let NativeLookup::Native(native) = facts::native_kind(entry_kind) else {
        return Err(WalkError::Library);
    };
    let Ok(id) = facts::resolve_node_id(sem, native) else {
        return Err(WalkError::Library);
    };
    Ok(FlowOwner {
        id,
        key: NodeIdx(id.index()),
    })
}
