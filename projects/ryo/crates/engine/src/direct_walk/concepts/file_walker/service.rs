//! One iterative production-only DFS walker shared across all languages.

use super::super::walk_visitor::interface::{
    NodeVisitorServicePort, VisitStep, WalkVisitorServicePort,
};
use super::interface::FileWalkerServicePort;
use crate::direct_walk::schema::{
    AncestorFrame, ChildPreload, FileSelection, PreorderId, WalkAction,
};
use instrumentation::{CountName, Instruments, MeasurementCount, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitor, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, NodeInterest, WalkDecision};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{Count, Flag, KindBits, NameText};

/// Per-file integer counter.
type Total = u64;

/// Maximum DFS level-stack capacity retained across files on a worker (`12 * 152 = 1,824 B`).
const LEVELS_RETAIN_CAP: usize = 12;

/// Production traversal clock, disjoint from parser time.
enum FileWalkerPoint {
    /// Production-only preorder walk of one file.
    Walk,
}

impl From<FileWalkerPoint> for PointName {
    fn from(point: FileWalkerPoint) -> Self {
        match point {
            FileWalkerPoint::Walk => module_path!().into(),
        }
    }
}

/// Counts emitted once per file through `Instruments::leave`.
enum FileWalkerCount {
    /// Productions delivered to the visitor.
    NodesVisited,
    /// Subtrees (or skipped files) pruned without descending.
    SubtreesSkipped,
}

impl From<FileWalkerCount> for CountName {
    fn from(count: FileWalkerCount) -> Self {
        match count {
            FileWalkerCount::NodesVisited => {
                const { instrumentation::count_literal(stringify!(nodes_visited).as_bytes()) }
            }
            FileWalkerCount::SubtreesSkipped => {
                const { instrumentation::count_literal(stringify!(subtrees_skipped).as_bytes()) }
            }
        }
    }
}

/// Slot offset inside the reusable sibling buffer.
#[derive(Clone, Copy)]
struct BufferSlot(usize);

/// Active child slice on the iterative DFS stack.
struct LevelFrame {
    /// Start index of this sibling slice inside `children_buf`.
    start: BufferSlot,
    /// Exclusive end index of this sibling slice inside `children_buf`.
    end: BufferSlot,
    /// Next sibling index to visit inside `children_buf`.
    next: BufferSlot,
}

/// Whether per-file walk counts were already emitted for the active file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WalkReport {
    /// No walk span has closed for the current file yet.
    Pending,
    /// Counts were emitted through `Instruments::leave`.
    Emitted,
}

/// Stateful per-worker walker bound to one visitor and one recorder.
pub(super) struct FileWalkerService<V, I> {
    /// Engine-side visitor.
    visitor: V,
    /// Traversal recorder (DIP: `Recording` or `Noop`).
    instruments: I,
    /// Productions visited in the current file.
    visited: Total,
    /// Subtrees skipped in the current file.
    skipped: Total,
    /// Reusable DFS level stack across files (capped at `LEVELS_RETAIN_CAP`).
    levels: Vec<LevelFrame>,
    /// Tracks whether counts have been emitted for this file.
    report: WalkReport,
}

impl<V, I: Instruments> FileWalkerService<V, I> {
    /// Bind one visitor and one recorder.
    pub(super) fn new(visitor: V, instruments: I) -> Self {
        Self {
            visitor,
            instruments,
            visited: 0,
            skipped: 0,
            levels: Vec::with_capacity(LEVELS_RETAIN_CAP),
            report: WalkReport::Pending,
        }
    }

    /// Emit final per-file counts once on completion or refusal.
    fn finish(&self, start: I::Start) {
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: FileWalkerCount::NodesVisited.into(),
                    value: self.visited.into(),
                },
                MeasurementCount {
                    name: FileWalkerCount::SubtreesSkipped.into(),
                    value: self.skipped.into(),
                },
            ],
        );
    }
}

impl<V: WalkVisitorServicePort, I: Instruments> FileWalkerServicePort for FileWalkerService<V, I> {
    fn select_directory(&mut self, directory: NameText<'_>) -> Result<WalkAction, WalkError> {
        self.visitor.enter_directory(directory)
    }

