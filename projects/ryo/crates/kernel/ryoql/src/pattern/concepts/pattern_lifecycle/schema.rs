//! Iterative typed-zipper `Clone` and worklist `Drop` for `WrittenPattern` and `PatternEdge`.
use crate::pattern::concepts::pattern_steps::schema::{
    PatternAdvance, PatternAttach, PatternParentFrame, PatternShell, PatternStart,
};
use crate::pattern::types::{PatternEdge, WrittenPattern};

/// Explicit heap worklist stack for iterative `WrittenPattern::clone`.
struct PatternCloneStack<'a>(Vec<PatternParentFrame<'a>>);

impl Clone for PatternEdge {
    fn clone(&self) -> Self {
        Self {
            axis: self.axis.clone(),
            through: self.through.clone(),
            seal: self.seal,
            key: self.key.clone(),
            target: self.target.clone(),
        }
    }
}

impl Clone for WrittenPattern {
    fn clone(&self) -> Self {
        if self.edges.is_empty() && self.edge_alternatives.is_empty() {
            return PatternShell::from(self).0;
        }
        let mut stack = PatternCloneStack(Vec::with_capacity(8));
        let mut step = PatternAdvance::from(PatternStart {
            node: PatternShell::from(self).0,
            rest_edges: self.edges.iter(),
            rest_alts: self.edge_alternatives.iter(),
        });
        loop {
            match step {
                PatternAdvance::Descend { parent, target } => {
                    stack.0.push(parent);
                    step = PatternAdvance::from(PatternStart {
                        node: PatternShell::from(target).0,
                        rest_edges: target.edges.iter(),
                        rest_alts: target.edge_alternatives.iter(),
                    });
                }
                PatternAdvance::AdvanceAlts(alts) => {
                    step = PatternAdvance::from(alts);
                }
                PatternAdvance::Done(built) => {
                    let Some(parent) = stack.0.pop() else {
                        return built;
                    };
                    step = PatternAdvance::from(PatternAttach {
                        parent,
                        target: built,
                    });
                }
            }
        }
    }
}

impl Drop for PatternEdge {
    fn drop(&mut self) {
        if self.target.edges.is_empty() && self.target.edge_alternatives.is_empty() {
            return;
        }
        let mut stack: Vec<Self> =
            Vec::with_capacity(self.target.edges.len() + self.target.edge_alternatives.len());
        stack.append(&mut self.target.edges);
        stack.extend(self.target.edge_alternatives.drain(..).flatten());
        while let Some(mut edge) = stack.pop() {
            stack.append(&mut edge.target.edges);
            stack.extend(edge.target.edge_alternatives.drain(..).flatten());
        }
    }
}

impl Drop for WrittenPattern {
    fn drop(&mut self) {
        if self.edges.is_empty() && self.edge_alternatives.is_empty() {
            return;
        }
        let mut stack: Vec<PatternEdge> =
            Vec::with_capacity(self.edges.len() + self.edge_alternatives.len());
        stack.append(&mut self.edges);
        stack.extend(self.edge_alternatives.drain(..).flatten());
        while let Some(mut edge) = stack.pop() {
            stack.append(&mut edge.target.edges);
            stack.extend(edge.target.edge_alternatives.drain(..).flatten());
        }
    }
}
