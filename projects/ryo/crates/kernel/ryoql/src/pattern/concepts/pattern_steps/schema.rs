//! Single-node zipper transition constructors for iterative `WrittenPattern` cloning.
use crate::pattern::types::{
    EdgeKeySpec, PatternAxis, PatternEdge, PatternPath, Quantifier, WrittenPattern,
};
use std::slice::Iter;

/// Non-recursive metadata of one `PatternEdge` preserved across iterative cloning.
pub(in crate::pattern) struct EdgeHeader {
    /// Navigation axis.
    axis: PatternAxis,
    /// Optional wrapper path.
    through: PatternPath,
    /// Quantifier seal.
    seal: Quantifier,
    /// Optional sibling key.
    key: EdgeKeySpec,
}

/// Non-recursive shell of one `WrittenPattern` with pre-sized edge buffers.
pub(in crate::pattern) struct PatternShell(pub(in crate::pattern) WrittenPattern);

impl From<&WrittenPattern> for PatternShell {
    fn from(pat: &WrittenPattern) -> Self {
        Self(WrittenPattern {
            bind: pat.bind.clone(),
            head: pat.head.clone(),
            class: pat.class,
            spatial: pat.spatial.clone(),
            properties: Vec::from(pat.properties.as_slice()),
            edges: Vec::with_capacity(pat.edges.len()),
            edge_alternatives: Vec::with_capacity(pat.edge_alternatives.len()),
        })
    }
}

/// Whether alternative-block advancement is resuming an active block or starting the next block.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern) enum AltResume {
    /// Start at the next alternative block in `rest_alts`.
    NextBlock,
    /// Continue iterating edges inside `cur_alt` before moving to `rest_alts`.
    CurrentBlock,
}

/// Active destination slot on a parent `WrittenPattern` waiting for its cloned child target.
pub(in crate::pattern) enum PatternEdgeSlot<'a> {
    /// Child target completes one edge in `node.edges`.
    Main {
        /// Header for the active child edge.
        header: EdgeHeader,
        /// Remaining unvisited edges in `edges`.
        rest_edges: Iter<'a, PatternEdge>,
        /// Remaining unvisited alternative blocks in `edge_alternatives`.
        rest_alts: Iter<'a, Vec<PatternEdge>>,
    },
    /// Child target completes one edge in `cur_alt`.
    Alt {
        /// Header for the active child edge.
        header: EdgeHeader,
        /// Cloned edges accumulated in the active alternative block.
        cur_alt: Vec<PatternEdge>,
        /// Remaining unvisited edges in the active alternative block.
        rest_cur_alt: Iter<'a, PatternEdge>,
        /// Remaining unvisited alternative blocks in `edge_alternatives`.
        rest_alts: Iter<'a, Vec<PatternEdge>>,
    },
}

/// Typed zipper parent frame for iterative `WrittenPattern::clone`.
pub(in crate::pattern) struct PatternParentFrame<'a> {
    /// Partially assembled parent `WrittenPattern`.
    pub(in crate::pattern) node: WrittenPattern,
    /// Exact edge slot awaiting the active child target.
    pub(in crate::pattern) slot: PatternEdgeSlot<'a>,
}

/// Next step while advancing a `WrittenPattern` through its direct and alternative edges.
pub(in crate::pattern) enum PatternAdvance<'a> {
    /// Descend into `target` after pushing `parent` onto the zipper stack.
    Descend {
        /// Suspended parent waiting for `target`'s clone.
        parent: PatternParentFrame<'a>,
        /// Child pattern to clone next.
        target: &'a WrittenPattern,
    },
    /// Transition into scanning remaining alternative edge blocks.
    AdvanceAlts(AltAdvanceInput<'a>),
    /// All edges of `node` are cloned and attached.
    Done(WrittenPattern),
}

/// Input state for advancing through remaining alternative edge blocks.
pub(in crate::pattern) struct AltAdvanceInput<'a> {
    /// Partially built pattern receiving completed alternative blocks.
    pub(in crate::pattern) node: WrittenPattern,
    /// Active alternative block being populated when `resume == AltResume::CurrentBlock`.
    pub(in crate::pattern) cur_alt: Vec<PatternEdge>,
    /// Remaining edges in the active alternative block.
    pub(in crate::pattern) rest_cur_alt: Iter<'a, PatternEdge>,
    /// Remaining alternative blocks.
    pub(in crate::pattern) rest_alts: Iter<'a, Vec<PatternEdge>>,
    /// Whether `cur_alt` is currently active.
    pub(in crate::pattern) resume: AltResume,
}

