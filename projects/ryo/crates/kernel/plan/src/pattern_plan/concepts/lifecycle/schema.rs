//! Stack-independent iterative `Clone` and `Drop` implementations for recursive `pattern_plan` types.

use crate::pattern_plan::concepts::expanded_shape::schema::{
    ExpandedBuildFrame, ExpandedEdge, ExpandedPattern,
};
use crate::pattern_plan::concepts::lifecycle_frames::schema::{
    BinarySeriesFrame, BinaryValFrame, DropWorkItem, MatchBuildFrame, MatchValueCloneStep,
    SeriesWrapFrame, UnaryValBuild, UnaryValFrame, UnpackedDrop,
};
use crate::pattern_plan::types::{MatchValue, Series, StructuralEdge, StructuralMatch};
use ryo_relations::cells::types::Integer;
use ryo_relations::table::types::Count;
use std::mem;

/// Worklist step for iterative `StructuralMatch::clone`.
enum MatchCloneWork<'a> {
    /// Visit a shape node and schedule its children.
    Visit(&'a StructuralMatch),
    /// Pop cloned child targets and attach them to the parent shell.
    Finish(MatchBuildFrame),
}

/// Worklist step for iterative `ExpandedPattern::clone`.
enum ExpandedCloneWork<'a> {
    /// Visit an expanded pattern node and schedule its children.
    Visit(&'a ExpandedPattern),
    /// Pop cloned child targets and attach them to the parent shell.
    Finish(ExpandedBuildFrame),
}