    fn select_file(&mut self, file: NameText<'_>) -> Result<FileSelection, WalkError> {
        self.visited = 0;
        self.skipped = 0;
        self.report = WalkReport::Pending;
        let selection = self.visitor.enter_file(file)?;
        if selection == FileSelection::Skip {
            self.skipped = 1;
        }
        Ok(selection)
    }

    fn walk_tree<T: SyntaxTreeServicePort, N: NodeVisitorServicePort<T::Node>>(
        &mut self,
        tree: &T,
        visitor: &mut N,
    ) -> Result<(), WalkError> {
        self.visited = 0;
        self.skipped = 0;
        self.report = WalkReport::Pending;
        walk_with_visitor(
            &self.instruments,
            &mut self.visited,
            &mut self.skipped,
            &mut self.levels,
            &mut self.report,
            tree,
            visitor,
        )
    }

    fn walk_preorder<T: SyntaxTreeServicePort, P: PreorderVisitor<T::Node>>(
        &mut self,
        tree: &T,
        visitor: &mut P,
    ) -> Result<(), WalkError> {
        struct CountedPreorder<'a, P> {
            inner: &'a mut P,
            visited: &'a mut Total,
            skipped: &'a mut Total,
        }
        impl<N: Copy + Eq, P: PreorderVisitor<N>> PreorderVisitor<N> for CountedPreorder<'_, P> {
            #[inline]
            fn interest(&self, kind: KindBits) -> NodeInterest {
                self.inner.interest(kind)
            }
            #[inline]
            fn enter(&mut self, node: N, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
                *self.visited += 1;
                let decision = self.inner.enter(node, facts)?;
                if decision == WalkDecision::SkipSubtree {
                    *self.skipped += 1;
                }
                Ok(decision)
            }
            #[inline]
            fn leave(&mut self, node: N) {
                self.inner.leave(node);
            }
            #[inline]
            fn visit_leaf(&mut self, node: N, facts: NodeFacts) -> Result<(), WalkError> {
                *self.visited += 1;
                self.inner.visit_leaf(node, facts)
            }
        }
        self.visited = 0;
        self.skipped = 0;
        self.report = WalkReport::Pending;
        let start = self.instruments.enter(FileWalkerPoint::Walk.into());
        let mut counted = CountedPreorder {
            inner: visitor,
            visited: &mut self.visited,
            skipped: &mut self.skipped,
        };
        let result = tree.walk_preorder(&mut counted);
        self.report = WalkReport::Emitted;
        self.finish(start);
        result
    }
}