impl<'a> From<AltAdvanceInput<'a>> for PatternAdvance<'a> {
    fn from(mut input: AltAdvanceInput<'a>) -> Self {
        if input.resume == AltResume::CurrentBlock {
            if let Some(edge) = input.rest_cur_alt.next() {
                return Self::Descend {
                    parent: PatternParentFrame {
                        node: input.node,
                        slot: PatternEdgeSlot::Alt {
                            header: EdgeHeader {
                                axis: edge.axis.clone(),
                                through: edge.through.clone(),
                                seal: edge.seal,
                                key: edge.key.clone(),
                            },
                            cur_alt: input.cur_alt,
                            rest_cur_alt: input.rest_cur_alt,
                            rest_alts: input.rest_alts,
                        },
                    },
                    target: &edge.target,
                };
            }
            input.node.edge_alternatives.push(input.cur_alt);
        }
        let Some(alt) = input.rest_alts.next() else {
            return Self::Done(input.node);
        };
        if let Some((edge, tail)) = alt.split_first() {
            return Self::Descend {
                parent: PatternParentFrame {
                    node: input.node,
                    slot: PatternEdgeSlot::Alt {
                        header: EdgeHeader {
                            axis: edge.axis.clone(),
                            through: edge.through.clone(),
                            seal: edge.seal,
                            key: edge.key.clone(),
                        },
                        cur_alt: Vec::with_capacity(alt.len()),
                        rest_cur_alt: tail.iter(),
                        rest_alts: input.rest_alts,
                    },
                },
                target: &edge.target,
            };
        }
        input.node.edge_alternatives.push(Vec::new());
        Self::AdvanceAlts(AltAdvanceInput {
            node: input.node,
            cur_alt: Vec::new(),
            rest_cur_alt: [].iter(),
            rest_alts: input.rest_alts,
            resume: AltResume::NextBlock,
        })
    }
}

/// Starting state for cloning a `WrittenPattern`'s direct and alternative edges.
pub(in crate::pattern) struct PatternStart<'a> {
    /// Pre-allocated destination pattern shell.
    pub(in crate::pattern) node: WrittenPattern,
    /// Remaining direct edges to clone.
    pub(in crate::pattern) rest_edges: Iter<'a, PatternEdge>,
    /// Remaining alternative edge blocks to clone.
    pub(in crate::pattern) rest_alts: Iter<'a, Vec<PatternEdge>>,
}

impl<'a> From<PatternStart<'a>> for PatternAdvance<'a> {
    fn from(mut start: PatternStart<'a>) -> Self {
        if let Some(edge) = start.rest_edges.next() {
            return Self::Descend {
                parent: PatternParentFrame {
                    node: start.node,
                    slot: PatternEdgeSlot::Main {
                        header: EdgeHeader {
                            axis: edge.axis.clone(),
                            through: edge.through.clone(),
                            seal: edge.seal,
                            key: edge.key.clone(),
                        },
                        rest_edges: start.rest_edges,
                        rest_alts: start.rest_alts,
                    },
                },
                target: &edge.target,
            };
        }
        Self::AdvanceAlts(AltAdvanceInput {
            node: start.node,
            cur_alt: Vec::new(),
            rest_cur_alt: [].iter(),
            rest_alts: start.rest_alts,
            resume: AltResume::NextBlock,
        })
    }
}

/// Input pairing a suspended parent frame with its newly cloned child target.
pub(in crate::pattern) struct PatternAttach<'a> {
    /// Suspended parent frame waiting on `target`.
    pub(in crate::pattern) parent: PatternParentFrame<'a>,
    /// Cloned child target pattern.
    pub(in crate::pattern) target: WrittenPattern,
}

impl<'a> From<PatternAttach<'a>> for PatternAdvance<'a> {
    fn from(attach: PatternAttach<'a>) -> Self {
        let PatternAttach { mut parent, target } = attach;
        match parent.slot {
            PatternEdgeSlot::Main {
                header,
                mut rest_edges,
                rest_alts,
            } => {
                parent.node.edges.push(PatternEdge {
                    axis: header.axis,
                    through: header.through,
                    seal: header.seal,
                    key: header.key,
                    target,
                });
                if let Some(edge) = rest_edges.next() {
                    return Self::Descend {
                        parent: PatternParentFrame {
                            node: parent.node,
                            slot: PatternEdgeSlot::Main {
                                header: EdgeHeader {
                                    axis: edge.axis.clone(),
                                    through: edge.through.clone(),
                                    seal: edge.seal,
                                    key: edge.key.clone(),
                                },
                                rest_edges,
                                rest_alts,
                            },
                        },
                        target: &edge.target,
                    };
                }
                Self::AdvanceAlts(AltAdvanceInput {
                    node: parent.node,
                    cur_alt: Vec::new(),
                    rest_cur_alt: [].iter(),
                    rest_alts,
                    resume: AltResume::NextBlock,
                })
            }
            PatternEdgeSlot::Alt {
                header,
                mut cur_alt,
                rest_cur_alt,
                rest_alts,
            } => {
                cur_alt.push(PatternEdge {
                    axis: header.axis,
                    through: header.through,
                    seal: header.seal,
                    key: header.key,
                    target,
                });
                Self::AdvanceAlts(AltAdvanceInput {
                    node: parent.node,
                    cur_alt,
                    rest_cur_alt,
                    rest_alts,
                    resume: AltResume::CurrentBlock,
                })
            }
        }
    }
}
