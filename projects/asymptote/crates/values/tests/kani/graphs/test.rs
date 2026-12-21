//! Two concurrent decisions, optionally after a common parent, and cyclic graphs.

use std::collections::{BTreeMap, BTreeSet};

use super::super::{record, sample};
use asymptote_values::domain::operations::errors::OperationsError;
use asymptote_values::domain::operations::service as operations;
use asymptote_values::domain::operations::types::{MeasureKey, Number, Operation, OperationId};

fn node(parents: Vec<OperationId>) -> Operation {
    Operation {
        parents,
        covers: Vec::new(),
        accepted: Vec::new(),
        removed: Vec::new(),
        perf: Vec::new(),
        perf_removed: Vec::new(),
    }
}

// Independent roots or siblings superseding a shared ancestor. Exercise the
// private reconciliation through fold_with, including both visitation orders.
#[kani::proof]
#[kani::unwind(16)]
fn concurrent_decisions_fail_closed() {
    let mut graph = BTreeMap::new();
    let mut parents = Vec::new();
    if kani::any() {
        let parent = OperationId("p".into());
        let mut base = node(Vec::new());
        base.perf.push(record(sample()));
        graph.extend([(parent.clone(), base)]);
        parents.push(parent);
    }
    let mut left = node(parents.clone());
    let mut right = node(parents);
    let a = sample();
    let b = sample();
    let key = record(a).key;
    left.perf.push(record(a));
    let removed = kani::any::<bool>();
    if removed {
        right.perf_removed.push(key.clone());
    } else {
        right.perf.push(record(b));
    }
    if kani::any() {
        std::mem::swap(&mut left, &mut right);
    }
    graph.extend([
        (OperationId("a".into()), left),
        (OperationId("b".into()), right),
    ]);
    let higher = kani::any::<bool>();
    let mut policy = BTreeSet::new();
    if higher {
        policy.extend([MeasureKey {
            tool: key.tool.clone(),
            measure: key.measure.clone(),
        }]);
    }
    let folded = operations::fold_with(&graph, &policy).unwrap();
    assert_eq!(folded.heads.len(), 2);
    if removed {
        assert!(folded.perf.is_empty());
        assert_eq!(folded.perf_removals, [key]);
    } else {
        let best = if higher { a.0.max(b.0) } else { a.0.min(b.0) };
        assert_eq!(folded.perf, [record(Number(best))]);
        assert!(folded.perf_removals.is_empty());
    }
}

#[kani::proof]
#[kani::unwind(16)]
fn cycles_are_rejected() {
    // In at most three nodes every simple cycle is a loop, a reciprocal
    // pair, or one of the two oriented triangles. Extra edges are arbitrary.
    let third = kani::any::<bool>();
    let aa = kani::any::<bool>();
    let ab = kani::any::<bool>();
    let ac = third && kani::any();
    let ba = kani::any::<bool>();
    let bb = kani::any::<bool>();
    let bc = third && kani::any();
    let ca = third && kani::any();
    let cb = third && kani::any();
    let cc = third && kani::any();
    kani::assume(
        aa || bb
            || cc
            || (ab && ba)
            || (ac && ca)
            || (bc && cb)
            || (ab && bc && ca)
            || (ac && cb && ba),
    );

    let a = OperationId("a".into());
    let b = OperationId("b".into());
    let c = OperationId("c".into());
    let linked = |x: bool, y: bool, z: bool| {
        let mut parents = Vec::new();
        if x {
            parents.push(a.clone());
        }
        if y {
            parents.push(b.clone());
        }
        if z {
            parents.push(c.clone());
        }
        node(parents)
    };
    let mut graph = BTreeMap::from([
        (a.clone(), linked(aa, ab, ac)),
        (b.clone(), linked(ba, bb, bc)),
    ]);
    if third {
        graph.extend([(c.clone(), linked(ca, cb, cc))]);
    }
    assert_eq!(
        operations::fold_with(&graph, &BTreeSet::new()),
        Err(OperationsError::Cycle)
    );
}