fn walk_with_visitor<I: Instruments, T: SyntaxTreeServicePort, N: NodeVisitorServicePort<T::Node>>(
    instruments: &I,
    visited: &mut Total,
    skipped: &mut Total,
    levels: &mut Vec<LevelFrame>,
    report: &mut WalkReport,
    tree: &T,
    visitor: &mut N,
) -> Result<(), WalkError> {
    let start = instruments.enter(FileWalkerPoint::Walk.into());
    let result = (|| {
        let mut children_buf: Vec<T::Node> = Vec::with_capacity(64);
        let mut ancestors: Vec<AncestorFrame<T::Node>> = Vec::with_capacity(32);
        levels.clear();

        children_buf.push(tree.root());
        levels.push(LevelFrame {
            start: BufferSlot(0),
            end: BufferSlot(1),
            next: BufferSlot(0),
        });

        while let Some(top) = levels.last_mut() {
            if top.next.0 == top.end.0 {
                let level_start = top.start.0;
                levels.truncate(levels.len() - 1);
                if !ancestors.is_empty() {
                    ancestors.truncate(ancestors.len() - 1);
                }
                children_buf.truncate(level_start);
                continue;
            }
            let slot = top.next.0;
            let sibling_index = slot - top.start.0;
            let sibling_start = top.start.0;
            let sibling_end = top.end.0;
            top.next.0 += 1;

            let node = *children_buf.get(slot).ok_or(WalkError::Library)?;
            let facts = tree.node(node);
            let leaf = tree.is_leaf(node) == Flag::Raised;
            let id = PreorderId(*visited);
            *visited += 1;

            let preload = if leaf {
                ChildPreload::Skip
            } else {
                visitor.preload_children(facts.kind)
            };
            let mut kids_start = children_buf.len();
            if preload == ChildPreload::Load {
                tree.children(node, &mut children_buf);
            }
            let (siblings, children) = if preload == ChildPreload::Load {
                let (left, right) = children_buf.split_at(kids_start);
                (
                    left.get(sibling_start..sibling_end)
                        .ok_or(WalkError::Library)?,
                    right,
                )
            } else {
                (
                    children_buf
                        .get(sibling_start..sibling_end)
                        .ok_or(WalkError::Library)?,
                    &[][..],
                )
            };
            let step = VisitStep {
                node,
                facts,
                ancestors: &ancestors,
                siblings,
                sibling_index: Count(sibling_index),
                children,
                preorder_id: id,
            };
            let action = visitor.visit(step)?;

            match action {
                WalkAction::SkipSubtree => {
                    *skipped += 1;
                    if preload == ChildPreload::Load {
                        children_buf.truncate(kids_start);
                    }
                }
                WalkAction::Descend => {
                    if !leaf {
                        if preload == ChildPreload::Skip {
                            kids_start = children_buf.len();
                            tree.children(node, &mut children_buf);
                        }
                        let child_end = children_buf.len();
                        if child_end > kids_start {
                            ancestors.push(AncestorFrame { node, facts });
                            levels.push(LevelFrame {
                                start: BufferSlot(kids_start),
                                end: BufferSlot(child_end),
                                next: BufferSlot(kids_start),
                            });
                        }
                    }
                }
            }
        }
        visitor.finish()
    })();
    levels.clear();
    levels.shrink_to(LEVELS_RETAIN_CAP);
    *report = WalkReport::Emitted;
    instruments.leave(
        start,
        &[
            MeasurementCount {
                name: FileWalkerCount::NodesVisited.into(),
                value: (*visited).into(),
            },
            MeasurementCount {
                name: FileWalkerCount::SubtreesSkipped.into(),
                value: (*skipped).into(),
            },
        ],
    );
    result
}

impl<V: WalkVisitorServicePort, I: Instruments> TreeConsumerServicePort
    for FileWalkerService<V, I>
{
    fn finish_unreported(&mut self) {
        if self.report == WalkReport::Pending {
            let start = self.instruments.enter(FileWalkerPoint::Walk.into());
            self.report = WalkReport::Emitted;
            self.finish(start);
        }
    }

    fn syntax_diagnostic(&mut self, span: ryo_language::ByteSpan) {
        self.visitor.syntax_diagnostic(span);
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = WalkReader<'a, Self, T>
    where
        Self: 'a;
}

/// Single-file walk session borrowing the walker and one live native tree.
pub(super) struct WalkReader<'a, Owner, T> {
    /// Owning walker.
    owner: &'a mut Owner,
    /// Native read-only language fact view.
    tree: &'a T,
}

impl<'a, Owner, T> WalkReader<'a, Owner, T> {
    /// Bind the walker and live tree for one file.
    pub(super) fn with(owner: &'a mut Owner, tree: &'a T) -> Self {
        Self { owner, tree }
    }
}

impl<'a, Owner, T> From<(&'a mut Owner, &'a T)> for WalkReader<'a, Owner, T> {
    fn from((owner, tree): (&'a mut Owner, &'a T)) -> Self {
        Self::with(owner, tree)
    }
}

impl<V: WalkVisitorServicePort, I: Instruments, T: SyntaxTreeServicePort> TreeWalkServicePort
    for WalkReader<'_, FileWalkerService<V, I>, T>
{
    fn run(&mut self) -> Result<(), WalkError> {
        let owner = &mut *self.owner;
        let mut visitor = V::Session::from((&mut owner.visitor, self.tree));
        walk_with_visitor(
            &owner.instruments,
            &mut owner.visited,
            &mut owner.skipped,
            &mut owner.levels,
            &mut owner.report,
            self.tree,
            &mut visitor,
        )
    }
}
