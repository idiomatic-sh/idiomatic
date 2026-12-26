//! Structural shape capture validation and dependency-preserving edge ordering.

use super::super::types::{BestEdgePick, EdgeSlot, ValidateEdgeKey};
use super::classify;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{CompiledEdge, CompiledShape};
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{CaptureMode, EdgeKey, EdgePath, MatchProperty, Navigation};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
use std::mem;

fn bound_slots(s: &CompiledShape, out: &mut BTreeSet<Count>) {
    match s.capture {
        CaptureMode::Project => drop(out.insert(Count(0))),
        CaptureMode::Operand(c) => drop(out.insert(c)),
        CaptureMode::Local => {}
    }
    for e in &s.edges {
        if classify::bind_seal(e.seal) == Flag::Raised {
            bound_slots(&e.target, out);
        }
    }
}

pub(super) fn validate_shape(
    s: &CompiledShape,
    seen: &mut BTreeSet<Count>,
    outer: &BTreeSet<Count>,
) -> Result<(), DirectCompileError> {
    let mut avail = outer.clone();
    let slot = match s.capture {
        CaptureMode::Project => Some(Count(0)),
        CaptureMode::Operand(Count(0)) => return Err(DirectCompileError::InvalidCapture),
        CaptureMode::Operand(c) => Some(c),
        CaptureMode::Local => None,
    };
    if let Some(c) = slot {
        if !seen.insert(c) {
            return Err(DirectCompileError::InvalidCapture);
        }
        avail.extend([c]);
    }
    let mut unbounded_descendants = 0_usize;
    for e in &s.edges {
        if e.navigation == Navigation::Descendant
            && classify::bind_seal(e.seal) == Flag::Raised
            && e.target.has_captures == Flag::Raised
            && e.key == EdgeKey::Unkeyed
            && e.through == EdgePath::Direct
        {
            unbounded_descendants += 1;
            if unbounded_descendants >= 2 {
                return Err(DirectCompileError::CartesianDescendantScan);
            }
        }
        if let EdgeKey::Equal {
            sibling,
            owner,
            property,
        } = e.key
        {
            let ok_prop = matches!(
                property,
                MatchProperty::Text
                    | MatchProperty::Op
                    | MatchProperty::Start
                    | MatchProperty::End
                    | MatchProperty::FieldIndex
                    | MatchProperty::Fact(
                        SyntaxProperty::StaticName
                            | SyntaxProperty::QualifiedName
                            | SyntaxProperty::BindingId
                            | SyntaxProperty::ScopeId
                            | SyntaxProperty::StringDecoded
                            | SyntaxProperty::DecorationTarget
                            | SyntaxProperty::ExpressionKey
                            | SyntaxProperty::NumericOrder
                    )
            );
            let mut ts = BTreeSet::new();
            bound_slots(&e.target, &mut ts);
            if !ok_prop || !avail.contains(&owner) || !ts.contains(&sibling) {
                return Err(DirectCompileError::CyclicEdgeKey);
            }
        }
        let mut branch = if classify::bind_seal(e.seal) == Flag::Raised {
            mem::take(seen)
        } else {
            seen.clone()
        };
        validate_shape(&e.target, &mut branch, &avail)?;
        if classify::bind_seal(e.seal) == Flag::Raised {
            *seen = branch;
            bound_slots(&e.target, &mut avail);
        }
    }
    Ok(())
}

fn collect_owners(e: &CompiledEdge, out: &mut BTreeSet<Count>) {
    if let EdgeKey::Equal { owner, .. } = e.key {
        out.extend([owner]);
    }
    for s in &e.target.edges {
        collect_owners(s, out);
    }
}

pub(super) fn order_edges(
    edges: &mut Vec<CompiledEdge>,
    has_w: Flag,
) -> Result<(), DirectCompileError> {
    let n = edges.len();
    for e in edges.iter() {
        if let EdgeKey::Equal { owner, .. } = e.key {
            let mut own = BTreeSet::new();
            bound_slots(&e.target, &mut own);
            if own.contains(&owner) {
                return Err(DirectCompileError::CyclicEdgeKey);
            }
        }
    }
    if n <= 1 {
        return Ok(());
    }
    let preserve = has_w == Flag::Raised
        && edges
            .iter()
            .filter(|e| {
                classify::bind_seal(e.seal) == Flag::Raised && e.target.has_captures == Flag::Raised
            })
            .count()
            > 1;
    let mut bound = vec![BTreeSet::new(); n];
    let mut owners = vec![BTreeSet::new(); n];
    for (i, e) in edges.iter().enumerate() {
        if classify::bind_seal(e.seal) == Flag::Raised {
            bound_slots(&e.target, &mut bound[i]);
        }
        collect_owners(e, &mut owners[i]);
        for s in &bound[i] {
            owners[i].retain(|k| k != s);
        }
        if let EdgeKey::Equal { owner, .. } = e.key {
            owners[i].extend([owner]);
        }
    }
    let (mut placed, mut order) = (vec![Flag::Lowered; n], Vec::with_capacity(n));
    for _ in 0..n {
        let mut best = BestEdgePick::None;
        for (i, e) in edges.iter().enumerate() {
            if placed[i] == Flag::Raised
                || !bound.iter().enumerate().all(|(p, ps)| {
                    p == i || placed[p] == Flag::Raised || owners[i].is_disjoint(ps)
                })
            {
                continue;
            }
            let cap = usize::from(
                classify::bind_seal(e.seal) == Flag::Raised && e.target.has_captures == Flag::Raised,
            );
            let axis = if preserve && cap == 1 {
                usize::MAX
            } else {
                match e.navigation {
                    Navigation::Parent
                    | Navigation::Declaration
                    | Navigation::Shadowed => 0,
                    Navigation::Prev
                    | Navigation::Prior
                    | Navigation::Next
                    | Navigation::Leading => 1,
                    Navigation::Field(_) => 2,
                    Navigation::Child => 3,
                    Navigation::Nearest | Navigation::Ancestor => 4,
                    Navigation::After | Navigation::Before => 5,
                    Navigation::Descendant => 6,
                }
            };
            let key = ValidateEdgeKey {
                cap: Count(if preserve { cap } else { 0 }),
                axis: Count(axis),
                original: Count(i),
            };
            if match best {
                BestEdgePick::None => true,
                BestEdgePick::Pick { key: bk, .. } => key < bk,
            } {
                best = BestEdgePick::Pick {
                    idx: Count(i),
                    key,
                };
            }
        }
        let BestEdgePick::Pick { idx: ch, .. } = best else {
            return Err(DirectCompileError::CyclicEdgeKey);
        };
        placed[ch.0] = Flag::Raised;
        order.push(ch.0);
    }
    let mut tmp: Vec<EdgeSlot> = edges.drain(..).map(EdgeSlot::Edge).collect();
    for i in order {
        if let EdgeSlot::Edge(e) = mem::replace(&mut tmp[i], EdgeSlot::Empty) {
            edges.push(e);
        }
    }
    Ok(())
}
