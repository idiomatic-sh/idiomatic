//! Instruction-selector matching over CFG flow sites for `BoundPathQuery::Count`.

use super::super::types::{
    BlockEvent, EndOrderedSpan, SelectorMatcher, SiteIndex, StepOperatorFilter,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FileFlow, FlowKind};
use ryo_language::{Count, KindBits};
use ryo_plan::pattern_plan::types::BoundInstructionSelector;
use ryo_ryoql::pattern::types::WitnessSelection;
use std::mem;

/// Maximum retained capacity for selector-matching scratch buffers.
const MATCH_SCRATCH_RETAIN_CAP: usize = 256;

/// Construct an empty reusable selector matcher.
pub(super) const fn empty_matcher() -> SelectorMatcher {
    SelectorMatcher {
        matched: Vec::new(),
        next_matched: Vec::new(),
        events: Vec::new(),
    }
}

impl SelectorMatcher {
    /// Match every selector against one instruction `root` inside `block_idx`.
    pub(super) fn scan_root(
        &mut self,
        graph: &FileFlow,
        block_idx: Count,
        root: Count,
        selectors: &[BoundInstructionSelector],
    ) -> Result<(), WalkError> {
        for selector in selectors {
            self.match_selector(graph, block_idx, root, selector)?;
        }
        Ok(())
    }

    /// Sort, deduplicate, and return all collected block events.
    pub(super) fn finish(mut self) -> Vec<BlockEvent> {
        self.events.sort_unstable();
        self.events.dedup();
        self.events
    }

    /// Match one instruction selector rooted at `root` inside `block_idx`.
    fn match_selector(
        &mut self,
        graph: &FileFlow,
        block_idx: Count,
        root: Count,
        selector: &BoundInstructionSelector,
    ) -> Result<(), WalkError> {
        self.matched.clear();
        if self.matched.capacity() > MATCH_SCRATCH_RETAIN_CAP {
            self.matched.shrink_to(MATCH_SCRATCH_RETAIN_CAP);
        }
        let Some(&first_kind) = selector.kinds.first() else {
            return Ok(());
        };
        let first_op = match selector.operators.get(&Count(0)) {
            Some(&op) => StepOperatorFilter::Exact(op),
            None => StepOperatorFilter::Any,
        };
        let root_site = graph.sites.get(root.0).ok_or(WalkError::Library)?;
        let first_op_ok = match first_op {
            StepOperatorFilter::Any => true,
            StepOperatorFilter::Exact(op) => root_site.operator == op,
        };
        if root_site.kind != FlowKind::Kind(first_kind) || !first_op_ok {
            return Ok(());
        }
        self.matched.push(SiteIndex(root.0));
        for (offset, &kind) in selector.kinds.iter().skip(1).enumerate() {
            let step = Count(offset + 1);
            let expected_op = match selector.operators.get(&step) {
                Some(&op) => StepOperatorFilter::Exact(op),
                None => StepOperatorFilter::Any,
            };
            self.expand_children(graph, kind, expected_op)?;
            if self.matched.is_empty() {
                return Ok(());
            }
        }
        let origin_block = root_site.block;
        for (ord_idx, &site_idx) in self.matched.iter().enumerate() {
            if let WitnessSelection::At(ord) = selector.selection
                && ord.0 != ord_idx
            {
                continue;
            }
            let node = graph.sites.get(site_idx.0).ok_or(WalkError::Library)?;
            let occurrence = if selector.kinds.len() == 1 {
                node
            } else {
                graph.sites.get(node.parent.0).ok_or(WalkError::Library)?
            };
            let event_block = if origin_block == occurrence.block {
                block_idx
            } else {
                occurrence.block
            };
            self.events.push(BlockEvent {
                block: event_block,
                span: EndOrderedSpan {
                    end: occurrence.span.end,
                    start: occurrence.span.start,
                },
            });
        }
        Ok(())
    }

    /// Expand direct child sites of `self.matched` matching `kind` and `expected_op`, swapping buffers.
    fn expand_children(
        &mut self,
        graph: &FileFlow,
        kind: KindBits,
        expected_op: StepOperatorFilter,
    ) -> Result<(), WalkError> {
        self.next_matched.clear();
        if self.next_matched.capacity() > MATCH_SCRATCH_RETAIN_CAP {
            self.next_matched.shrink_to(MATCH_SCRATCH_RETAIN_CAP);
        }
        for &parent_idx in &self.matched {
            let parent = graph.sites.get(parent_idx.0).ok_or(WalkError::Library)?;
            self.next_matched.extend(
                graph
                    .sites
                    .iter()
                    .enumerate()
                    .skip(parent_idx.0 + 1)
                    .take_while(|(_, node)| node.span.start < parent.span.end)
                    .filter_map(|(idx, node)| {
                        let op_ok = match expected_op {
                            StepOperatorFilter::Any => true,
                            StepOperatorFilter::Exact(op) => node.operator == op,
                        };
                        (node.parent.0 == parent_idx.0
                            && node.kind == FlowKind::Kind(kind)
                            && op_ok)
                            .then_some(SiteIndex(idx))
                    }),
            );
        }
        mem::swap(&mut self.matched, &mut self.next_matched);
        Ok(())
    }
}
