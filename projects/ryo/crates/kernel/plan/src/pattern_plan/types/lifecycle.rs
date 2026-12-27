//! Stack-independent iterative `Drop` and `Clone` implementations for recursive `pattern_plan` types.

use super::{
    CaptureMode, EdgeKey, EdgePath, LineSpatialFilter, MatchElement, MatchValue, Navigation, Seal,
    Series, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::cells::types::Integer;
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::KindBits;
use std::mem;

/// Non-recursive metadata of one `StructuralEdge` preserved across iterative cloning.
struct StructuralEdgeHeader {
    /// Navigation axis.
    navigation: Navigation,
    /// Path specification.
    through: EdgePath,
    /// Quantifier seal.
    seal: Seal,
    /// Optional inferred equality key.
    key: EdgeKey,
}

/// Deferred assembly frame for iterative `StructuralMatch::clone`.
struct MatchBuildFrame {
    /// Element category.
    element: MatchElement,
    /// Cloned allowed kinds.
    kinds: Vec<KindBits>,
    /// Cloned line spatial filter.
    line_spatial: LineSpatialFilter,
    /// Cloned local tests.
    tests: Vec<StructuralTest>,
    /// Capture mode.
    capture: CaptureMode,
    /// Cloned non-recursive edge headers.
    edge_headers: Vec<StructuralEdgeHeader>,
}

/// Worklist step for iterative `StructuralMatch::clone`.
enum MatchCloneStep<'a> {
    /// Enter `StructuralMatch`, schedule children, and push assembly frame.
    Enter(&'a StructuralMatch),
    /// Pop child targets and construct `StructuralMatch`.
    Finish(MatchBuildFrame),
}

/// Clone non-recursive headers of a `StructuralEdge` slice.
fn clone_structural_edge_headers(edges: &[StructuralEdge]) -> Vec<StructuralEdgeHeader> {
    edges
        .iter()
        .map(|edge| StructuralEdgeHeader {
            navigation: edge.navigation,
            through: edge.through.clone(),
            seal: edge.seal,
            key: edge.key,
        })
        .collect()
}

/// Reassemble one `StructuralMatch` from `frame` and the tail of `results`.
fn finish_match_frame(
    frame: MatchBuildFrame,
    results: &mut Vec<StructuralMatch>,
) -> StructuralMatch {
    let start = results.len().saturating_sub(frame.edge_headers.len());
    let mut drained = results.drain(start..);
    let mut edges = Vec::with_capacity(frame.edge_headers.len());
    for header in frame.edge_headers {
        if let Some(target) = drained.next() {
            edges.push(StructuralEdge {
                navigation: header.navigation,
                through: header.through,
                seal: header.seal,
                key: header.key,
                target,
            });
        }
    }
    StructuralMatch {
        element: frame.element,
        kinds: frame.kinds,
        line_spatial: frame.line_spatial,
        tests: frame.tests,
        edges,
        capture: frame.capture,
    }
}

/// Clone non-recursive fields of a leaf `StructuralMatch` with no child edges.
fn clone_match_leaf(shape: &StructuralMatch) -> StructuralMatch {
    StructuralMatch {
        element: shape.element,
        kinds: Vec::from(shape.kinds.as_slice()),
        line_spatial: shape.line_spatial.clone(),
        tests: Vec::from(shape.tests.as_slice()),
        edges: Vec::new(),
        capture: shape.capture,
    }
}

/// Capture non-recursive fields and edge headers of `shape` into a deferred assembly frame.
fn build_match_frame(shape: &StructuralMatch) -> MatchBuildFrame {
    MatchBuildFrame {
        element: shape.element,
        kinds: Vec::from(shape.kinds.as_slice()),
        line_spatial: shape.line_spatial.clone(),
        tests: Vec::from(shape.tests.as_slice()),
        capture: shape.capture,
        edge_headers: clone_structural_edge_headers(&shape.edges),
    }
}

impl Clone for StructuralMatch {
    fn clone(&self) -> Self {
        if self.edges.is_empty() {
            return clone_match_leaf(self);
        }
        let mut work = vec![MatchCloneStep::Enter(self)];
        let mut results: Vec<Self> = Vec::new();
        while let Some(step) = work.pop() {
            match step {
                MatchCloneStep::Enter(shape) => {
                    let frame = build_match_frame(shape);
                    work.push(MatchCloneStep::Finish(frame));
                    work.extend(
                        shape
                            .edges
                            .iter()
                            .rev()
                            .map(|edge| MatchCloneStep::Enter(&edge.target)),
                    );
                }
                MatchCloneStep::Finish(frame) => {
                    let built = finish_match_frame(frame, &mut results);
                    results.push(built);
                }
            }
        }
        results.pop().unwrap_or_else(|| clone_match_leaf(self))
    }
}

impl Drop for StructuralMatch {
    fn drop(&mut self) {
        if self.edges.is_empty() {
            return;
        }
        let mut stack: Vec<StructuralEdge> = Vec::new();
        stack.append(&mut self.edges);
        while let Some(mut edge) = stack.pop() {
            stack.append(&mut edge.target.edges);
        }
    }
}

/// Owned child item dismantled iteratively while dropping mutually recursive `MatchValue` / `Series`.
enum ValueOrSeries {
    /// Lowered scalar expression.
    Value(MatchValue),
    /// Lowered window series expression.
    Series(Series),
}

/// Neutralize a `MatchValue` into a leaf and push its owned children onto `stack`.
fn drain_match_value_children(val: &mut MatchValue, stack: &mut Vec<ValueOrSeries>) {
    match val {
        MatchValue::Tuple(items) => {
            stack.extend(items.drain(..).map(ValueOrSeries::Value));
        }
        MatchValue::StripPrefix(inner, _)
        | MatchValue::StripSuffix(inner, _)
        | MatchValue::Lower(inner)
        | MatchValue::NaturalKey(inner)
        | MatchValue::CharLen(inner)
        | MatchValue::CountMatches(inner, _)
        | MatchValue::DistinctMatches(inner, _)
        | MatchValue::FirstInFile(inner)
        | MatchValue::PrevInFile(inner)
        | MatchValue::PriorCountInFile(inner)
        | MatchValue::CountInFile(inner) => {
            stack.push(ValueOrSeries::Value(mem::replace(
                &mut **inner,
                MatchValue::Number(Integer::from(0_i64)),
            )));
        }
        MatchValue::Concat(lhs, rhs)
        | MatchValue::Add(lhs, rhs)
        | MatchValue::Subtract(lhs, rhs) => {
            stack.push(ValueOrSeries::Value(mem::replace(
                &mut **lhs,
                MatchValue::Number(Integer::from(0_i64)),
            )));
            stack.push(ValueOrSeries::Value(mem::replace(
                &mut **rhs,
                MatchValue::Number(Integer::from(0_i64)),
            )));
        }
        MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
            stack.push(ValueOrSeries::Series(mem::replace(
                series,
                Series::Start(Count(0)),
            )));
        }
        MatchValue::Path(_)
        | MatchValue::Bytes(_)
        | MatchValue::ByteSet(_)
        | MatchValue::TupleSet(_)
        | MatchValue::Number(_)
        | MatchValue::Read(..)
        | MatchValue::Between(..)
        | MatchValue::LeadingGap(_)
        | MatchValue::TrailingGap(_)
        | MatchValue::AncestorCount(..)
        | MatchValue::ChildCount(..) => {}
    }
}