/// Unified post-order worklist item for mutual `MatchValue` <-> `Series` iterative cloning.
enum CloneWork<'a> {
    /// Visit a `MatchValue` node.
    VisitVal(&'a MatchValue),
    /// Visit a `Series` node.
    VisitSeries(&'a Series),
    /// Wrap the top cloned `MatchValue` with a unary constructor.
    MakeUnaryVal(UnaryValFrame),
    /// Combine the top two cloned `MatchValue`s with a binary constructor.
    MakeBinaryVal(BinaryValFrame),
    /// Collect the top `usize` cloned `MatchValue`s into `MatchValue::Tuple`.
    MakeTuple(usize),
    /// Wrap the top cloned `Series` into `MatchValue::Maximum` or `DistinctCount`.
    MakeSeriesWrap(SeriesWrapFrame),
    /// Combine the top two cloned `Series` with a binary constructor.
    MakeBinarySeries(BinarySeriesFrame),
    /// Wrap the top cloned `MatchValue` into `Series::Value`.
    MakeSeriesValue,
}

impl Clone for StructuralEdge {
    fn clone(&self) -> Self {
        Self {
            navigation: self.navigation,
            through: self.through.clone(),
            seal: self.seal,
            key: self.key,
            target: self.target.clone(),
        }
    }
}

impl Clone for StructuralMatch {
    fn clone(&self) -> Self {
        if self.edges.is_empty() {
            return MatchBuildFrame::from(self).shell;
        }
        let mut work = Vec::with_capacity(8_usize);
        let mut out: Vec<Self> = Vec::with_capacity(8_usize);
        work.push(MatchCloneWork::Visit(self));
        while let Some(step) = work.pop() {
            match step {
                MatchCloneWork::Visit(shape) => {
                    let frame = MatchBuildFrame::from(shape);
                    work.push(MatchCloneWork::Finish(frame));
                    work.extend(
                        shape
                            .edges
                            .iter()
                            .rev()
                            .map(|edge| MatchCloneWork::Visit(&edge.target)),
                    );
                }
                MatchCloneWork::Finish(mut frame) => {
                    let start = out.len().saturating_sub(frame.edge_headers.len());
                    frame.shell.edges.extend(
                        frame.edge_headers.into_iter().zip(out.drain(start..)).map(
                            |(header, target)| StructuralEdge {
                                navigation: header.navigation,
                                through: header.through,
                                seal: header.seal,
                                key: header.key,
                                target,
                            },
                        ),
                    );
                    out.push(frame.shell);
                }
            }
        }
        match out.pop() {
            Some(built) => built,
            None => MatchBuildFrame::from(self).shell,
        }
    }
}

impl Clone for ExpandedEdge {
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

impl Clone for ExpandedPattern {
    fn clone(&self) -> Self {
        if self.edges.is_empty() {
            return ExpandedBuildFrame::from(self).shell;
        }
        let mut work = Vec::with_capacity(8_usize);
        let mut out: Vec<Self> = Vec::with_capacity(8_usize);
        work.push(ExpandedCloneWork::Visit(self));
        while let Some(step) = work.pop() {
            match step {
                ExpandedCloneWork::Visit(pat) => {
                    let frame = ExpandedBuildFrame::from(pat);
                    work.push(ExpandedCloneWork::Finish(frame));
                    work.extend(
                        pat.edges
                            .iter()
                            .rev()
                            .map(|edge| ExpandedCloneWork::Visit(&edge.target)),
                    );
                }
                ExpandedCloneWork::Finish(mut frame) => {
                    let start = out.len().saturating_sub(frame.edge_headers.len());
                    frame.shell.edges.extend(
                        frame.edge_headers.into_iter().zip(out.drain(start..)).map(
                            |(header, target)| ExpandedEdge {
                                axis: header.axis,
                                through: header.through,
                                seal: header.seal,
                                key: header.key,
                                target,
                            },
                        ),
                    );
                    out.push(frame.shell);
                }
            }
        }
        match out.pop() {
            Some(built) => built,
            None => ExpandedBuildFrame::from(self).shell,
        }
    }
}

impl Clone for MatchValue {
    fn clone(&self) -> Self {
        if let MatchValueCloneStep::Leaf(built) = MatchValueCloneStep::from(self) {
            return built;
        }
        let mut work = Vec::with_capacity(8_usize);
        let mut vals: Vec<Self> = Vec::with_capacity(8_usize);
        let mut series_out: Vec<Series> = Vec::with_capacity(4_usize);
        work.push(CloneWork::VisitVal(self));
        while let Some(step) = work.pop() {
            match step {
                CloneWork::VisitVal(node) => match MatchValueCloneStep::from(node) {
                    MatchValueCloneStep::Leaf(built) => vals.push(built),
                    MatchValueCloneStep::Unary(op, child) => {
                        work.push(CloneWork::MakeUnaryVal(op));
                        work.push(CloneWork::VisitVal(child));
                    }
                    MatchValueCloneStep::Binary(op, lhs, rhs) => {
                        work.push(CloneWork::MakeBinaryVal(op));
                        work.push(CloneWork::VisitVal(rhs));
                        work.push(CloneWork::VisitVal(lhs));
                    }
                    MatchValueCloneStep::Tuple(count, items) => {
                        work.push(CloneWork::MakeTuple(count));
                        work.extend(items.iter().rev().map(CloneWork::VisitVal));
                    }
                    MatchValueCloneStep::SeriesWrap(op, inner) => {
                        work.push(CloneWork::MakeSeriesWrap(op));
                        work.push(CloneWork::VisitSeries(inner));
                    }
                },
                CloneWork::VisitSeries(node) => match node {
                    Series::Start(slot) => series_out.push(Series::Start(*slot)),
                    Series::Column(slot, prop) => series_out.push(Series::Column(*slot, *prop)),
                    Series::Difference(lhs, rhs) => {
                        work.push(CloneWork::MakeBinarySeries(BinarySeriesFrame::Difference));
                        work.push(CloneWork::VisitSeries(rhs));
                        work.push(CloneWork::VisitSeries(lhs));
                    }
                    Series::PriorMax(lhs, rhs) => {
                        work.push(CloneWork::MakeBinarySeries(BinarySeriesFrame::PriorMax));
                        work.push(CloneWork::VisitSeries(rhs));
                        work.push(CloneWork::VisitSeries(lhs));
                    }
                    Series::Value(inner) => {
                        work.push(CloneWork::MakeSeriesValue);
                        work.push(CloneWork::VisitVal(inner));
                    }
                },
                CloneWork::MakeUnaryVal(op) => {
                    if let Some(inner) = vals.pop() {
                        vals.push(Self::from(UnaryValBuild { op, inner }));
                    }
                }
                CloneWork::MakeBinaryVal(op) => {
                    if let (Some(rhs), Some(lhs)) = (vals.pop(), vals.pop()) {
                        vals.push(match op {
                            BinaryValFrame::Concat => Self::Concat(Box::new(lhs), Box::new(rhs)),
                            BinaryValFrame::Add => Self::Add(Box::new(lhs), Box::new(rhs)),
                            BinaryValFrame::Subtract => {
                                Self::Subtract(Box::new(lhs), Box::new(rhs))
                            }
                        });
                    }
                }
                CloneWork::MakeTuple(count) => {
                    let base = vals.len().saturating_sub(count);
                    let items = vals.split_off(base);
                    vals.push(Self::Tuple(items));
                }
                CloneWork::MakeSeriesWrap(op) => {
                    if let Some(inner) = series_out.pop() {
                        vals.push(match op {
                            SeriesWrapFrame::Maximum => Self::Maximum(inner),
                            SeriesWrapFrame::DistinctCount => Self::DistinctCount(inner),
                        });
                    }
                }
                CloneWork::MakeBinarySeries(op) => {
                    if let (Some(rhs), Some(lhs)) = (series_out.pop(), series_out.pop()) {
                        series_out.push(match op {
                            BinarySeriesFrame::Difference => {
                                Series::Difference(Box::new(lhs), Box::new(rhs))
                            }
                            BinarySeriesFrame::PriorMax => {
                                Series::PriorMax(Box::new(lhs), Box::new(rhs))
                            }
                        });
                    }
                }
                CloneWork::MakeSeriesValue => {
                    if let Some(inner) = vals.pop() {
                        series_out.push(Series::Value(Box::new(inner)));
                    }
                }
            }
        }
        match vals.pop() {
            Some(built) => built,
            None => Self::Number(Integer::from(0_i64)),
        }
    }
}

impl Clone for Series {
    fn clone(&self) -> Self {
        match self {
            Self::Start(slot) => return Self::Start(*slot),
            Self::Column(slot, prop) => return Self::Column(*slot, *prop),
            Self::Difference(..) | Self::PriorMax(..) | Self::Value(_) => {}
        }
        let mut work = Vec::with_capacity(8_usize);
        let mut vals: Vec<MatchValue> = Vec::with_capacity(4_usize);
        let mut series_out: Vec<Self> = Vec::with_capacity(8_usize);
        work.push(CloneWork::VisitSeries(self));
        while let Some(step) = work.pop() {
            match step {
                CloneWork::VisitVal(node) => match MatchValueCloneStep::from(node) {
                    MatchValueCloneStep::Leaf(built) => vals.push(built),
                    MatchValueCloneStep::Unary(op, child) => {
                        work.push(CloneWork::MakeUnaryVal(op));
                        work.push(CloneWork::VisitVal(child));
                    }
                    MatchValueCloneStep::Binary(op, lhs, rhs) => {
                        work.push(CloneWork::MakeBinaryVal(op));
                        work.push(CloneWork::VisitVal(rhs));
                        work.push(CloneWork::VisitVal(lhs));
                    }
                    MatchValueCloneStep::Tuple(count, items) => {
                        work.push(CloneWork::MakeTuple(count));
                        work.extend(items.iter().rev().map(CloneWork::VisitVal));
                    }
                    MatchValueCloneStep::SeriesWrap(op, inner) => {
                        work.push(CloneWork::MakeSeriesWrap(op));
                        work.push(CloneWork::VisitSeries(inner));
                    }
                },
                CloneWork::VisitSeries(node) => match node {
                    Self::Start(slot) => series_out.push(Self::Start(*slot)),
                    Self::Column(slot, prop) => series_out.push(Self::Column(*slot, *prop)),
                    Self::Difference(lhs, rhs) => {
                        work.push(CloneWork::MakeBinarySeries(BinarySeriesFrame::Difference));
                        work.push(CloneWork::VisitSeries(rhs));
                        work.push(CloneWork::VisitSeries(lhs));
                    }
                    Self::PriorMax(lhs, rhs) => {
                        work.push(CloneWork::MakeBinarySeries(BinarySeriesFrame::PriorMax));
                        work.push(CloneWork::VisitSeries(rhs));
                        work.push(CloneWork::VisitSeries(lhs));
                    }
                    Self::Value(inner) => {
                        work.push(CloneWork::MakeSeriesValue);
                        work.push(CloneWork::VisitVal(inner));
                    }
                },
                CloneWork::MakeUnaryVal(op) => {
                    if let Some(inner) = vals.pop() {
                        vals.push(MatchValue::from(UnaryValBuild { op, inner }));
                    }
                }
                CloneWork::MakeBinaryVal(op) => {
                    if let (Some(rhs), Some(lhs)) = (vals.pop(), vals.pop()) {
                        vals.push(match op {
                            BinaryValFrame::Concat => {
                                MatchValue::Concat(Box::new(lhs), Box::new(rhs))
                            }
                            BinaryValFrame::Add => MatchValue::Add(Box::new(lhs), Box::new(rhs)),
                            BinaryValFrame::Subtract => {
                                MatchValue::Subtract(Box::new(lhs), Box::new(rhs))
                            }
                        });
                    }
                }
                CloneWork::MakeTuple(count) => {
                    let base = vals.len().saturating_sub(count);
                    let items = vals.split_off(base);
                    vals.push(MatchValue::Tuple(items));
                }
                CloneWork::MakeSeriesWrap(op) => {
                    if let Some(inner) = series_out.pop() {
                        vals.push(match op {
                            SeriesWrapFrame::Maximum => MatchValue::Maximum(inner),
                            SeriesWrapFrame::DistinctCount => MatchValue::DistinctCount(inner),
                        });
                    }
                }
                CloneWork::MakeBinarySeries(op) => {
                    if let (Some(rhs), Some(lhs)) = (series_out.pop(), series_out.pop()) {
                        series_out.push(match op {
                            BinarySeriesFrame::Difference => {
                                Self::Difference(Box::new(lhs), Box::new(rhs))
                            }
                            BinarySeriesFrame::PriorMax => {
                                Self::PriorMax(Box::new(lhs), Box::new(rhs))
                            }
                        });
                    }
                }
                CloneWork::MakeSeriesValue => {
                    if let Some(inner) = vals.pop() {
                        series_out.push(Self::Value(Box::new(inner)));
                    }
                }
            }
        }
        match series_out.pop() {
            Some(built) => built,
            None => Self::Start(Count::ZERO),
        }
    }
}

impl Drop for StructuralEdge {
    fn drop(&mut self) {
        if self.target.edges.is_empty() {
            return;
        }
        let mut stack: Vec<Self> = Vec::with_capacity(self.target.edges.len());
        stack.append(&mut self.target.edges);
        while let Some(mut edge) = stack.pop() {
            stack.append(&mut edge.target.edges);
        }
    }
}

impl Drop for StructuralMatch {
    fn drop(&mut self) {
        if self.edges.is_empty() {
            return;
        }
        let mut stack: Vec<StructuralEdge> = Vec::with_capacity(self.edges.len());
        stack.append(&mut self.edges);
        while let Some(mut edge) = stack.pop() {
            stack.append(&mut edge.target.edges);
        }
    }
}

impl Drop for ExpandedEdge {
    fn drop(&mut self) {
        if self.target.edges.is_empty() {
            return;
        }
        let mut stack: Vec<Self> = Vec::with_capacity(self.target.edges.len());
        stack.append(&mut self.target.edges);
        while let Some(mut edge) = stack.pop() {
            stack.append(&mut edge.target.edges);
        }
    }
}

impl Drop for ExpandedPattern {
    fn drop(&mut self) {
        if self.edges.is_empty() {
            return;
        }
        let mut stack: Vec<ExpandedEdge> = Vec::with_capacity(self.edges.len());
        stack.append(&mut self.edges);
        while let Some(mut edge) = stack.pop() {
            stack.append(&mut edge.target.edges);
        }
    }
}

impl Drop for MatchValue {
    fn drop(&mut self) {
        let trivial = match self {
            Self::Tuple(items) => items.is_empty(),
            Self::StripPrefix(inner, _)
            | Self::StripSuffix(inner, _)
            | Self::Lower(inner)
            | Self::NaturalKey(inner)
            | Self::CharLen(inner)
            | Self::CountMatches(inner, _)
            | Self::DistinctMatches(inner, _)
            | Self::FirstInFile(inner)
            | Self::PrevInFile(inner)
            | Self::PriorCountInFile(inner)
            | Self::CountInFile(inner) => matches!(**inner, Self::Number(_)),
            Self::Concat(lhs, rhs) | Self::Add(lhs, rhs) | Self::Subtract(lhs, rhs) => {
                matches!(**lhs, Self::Number(_)) && matches!(**rhs, Self::Number(_))
            }
            Self::Maximum(series) | Self::DistinctCount(series) => {
                matches!(series, Series::Start(_))
            }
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
            | Self::ChildCount(..) => true,
        };
        if trivial {
            return;
        }
        let root = mem::replace(self, Self::Number(Integer::from(0_i64)));
        let mut stack = Vec::with_capacity(8_usize);
        stack.push(DropWorkItem::Value(root));
        while let Some(item) = stack.pop() {
            match UnpackedDrop::from(item) {
                UnpackedDrop::Leaf => {}
                UnpackedDrop::One(child) => stack.push(child),
                UnpackedDrop::Two(first, second) => {
                    stack.push(first);
                    stack.push(second);
                }
                UnpackedDrop::Many(items) => {
                    stack.extend(items.into_iter().map(DropWorkItem::Value));
                }
            }
        }
    }
}

impl Drop for Series {
    fn drop(&mut self) {
        let trivial = match self {
            Self::Difference(lhs, rhs) | Self::PriorMax(lhs, rhs) => {
                matches!(**lhs, Self::Start(_)) && matches!(**rhs, Self::Start(_))
            }
            Self::Value(inner) => matches!(**inner, MatchValue::Number(_)),
            Self::Start(_) | Self::Column(..) => true,
        };
        if trivial {
            return;
        }
        let root = mem::replace(self, Self::Start(Count::ZERO));
        let mut stack = Vec::with_capacity(8_usize);
        stack.push(DropWorkItem::Series(root));
        while let Some(item) = stack.pop() {
            match UnpackedDrop::from(item) {
                UnpackedDrop::Leaf => {}
                UnpackedDrop::One(child) => stack.push(child),
                UnpackedDrop::Two(first, second) => {
                    stack.push(first);
                    stack.push(second);
                }
                UnpackedDrop::Many(items) => {
                    stack.extend(items.into_iter().map(DropWorkItem::Value));
                }
            }
        }
    }
}
