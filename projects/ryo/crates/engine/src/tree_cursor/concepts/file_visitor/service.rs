//! Single iterative traversal under a live parse borrow.
use super::super::cursor_visitor::interface::CursorVisitorServicePort;
use super::super::cursor_visitor::interface::NodeVisitServicePort as _;
use super::interface::FileVisitorServicePort;
use crate::tree_cursor::schema::{FileSelection, PreorderId, WalkAction};
use instrumentation::{Instruments, MeasurementCount, PointName};
use ryo_language::walk::concepts::{
    syntax_stream::schema::FileAnalysis,
    syntax_tree::{
        interface::SyntaxTreeServicePort,
        schema::{NodeLookup, TreeWork},
    },
    tree_consumer::interface::{TreeConsumerServicePort, TreeWalkServicePort},
};
use ryo_language::{NameText, connection::errors::WalkError};
/// One file counter.
type Total = u64;
/// Traversal clock.
enum CursorPoint {
    /// One completed or rejected file.
    Walk,
}
impl From<CursorPoint> for PointName {
    fn from(point: CursorPoint) -> Self {
        match point {
            CursorPoint::Walk => module_path!().into(),
        }
    }
}
/// File observations emitted together.
enum CursorCount {
    /// Nodes delivered to the visitor.
    NodesVisited(Total),
    /// Roots where descent stopped.
    SubtreesSkipped(Total),
    /// Lexemes read on demand.
    TokensScanned(Total),
    /// Property calls.
    FactsQueried(Total),
    /// Files requiring semantics.
    SemanticFiles(Total),
    /// Files requiring flow.
    CfgFiles(Total),
}
impl From<CursorCount> for MeasurementCount {
    fn from(event: CursorCount) -> Self {
        let (name, value) = match event {
            CursorCount::NodesVisited(value) => (stringify!(nodes_visited), value),
            CursorCount::SubtreesSkipped(value) => (stringify!(subtrees_skipped), value),
            CursorCount::TokensScanned(value) => (stringify!(tokens_scanned), value),
            CursorCount::FactsQueried(value) => (stringify!(facts_queried), value),
            CursorCount::SemanticFiles(value) => (stringify!(semantic_files), value),
            CursorCount::CfgFiles(value) => (stringify!(cfg_files), value),
        };
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}
/// Stateful consumer for one cursor.
pub(super) struct FileVisitorService<V, I> {
    /// Production visitor.
    visitor: V,
    /// Traversal recorder.
    instruments: I,
    /// Next position.
    visited: Total,
    /// Pruned roots.
    skipped: Total,
}
impl<V: CursorVisitorServicePort, I: Instruments> FileVisitorServicePort
    for FileVisitorService<V, I>
{
    fn select_file(&mut self, file: NameText<'_>) -> Result<FileSelection, WalkError> {
        let action = self.visitor.enter_file(file)?;
        if action == FileSelection::Skip {
            self.skipped = 1;
        }
        Ok(action)
    }
    fn finish_file(&self) {
        if self.visited == 0 {
            let start = self.instruments.enter(CursorPoint::Walk.into());
            self.finish(start, TreeWork::default());
        }
    }
}
impl<V, I: Instruments> FileVisitorService<V, I> {
    /// Bind one visitor and recorder.
    pub(super) fn new(visitor: V, instruments: I) -> Self {
        Self {
            visitor,
            instruments,
            visited: 0,
            skipped: 0,
        }
    }
    /// Close one traversal, including any work done before rejection.
    fn finish(&self, start: I::Start, work: TreeWork) {
        self.instruments.leave(
            start,
            &[
                CursorCount::NodesVisited(self.visited).into(),
                CursorCount::SubtreesSkipped(self.skipped).into(),
                CursorCount::TokensScanned(work.tokens_scanned).into(),
                CursorCount::FactsQueried(work.facts_queried).into(),
                CursorCount::SemanticFiles(u64::from(work.analysis != FileAnalysis::Syntax)).into(),
                CursorCount::CfgFiles(u64::from(work.analysis == FileAnalysis::ControlFlow)).into(),
            ],
        );
    }
}
impl<V: CursorVisitorServicePort, I: Instruments> TreeConsumerServicePort
    for FileVisitorService<V, I>
{
    fn begin_file(&mut self) {
        self.visited = 0;
        self.skipped = 0;
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = WalkReader<'a, Self, T>
    where
        Self: 'a;
}
/// A live traversal.
pub(super) struct WalkReader<'a, Owner, T> {
    /// Worker borrowed until the last callback.
    consumer: &'a mut Owner,
    /// Grammar for this file.
    tree: &'a T,
}
impl<'a, Owner, T> WalkReader<'a, Owner, T> {
    /// Borrow the owner and live file as a single operation.
    pub(super) fn with(consumer: &'a mut Owner, tree: &'a T) -> Self {
        Self { consumer, tree }
    }
}
impl<'a, Owner, T> From<(&'a mut Owner, &'a T)> for WalkReader<'a, Owner, T> {
    fn from((consumer, tree): (&'a mut Owner, &'a T)) -> Self {
        Self::with(consumer, tree)
    }
}
impl<V: CursorVisitorServicePort, I: Instruments, T: SyntaxTreeServicePort> TreeWalkServicePort
    for WalkReader<'_, FileVisitorService<V, I>, T>
{
    fn walk(&mut self) -> Result<(), WalkError> {
        let start = self.consumer.instruments.enter(CursorPoint::Walk.into());
        let result = (|| {
            let mut visitor = V::Session::from((&mut self.consumer.visitor, self.tree));
            let mut ancestors = Vec::new();
            let mut node = self.tree.root();
            loop {
                let id = PreorderId(self.consumer.visited);
                self.consumer.visited += 1;
                match visitor.visit(node, &ancestors, id)? {
                    WalkAction::SkipSubtree => self.consumer.skipped += 1,
                    WalkAction::Descend => {
                        if let NodeLookup::Found(child) = self.tree.first_child(node) {
                            ancestors.push(node);
                            node = child;
                            continue;
                        }
                    }
                }
                loop {
                    if let NodeLookup::Found(next) = self.tree.next_sibling(node) {
                        node = next;
                        break;
                    }
                    let Some(parent) = ancestors.pop() else {
                        return Ok(());
                    };
                    node = parent;
                }
            }
        })();
        self.consumer.finish(start, self.tree.analysis_state());
        result
    }
}