/// Neutralize a `Series` into a leaf and push its owned children onto `stack`.
fn drain_series_children(series: &mut Series, stack: &mut Vec<ValueOrSeries>) {
    match series {
        Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
            stack.push(ValueOrSeries::Series(mem::replace(
                &mut **lhs,
                Series::Start(Count(0)),
            )));
            stack.push(ValueOrSeries::Series(mem::replace(
                &mut **rhs,
                Series::Start(Count(0)),
            )));
        }
        Series::Value(inner) => {
            stack.push(ValueOrSeries::Value(mem::replace(
                &mut **inner,
                MatchValue::Number(Integer::from(0_i64)),
            )));
        }
        Series::Start(_) | Series::Column(..) => {}
    }
}

/// Drain `stack` iteratively so mutual recursion between `MatchValue` and `Series` uses O(1) call stack.
fn drop_value_or_series_stack(mut stack: Vec<ValueOrSeries>) {
    while let Some(item) = stack.pop() {
        match item {
            ValueOrSeries::Value(mut val) => drain_match_value_children(&mut val, &mut stack),
            ValueOrSeries::Series(mut series) => drain_series_children(&mut series, &mut stack),
        }
    }
}

impl Drop for MatchValue {
    fn drop(&mut self) {
        if matches!(
            self,
            Self::Path(_)
                | Self::Bytes(_)
                | Self::ByteSet(_)
                | Self::TupleSet(_)
                | Self::Number(_)
                | Self::Read(..)
                | Self::Between(..)
                | Self::LeadingGap(_)
                | Self::TrailingGap(_)
                | Self::AncestorCount(..)
                | Self::ChildCount(..)
        ) {
            return;
        }
        let mut stack = Vec::new();
        drain_match_value_children(self, &mut stack);
        drop_value_or_series_stack(stack);
    }
}

