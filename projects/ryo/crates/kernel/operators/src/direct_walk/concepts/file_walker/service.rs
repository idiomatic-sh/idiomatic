//! One iterative production-only DFS walker shared across all languages.

use super::super::walk_visitor::interface::{
    NodeVisitorServicePort as _, VisitStep, WalkVisitorServicePort,
};
use super::interface::FileWalkerServicePort;
use crate::direct_walk::schema::{
    AncestorFrame, ChildPreload, FileSelection, PreorderId, WalkAction,
};
use instrumentation::{CountName, Instruments, MeasurementCount, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Count, Flag, NameText};

/// Maximum DFS level-stack capacity retained across files on a worker.
const LEVELS_RETAIN_CAP: usize = 12;

/// Per-file integer counter.
#[derive(Clone, Copy)]
struct WalkCount(u64);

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
    visited: WalkCount,
    /// Subtrees skipped in the current file.
    skipped: WalkCount,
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
            visited: WalkCount(0),
            skipped: WalkCount(0),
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
                    value: self.visited.0.into(),
                },
                MeasurementCount {
                    name: FileWalkerCount::SubtreesSkipped.into(),
                    value: self.skipped.0.into(),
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
        self.visited = WalkCount(0);
        self.skipped = WalkCount(0);
        self.report = WalkReport::Pending;
        let visitor = &mut self.visitor;
        let selection = self
            .instruments
            .measure_leaf(FileWalkerPoint::Walk.into(), || visitor.enter_file(file))?;
        if selection == FileSelection::Skip {
            self.skipped = WalkCount(1);
        }
        Ok(selection)
    }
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

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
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

impl<V: WalkVisitorServicePort, I: Instruments, T: SyntaxTreeServicePort>
    WalkReader<'_, FileWalkerService<V, I>, T>
{
    /// Execute the iterative production-only DFS over `tree`.
    #[inline]
    fn walk_tree(&mut self) -> Result<(), WalkError> {
        let owner = &mut *self.owner;
        let tree = self.tree;
        let mut visitor = V::Session::from((&mut owner.visitor, tree));
        let mut children_buf: Vec<T::Node> = Vec::with_capacity(64);
        let mut ancestors: Vec<AncestorFrame<T::Node>> = Vec::with_capacity(32);
        owner.levels.clear();

        children_buf.push(tree.root());
        owner.levels.push(LevelFrame {
            start: BufferSlot(0),
            end: BufferSlot(1),
            next: BufferSlot(0),
        });

        while let Some(mut top) = owner.levels.pop() {
            if top.next.0 == top.end.0 {
                let level_start = top.start.0;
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
            owner.levels.push(top);

            let node = *children_buf.get(slot).ok_or(WalkError::Library)?;
            let facts = tree.node(node);
            let leaf = tree.is_leaf(node) == Flag::Raised;
            let id = PreorderId(owner.visited.0);
            owner.visited.0 += 1;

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
                    owner.skipped.0 += 1;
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
                            ancestors.push(AncestorFrame {
                                node,
                                kind: facts.kind,
                            });
                            owner.levels.push(LevelFrame {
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
    }
}

impl<V: WalkVisitorServicePort, I: Instruments, T: SyntaxTreeServicePort> TreeWalkServicePort
    for WalkReader<'_, FileWalkerService<V, I>, T>
{
    fn run(&mut self) -> Result<(), WalkError> {
        let start = self.owner.instruments.enter(FileWalkerPoint::Walk.into());
        let result = self.walk_tree();
        self.owner.levels.clear();
        self.owner.levels.shrink_to(LEVELS_RETAIN_CAP);
        self.owner.report = WalkReport::Emitted;
        self.owner.finish(start);
        result
    }
}