impl Drop for Series {
    fn drop(&mut self) {
        if matches!(self, Self::Start(_) | Self::Column(..)) {
            return;
        }
        let mut stack = Vec::new();
        drain_series_children(self, &mut stack);
        drop_value_or_series_stack(stack);
    }
}

/// Deferred assembly frame for iterative `MatchValue`/`Series` cloning.
enum ExprFinish {
    /// Assemble `MatchValue::Tuple`.
    Tuple(usize),
    /// Assemble `MatchValue::StripPrefix`.
    StripPrefix(WordText),
    /// Assemble `MatchValue::StripSuffix`.
    StripSuffix(WordText),
    /// Assemble `MatchValue::Concat`.
    Concat,
    /// Assemble `MatchValue::Lower`.
    Lower,
    /// Assemble `MatchValue::NaturalKey`.
    NaturalKey,
    /// Assemble `MatchValue::CharLen`.
    CharLen,
    /// Assemble `MatchValue::CountMatches`.
    CountMatches(WordText),
    /// Assemble `MatchValue::DistinctMatches`.
    DistinctMatches(WordText),
    /// Assemble `MatchValue::Maximum`.
    Maximum,
    /// Assemble `MatchValue::DistinctCount`.
    DistinctCount,
    /// Assemble `MatchValue::FirstInFile`.
    FirstInFile,
    /// Assemble `MatchValue::PrevInFile`.
    PrevInFile,
    /// Assemble `MatchValue::PriorCountInFile`.
    PriorCountInFile,
    /// Assemble `MatchValue::CountInFile`.
    CountInFile,
    /// Assemble `MatchValue::Add`.
    Add,
    /// Assemble `MatchValue::Subtract`.
    Subtract,
    /// Assemble `Series::Difference`.
    SeriesDiff,
    /// Assemble `Series::PriorMax`.
    SeriesPriorMax,
    /// Assemble `Series::Value`.
    SeriesValue,
}

/// Worklist step for iterative `MatchValue` / `Series` cloning.
enum ExprCloneStep<'a> {
    /// Inspect and clone a `MatchValue`.
    EnterVal(&'a MatchValue),
    /// Inspect and clone a `Series`.
    EnterSeries(&'a Series),
    /// Assemble one compound `MatchValue` or `Series`.
    Finish(ExprFinish),
}

/// Result of attempting to clone a `MatchValue` directly as a leaf without entering the worklist.
enum LeafMatchValue {
    /// Non-recursive leaf cloned directly.
    Leaf(MatchValue),
    /// Compound variant requiring iterative worklist traversal.
    Compound,
}

/// Clone a leaf `MatchValue` directly without touching the worklist.
fn clone_leaf_match_value(val: &MatchValue) -> LeafMatchValue {
    match val {
        MatchValue::Path(query) => LeafMatchValue::Leaf(MatchValue::Path(query.clone())),
        MatchValue::Bytes(word) => LeafMatchValue::Leaf(MatchValue::Bytes(word.clone())),
        MatchValue::ByteSet(set) => LeafMatchValue::Leaf(MatchValue::ByteSet(set.clone())),
        MatchValue::TupleSet(set) => LeafMatchValue::Leaf(MatchValue::TupleSet(set.clone())),
        MatchValue::Number(num) => LeafMatchValue::Leaf(MatchValue::Number(*num)),
        MatchValue::Read(slot, prop) => LeafMatchValue::Leaf(MatchValue::Read(*slot, *prop)),
        MatchValue::Between(lhs, rhs) => LeafMatchValue::Leaf(MatchValue::Between(*lhs, *rhs)),
        MatchValue::LeadingGap(slot) => LeafMatchValue::Leaf(MatchValue::LeadingGap(*slot)),
        MatchValue::TrailingGap(slot) => LeafMatchValue::Leaf(MatchValue::TrailingGap(*slot)),
        MatchValue::AncestorCount(slot, kinds) => LeafMatchValue::Leaf(MatchValue::AncestorCount(
            *slot,
            Vec::from(kinds.as_slice()),
        )),
        MatchValue::ChildCount(slot, kinds) => {
            LeafMatchValue::Leaf(MatchValue::ChildCount(*slot, Vec::from(kinds.as_slice())))
        }
        MatchValue::Tuple(_)
        | MatchValue::StripPrefix(..)
        | MatchValue::StripSuffix(..)
        | MatchValue::Concat(..)
        | MatchValue::Lower(_)
        | MatchValue::NaturalKey(_)
        | MatchValue::CharLen(_)
        | MatchValue::CountMatches(..)
        | MatchValue::DistinctMatches(..)
        | MatchValue::Maximum(_)
        | MatchValue::DistinctCount(_)
        | MatchValue::FirstInFile(_)
        | MatchValue::PrevInFile(_)
        | MatchValue::PriorCountInFile(_)
        | MatchValue::CountInFile(_)
        | MatchValue::Add(..)
        | MatchValue::Subtract(..) => LeafMatchValue::Compound,
    }
}

/// Pop one `MatchValue` from `val_results`.
fn pop_val(val_results: &mut Vec<MatchValue>) -> MatchValue {
    val_results
        .pop()
        .unwrap_or(MatchValue::Number(Integer::from(0_i64)))
}

/// Pop one `Series` from `series_results`.
fn pop_series(series_results: &mut Vec<Series>) -> Series {
    series_results.pop().unwrap_or(Series::Start(Count(0)))
}

/// Assemble one compound `MatchValue` or `Series` from `frame` and push it to its result stack.
fn finish_expr_frame(
    frame: ExprFinish,
    val_results: &mut Vec<MatchValue>,
    series_results: &mut Vec<Series>,
) {
    match frame {
        ExprFinish::Tuple(len) => {
            let start = val_results.len().saturating_sub(len);
            let items = val_results.drain(start..).collect();
            val_results.push(MatchValue::Tuple(items));
        }
        ExprFinish::StripPrefix(word) => {
            let inner = pop_val(val_results);
            val_results.push(MatchValue::StripPrefix(Box::new(inner), word));
        }
        ExprFinish::StripSuffix(word) => {
            let inner = pop_val(val_results);
            val_results.push(MatchValue::StripSuffix(Box::new(inner), word));
        }
        ExprFinish::Concat => {
            let rhs = pop_val(val_results);
            let lhs = pop_val(val_results);
            val_results.push(MatchValue::Concat(Box::new(lhs), Box::new(rhs)));
        }
        ExprFinish::Lower => {
            let inner = pop_val(val_results);
            val_results.push(MatchValue::Lower(Box::new(inner)));
        }
        ExprFinish::NaturalKey => {
            let inner = pop_val(val_results);
            val_results.push(MatchValue::NaturalKey(Box::new(inner)));
        }
        ExprFinish::CharLen => {
            let inner = pop_val(val_results);
            val_results.push(MatchValue::CharLen(Box::new(inner)));
        }
        ExprFinish::CountMatches(word) => {
            let inner = pop_val(val_results);
            val_results.push(MatchValue::CountMatches(Box::new(inner), word));
        }
        ExprFinish::DistinctMatches(word) => {
            let inner = pop_val(val_results);
            val_results.push(MatchValue::DistinctMatches(Box::new(inner), word));
        }
        ExprFinish::Maximum => {
            let series = pop_series(series_results);
            val_results.push(MatchValue::Maximum(series));
        }
        ExprFinish::DistinctCount => {
            let series = pop_series(series_results);
            val_results.push(MatchValue::DistinctCount(series));
        }
        ExprFinish::FirstInFile => {
            let inner = pop_val(val_results);
            val_results.push(MatchValue::FirstInFile(Box::new(inner)));
        }
        ExprFinish::PrevInFile => {
            let inner = pop_val(val_results);
            val_results.push(MatchValue::PrevInFile(Box::new(inner)));
        }
        ExprFinish::PriorCountInFile => {
            let inner = pop_val(val_results);
            val_results.push(MatchValue::PriorCountInFile(Box::new(inner)));
        }
        ExprFinish::CountInFile => {
            let inner = pop_val(val_results);
            val_results.push(MatchValue::CountInFile(Box::new(inner)));
        }
        ExprFinish::Add => {
            let rhs = pop_val(val_results);
            let lhs = pop_val(val_results);
            val_results.push(MatchValue::Add(Box::new(lhs), Box::new(rhs)));
        }
        ExprFinish::Subtract => {
            let rhs = pop_val(val_results);
            let lhs = pop_val(val_results);
            val_results.push(MatchValue::Subtract(Box::new(lhs), Box::new(rhs)));
        }
        ExprFinish::SeriesDiff => {
            let rhs = pop_series(series_results);
            let lhs = pop_series(series_results);
            series_results.push(Series::Difference(Box::new(lhs), Box::new(rhs)));
        }
        ExprFinish::SeriesPriorMax => {
            let rhs = pop_series(series_results);
            let lhs = pop_series(series_results);
            series_results.push(Series::PriorMax(Box::new(lhs), Box::new(rhs)));
        }
        ExprFinish::SeriesValue => {
            let inner = pop_val(val_results);
            series_results.push(Series::Value(Box::new(inner)));
        }
    }
}

/// Schedule child steps for a compound `MatchValue`.
fn schedule_compound_val<'a>(val: &'a MatchValue, work: &mut Vec<ExprCloneStep<'a>>) {
    match val {
        MatchValue::Tuple(items) => {
            work.push(ExprCloneStep::Finish(ExprFinish::Tuple(items.len())));
            work.extend(items.iter().rev().map(ExprCloneStep::EnterVal));
        }
        MatchValue::StripPrefix(inner, text) => {
            work.push(ExprCloneStep::Finish(ExprFinish::StripPrefix(text.clone())));
            work.push(ExprCloneStep::EnterVal(inner));
        }
        MatchValue::StripSuffix(inner, text) => {
            work.push(ExprCloneStep::Finish(ExprFinish::StripSuffix(text.clone())));
            work.push(ExprCloneStep::EnterVal(inner));
        }
        MatchValue::Concat(lhs, rhs) => {
            work.push(ExprCloneStep::Finish(ExprFinish::Concat));
            work.push(ExprCloneStep::EnterVal(rhs));
            work.push(ExprCloneStep::EnterVal(lhs));
        }
        MatchValue::Lower(inner) => {
            work.push(ExprCloneStep::Finish(ExprFinish::Lower));
            work.push(ExprCloneStep::EnterVal(inner));
        }
        MatchValue::NaturalKey(inner) => {
            work.push(ExprCloneStep::Finish(ExprFinish::NaturalKey));
            work.push(ExprCloneStep::EnterVal(inner));
        }
        MatchValue::CharLen(inner) => {
            work.push(ExprCloneStep::Finish(ExprFinish::CharLen));
            work.push(ExprCloneStep::EnterVal(inner));
        }
        MatchValue::CountMatches(inner, text) => {
            work.push(ExprCloneStep::Finish(ExprFinish::CountMatches(
                text.clone(),
            )));
            work.push(ExprCloneStep::EnterVal(inner));
        }
        MatchValue::DistinctMatches(inner, text) => {
            work.push(ExprCloneStep::Finish(ExprFinish::DistinctMatches(
                text.clone(),
            )));
            work.push(ExprCloneStep::EnterVal(inner));
        }
        MatchValue::Maximum(series) => {
            work.push(ExprCloneStep::Finish(ExprFinish::Maximum));
            work.push(ExprCloneStep::EnterSeries(series));
        }
        MatchValue::DistinctCount(series) => {
            work.push(ExprCloneStep::Finish(ExprFinish::DistinctCount));
            work.push(ExprCloneStep::EnterSeries(series));
        }
        MatchValue::FirstInFile(inner) => {
            work.push(ExprCloneStep::Finish(ExprFinish::FirstInFile));
            work.push(ExprCloneStep::EnterVal(inner));
        }
        MatchValue::PrevInFile(inner) => {
            work.push(ExprCloneStep::Finish(ExprFinish::PrevInFile));
            work.push(ExprCloneStep::EnterVal(inner));
        }
        MatchValue::PriorCountInFile(inner) => {
            work.push(ExprCloneStep::Finish(ExprFinish::PriorCountInFile));
            work.push(ExprCloneStep::EnterVal(inner));
        }
        MatchValue::CountInFile(inner) => {
            work.push(ExprCloneStep::Finish(ExprFinish::CountInFile));
            work.push(ExprCloneStep::EnterVal(inner));
        }
        MatchValue::Add(lhs, rhs) => {
            work.push(ExprCloneStep::Finish(ExprFinish::Add));
            work.push(ExprCloneStep::EnterVal(rhs));
            work.push(ExprCloneStep::EnterVal(lhs));
        }
        MatchValue::Subtract(lhs, rhs) => {
            work.push(ExprCloneStep::Finish(ExprFinish::Subtract));
            work.push(ExprCloneStep::EnterVal(rhs));
            work.push(ExprCloneStep::EnterVal(lhs));
        }
        MatchValue::Path(_)
        | MatchValue::Bytes(_)
        | MatchValue::ByteSet(_)
        | MatchValue::TupleSet(_)
        | MatchValue::Number(_)
        | MatchValue::Read(..)
        | MatchValue::Between(..)
        | MatchValue::LeadingGap(_)
        | MatchValue::TrailingGap(_)
        | MatchValue::AncestorCount(..)
        | MatchValue::ChildCount(..) => {}
    }
}

/// Run the shared iterative worklist cloning mutually recursive `MatchValue`/`Series` trees.
fn run_expr_clone(
    mut work: Vec<ExprCloneStep<'_>>,
    val_results: &mut Vec<MatchValue>,
    series_results: &mut Vec<Series>,
) {
    while let Some(step) = work.pop() {
        match step {
            ExprCloneStep::EnterVal(val) => match clone_leaf_match_value(val) {
                LeafMatchValue::Leaf(leaf) => val_results.push(leaf),
                LeafMatchValue::Compound => schedule_compound_val(val, &mut work),
            },
            ExprCloneStep::EnterSeries(series) => match series {
                Series::Start(slot) => series_results.push(Series::Start(*slot)),
                Series::Column(slot, prop) => series_results.push(Series::Column(*slot, *prop)),
                Series::Difference(lhs, rhs) => {
                    work.push(ExprCloneStep::Finish(ExprFinish::SeriesDiff));
                    work.push(ExprCloneStep::EnterSeries(rhs));
                    work.push(ExprCloneStep::EnterSeries(lhs));
                }
                Series::PriorMax(lhs, rhs) => {
                    work.push(ExprCloneStep::Finish(ExprFinish::SeriesPriorMax));
                    work.push(ExprCloneStep::EnterSeries(rhs));
                    work.push(ExprCloneStep::EnterSeries(lhs));
                }
                Series::Value(inner) => {
                    work.push(ExprCloneStep::Finish(ExprFinish::SeriesValue));
                    work.push(ExprCloneStep::EnterVal(inner));
                }
            },
            ExprCloneStep::Finish(frame) => {
                finish_expr_frame(frame, val_results, series_results);
            }
        }
    }
}

impl Clone for MatchValue {
    fn clone(&self) -> Self {
        if let LeafMatchValue::Leaf(leaf) = clone_leaf_match_value(self) {
            return leaf;
        }
        let mut val_results = Vec::new();
        let mut series_results = Vec::new();
        run_expr_clone(
            vec![ExprCloneStep::EnterVal(self)],
            &mut val_results,
            &mut series_results,
        );
        pop_val(&mut val_results)
    }
}

impl Clone for Series {
    fn clone(&self) -> Self {
        match self {
            Self::Start(slot) => Self::Start(*slot),
            Self::Column(slot, prop) => Self::Column(*slot, *prop),
            Self::Difference(..) | Self::PriorMax(..) | Self::Value(_) => {
                let mut val_results = Vec::new();
                let mut series_results = Vec::new();
                run_expr_clone(
                    vec![ExprCloneStep::EnterSeries(self)],
                    &mut val_results,
                    &mut series_results,
                );
                pop_series(&mut series_results)
            }
        }
    }
}
