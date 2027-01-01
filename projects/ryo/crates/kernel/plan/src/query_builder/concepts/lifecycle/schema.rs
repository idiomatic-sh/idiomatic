//! Stack-independent total iterative `Clone` and allocation-minimal `Drop` implementations for recursive query-builder anchor and shape types.

use crate::query_builder::concepts::lifecycle_frames::schema::{
    QbCapBuf, QbContextEdgeHeader, QbLineBuildFrame, QbShapeCloneStep, QbShapeRebuild, QbShapeShell,
};
use crate::query_builder::schema::LineEdgeAxis;
use crate::query_builder::schema::{
    AutoAnchor, ComparePredSpec, CompareValueExpr, ContextEdge, FileAnchor, LineAnchor, LineEdge,
    Shape,
};
use crate::query_builder::types::{BranchCount, FactExpr, FactSeries, LiteralText, RegexPattern};
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::hash::{Hash, Hasher};
use std::mem;

/// Continuation frame for total iterative `LineAnchor::clone`.
struct QbLineCloneCont<'a> {
    /// Partially populated cloned line shell.
    shell: LineAnchor,
    /// Axis of the currently descending neighbor edge.
    axis: LineEdgeAxis,
    /// Quantifier seal of the currently descending neighbor edge.
    seal: BranchCount,
    /// Remaining sibling edges after the active child completes.
    rest: &'a [LineEdge],
}

/// Active step for total iterative `LineAnchor::clone`.
enum QbLineCloneStep<'a> {
    /// Descend into `anchor`.
    Visit(&'a LineAnchor),
    /// Return a finished cloned `LineAnchor` to the enclosing continuation.
    Return(LineAnchor),
}

/// Continuation frame for total iterative `Shape::clone`.
struct QbShapeCloneCont<'a> {
    /// Cloned non-recursive shell of the anchor.
    shell: QbShapeShell,
    /// Completed cloned child edges so far.
    done: Vec<ContextEdge>,
    /// Non-recursive header of the currently descending edge.
    current_header: QbContextEdgeHeader,
    /// Remaining sibling edges after the active child completes.
    rest: &'a [ContextEdge],
}

/// Active step for total iterative `Shape::clone`.
enum QbShapeMachineStep<'a> {
    /// Descend into `shape`.
    Visit(&'a Shape),
    /// Return a finished cloned `Shape` to the enclosing continuation.
    Return(Shape),
}

impl Clone for LineEdge {
    fn clone(&self) -> Self {
        Self {
            axis: self.axis,
            seal: self.seal,
            target: Box::new(self.target.as_ref().clone()),
        }
    }
}

impl Clone for LineAnchor {
    fn clone(&self) -> Self {
        if self.edges.is_empty() {
            return QbLineBuildFrame::from(self).shell;
        }
        let mut conts: Vec<QbLineCloneCont<'_>> = Vec::with_capacity(8_usize);
        let mut step = QbLineCloneStep::Visit(self);
        loop {
            step = match step {
                QbLineCloneStep::Visit(anchor) => {
                    let shell = QbLineBuildFrame::from(anchor).shell;
                    if let Some((first, rest)) = anchor.edges.split_first() {
                        conts.push(QbLineCloneCont {
                            shell,
                            axis: first.axis,
                            seal: first.seal,
                            rest,
                        });
                        QbLineCloneStep::Visit(first.target.as_ref())
                    } else {
                        QbLineCloneStep::Return(shell)
                    }
                }
                QbLineCloneStep::Return(built) => {
                    let Some(mut cont) = conts.pop() else {
                        return built;
                    };
                    cont.shell.edges.push(LineEdge {
                        axis: cont.axis,
                        seal: cont.seal,
                        target: Box::new(built),
                    });
                    if let Some((next, tail)) = cont.rest.split_first() {
                        conts.push(QbLineCloneCont {
                            shell: cont.shell,
                            axis: next.axis,
                            seal: next.seal,
                            rest: tail,
                        });
                        QbLineCloneStep::Visit(next.target.as_ref())
                    } else {
                        QbLineCloneStep::Return(cont.shell)
                    }
                }
            };
        }
    }
}

impl Clone for ContextEdge {
    fn clone(&self) -> Self {
        Self {
            axis: self.axis.clone(),
            path: self.path.clone(),
            seal: self.seal,
            key: self.key.clone(),
            target: self.target.clone(),
        }
    }
}

impl Clone for Shape {
    fn clone(&self) -> Self {
        match self {
            Self::Auto(a) if a.auto_edges.is_empty() => {
                return Self::Auto(Box::new(a.as_ref().clone()));
            }
            Self::File(a) if a.edges.is_empty() => {
                return Self::File(Box::new(a.as_ref().clone()));
            }
            Self::Line(a) => return Self::Line(Box::new(a.as_ref().clone())),
            Self::Auto(_) | Self::File(_) => {}
        }
        let mut conts: Vec<QbShapeCloneCont<'_>> = Vec::with_capacity(8_usize);
        let mut step = QbShapeMachineStep::Visit(self);
        loop {
            step = match step {
                QbShapeMachineStep::Visit(shape) => match QbShapeCloneStep::from(shape) {
                    QbShapeCloneStep::Line(built) => QbShapeMachineStep::Return(built),
                    QbShapeCloneStep::Anchor(frame, edges) => {
                        if let Some((first, rest)) = edges.split_first() {
                            conts.push(QbShapeCloneCont {
                                shell: frame.shell,
                                done: QbCapBuf::from(edges.len()).0,
                                current_header: QbContextEdgeHeader::from(first),
                                rest,
                            });
                            QbShapeMachineStep::Visit(&first.target)
                        } else {
                            QbShapeMachineStep::Return(Self::from(QbShapeRebuild(
                                frame.shell,
                                QbCapBuf::from(0_usize).0,
                            )))
                        }
                    }
                },
                QbShapeMachineStep::Return(built) => {
                    let Some(mut cont) = conts.pop() else {
                        return built;
                    };
                    cont.done.push(ContextEdge {
                        axis: cont.current_header.axis,
                        path: cont.current_header.path,
                        seal: cont.current_header.seal,
                        key: cont.current_header.key,
                        target: built,
                    });
                    if let Some((next, tail)) = cont.rest.split_first() {
                        conts.push(QbShapeCloneCont {
                            shell: cont.shell,
                            done: cont.done,
                            current_header: QbContextEdgeHeader::from(next),
                            rest: tail,
                        });
                        QbShapeMachineStep::Visit(&next.target)
                    } else {
                        QbShapeMachineStep::Return(Self::from(QbShapeRebuild(
                            cont.shell, cont.done,
                        )))
                    }
                }
            };
        }
    }
}

impl Clone for AutoAnchor {
    fn clone(&self) -> Self {
        Self {
            auto_kinds: self.auto_kinds.clone(),
            auto_tests: Vec::from(self.auto_tests.as_slice()),
            auto_edges: self.auto_edges.iter().cloned().collect(),
            auto_bind: self.auto_bind.clone(),
        }
    }
}

impl Clone for FileAnchor {
    fn clone(&self) -> Self {
        Self {
            tests: Vec::from(self.tests.as_slice()),
            edges: self.edges.iter().cloned().collect(),
            bind: self.bind.clone(),
        }
    }
}

impl Drop for LineEdge {
    fn drop(&mut self) {
        if self.target.edges.is_empty() {
            return;
        }
        let mut stack: Vec<Self> = mem::take(&mut self.target.edges);
        while let Some(mut edge) = stack.pop() {
            if !edge.target.edges.is_empty() {
                stack.append(&mut edge.target.edges);
            }
        }
    }
}

impl Drop for LineAnchor {
    fn drop(&mut self) {
        if self.edges.is_empty() {
            return;
        }
        let mut stack: Vec<LineEdge> = mem::take(&mut self.edges);
        while let Some(mut edge) = stack.pop() {
            if !edge.target.edges.is_empty() {
                stack.append(&mut edge.target.edges);
            }
        }
    }
}

impl Drop for ContextEdge {
    fn drop(&mut self) {
        let mut stack: Vec<Self> = match &mut self.target {
            Shape::Auto(a) if !a.auto_edges.is_empty() => mem::take(&mut a.auto_edges),
            Shape::File(a) if !a.edges.is_empty() => mem::take(&mut a.edges),
            Shape::Auto(_) | Shape::File(_) | Shape::Line(_) => return,
        };
        while let Some(mut edge) = stack.pop() {
            match &mut edge.target {
                Shape::Auto(a) if !a.auto_edges.is_empty() => stack.append(&mut a.auto_edges),
                Shape::File(a) if !a.edges.is_empty() => stack.append(&mut a.edges),
                Shape::Auto(_) | Shape::File(_) | Shape::Line(_) => {}
            }
        }
    }
}

impl Drop for AutoAnchor {
    fn drop(&mut self) {
        if self.auto_edges.is_empty() {
            return;
        }
        let mut stack: Vec<ContextEdge> = mem::take(&mut self.auto_edges);
        while let Some(mut edge) = stack.pop() {
            match &mut edge.target {
                Shape::Auto(a) if !a.auto_edges.is_empty() => stack.append(&mut a.auto_edges),
                Shape::File(a) if !a.edges.is_empty() => stack.append(&mut a.edges),
                Shape::Auto(_) | Shape::File(_) | Shape::Line(_) => {}
            }
        }
    }
}

impl Drop for FileAnchor {
    fn drop(&mut self) {
        if self.edges.is_empty() {
            return;
        }
        let mut stack: Vec<ContextEdge> = mem::take(&mut self.edges);
        while let Some(mut edge) = stack.pop() {
            match &mut edge.target {
                Shape::Auto(a) if !a.auto_edges.is_empty() => stack.append(&mut a.auto_edges),
                Shape::File(a) if !a.edges.is_empty() => stack.append(&mut a.edges),
                Shape::Auto(_) | Shape::File(_) | Shape::Line(_) => {}
            }
        }
    }
}

impl Drop for Shape {
    fn drop(&mut self) {
        let mut stack: Vec<ContextEdge> = match self {
            Self::Auto(a) if !a.auto_edges.is_empty() => mem::take(&mut a.auto_edges),
            Self::File(a) if !a.edges.is_empty() => mem::take(&mut a.edges),
            Self::Line(a) => {
                if !a.edges.is_empty() {
                    let mut line_stack = mem::take(&mut a.edges);
                    while let Some(mut edge) = line_stack.pop() {
                        if !edge.target.edges.is_empty() {
                            line_stack.append(&mut edge.target.edges);
                        }
                    }
                }
                return;
            }
            Self::Auto(_) | Self::File(_) => return,
        };
        while let Some(mut edge) = stack.pop() {
            match &mut edge.target {
                Self::Auto(a) if !a.auto_edges.is_empty() => stack.append(&mut a.auto_edges),
                Self::File(a) if !a.edges.is_empty() => stack.append(&mut a.edges),
                Self::Auto(_) | Self::File(_) | Self::Line(_) => {}
            }
        }
    }
}

/// Work item for total iterative stack-safe `Hash` over `FactExpr` and `FactSeries`.
enum FactHashItem<'a> {
    /// Hash one `FactExpr` node.
    Expr(&'a FactExpr),
    /// Hash one `FactSeries` node.
    Series(&'a FactSeries),
}

impl Hash for FactHashItem<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let mut stack = vec![match self {
            Self::Expr(expr) => Self::Expr(expr),
            Self::Series(series) => Self::Series(series),
        }];
        while let Some(item) = stack.pop() {
            match item {
                Self::Expr(expr) => {
                    mem::discriminant(expr).hash(state);
                    match expr {
                        FactExpr::Path(q) => q.hash(state),
                        FactExpr::Text(t) => t.hash(state),
                        FactExpr::TextSet(s) => s.hash(state),
                        FactExpr::Tuple(items) => {
                            items.len().hash(state);
                            stack.extend(items.iter().rev().map(Self::Expr));
                        }
                        FactExpr::TupleSet(rows) => rows.hash(state),
                        FactExpr::Number(n) => n.hash(state),
                        FactExpr::Read(cap, prop) => {
                            cap.hash(state);
                            prop.hash(state);
                        }
                        FactExpr::Between(a, b) => {
                            a.hash(state);
                            b.hash(state);
                        }
                        FactExpr::LeadingGap(c) | FactExpr::TrailingGap(c) => c.hash(state),
                        FactExpr::StripPrefix(inner, lit) | FactExpr::StripSuffix(inner, lit) => {
                            lit.hash(state);
                            stack.push(Self::Expr(inner));
                        }
                        FactExpr::Concat(l, r) | FactExpr::Add(l, r) | FactExpr::Subtract(l, r) => {
                            stack.push(Self::Expr(r));
                            stack.push(Self::Expr(l));
                        }
                        FactExpr::Lower(inner)
                        | FactExpr::NaturalKey(inner)
                        | FactExpr::CharLen(inner)
                        | FactExpr::FirstInFile(inner)
                        | FactExpr::PrevInFile(inner)
                        | FactExpr::PriorCountInFile(inner)
                        | FactExpr::CountInFile(inner) => stack.push(Self::Expr(inner)),
                        FactExpr::CountMatches(inner, pat)
                        | FactExpr::DistinctMatches(inner, pat) => {
                            pat.hash(state);
                            stack.push(Self::Expr(inner));
                        }
                        FactExpr::AncestorCount(c, kinds) | FactExpr::ChildCount(c, kinds) => {
                            c.hash(state);
                            kinds.hash(state);
                        }
                        FactExpr::Maximum(series) | FactExpr::DistinctCount(series) => {
                            stack.push(Self::Series(series));
                        }
                    }
                }
                Self::Series(series) => {
                    mem::discriminant(series).hash(state);
                    match series {
                        FactSeries::Start(cap) => cap.hash(state),
                        FactSeries::Column(cap, prop) => {
                            cap.hash(state);
                            prop.hash(state);
                        }
                        FactSeries::Difference(l, r) | FactSeries::PriorMax(l, r) => {
                            stack.push(Self::Series(r));
                            stack.push(Self::Series(l));
                        }
                        FactSeries::Value(inner) => stack.push(Self::Expr(inner)),
                    }
                }
            }
        }
    }
}

impl Hash for FactExpr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        FactHashItem::Expr(self).hash(state);
    }
}

impl Hash for FactSeries {
    fn hash<H: Hasher>(&self, state: &mut H) {
        FactHashItem::Series(self).hash(state);
    }
}

/// Borrowed node wrapper for total iterative stack-safe `PartialEq` over `FactExpr` and `FactSeries`.
enum FactEqRef<'a> {
    /// Borrowed `FactExpr` node.
    Expr(&'a FactExpr),
    /// Borrowed `FactSeries` node.
    Series(&'a FactSeries),
}

impl PartialEq for FactEqRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        let mut stack = vec![(
            match *self {
                Self::Expr(e) => Self::Expr(e),
                Self::Series(s) => Self::Series(s),
            },
            match *other {
                Self::Expr(e) => Self::Expr(e),
                Self::Series(s) => Self::Series(s),
            },
        )];
        while let Some(pair) = stack.pop() {
            match pair {
                (Self::Expr(lhs), Self::Expr(rhs)) => match (lhs, rhs) {
                    (FactExpr::Path(a), FactExpr::Path(b)) if a == b => {}
                    (FactExpr::Text(a), FactExpr::Text(b)) if a == b => {}
                    (FactExpr::TextSet(a), FactExpr::TextSet(b)) if a == b => {}
                    (FactExpr::TupleSet(a), FactExpr::TupleSet(b)) if a == b => {}
                    (FactExpr::Number(a), FactExpr::Number(b)) if a == b => {}
                    (FactExpr::Read(ca, pa), FactExpr::Read(cb, pb)) if ca == cb && pa == pb => {}
                    (FactExpr::Between(a1, a2), FactExpr::Between(b1, b2))
                        if a1 == b1 && a2 == b2 => {}
                    (FactExpr::LeadingGap(a), FactExpr::LeadingGap(b))
                    | (FactExpr::TrailingGap(a), FactExpr::TrailingGap(b))
                        if a == b => {}
                    (FactExpr::AncestorCount(ca, ka), FactExpr::AncestorCount(cb, kb))
                    | (FactExpr::ChildCount(ca, ka), FactExpr::ChildCount(cb, kb))
                        if ca == cb && ka == kb => {}
                    (FactExpr::Tuple(a), FactExpr::Tuple(b)) if a.len() == b.len() => {
                        stack.extend(
                            a.iter()
                                .zip(b.iter())
                                .rev()
                                .map(|(x, y)| (Self::Expr(x), Self::Expr(y))),
                        );
                    }
                    (FactExpr::StripPrefix(a, la), FactExpr::StripPrefix(b, lb))
                    | (FactExpr::StripSuffix(a, la), FactExpr::StripSuffix(b, lb))
                        if la == lb =>
                    {
                        stack.push((Self::Expr(a), Self::Expr(b)));
                    }
                    (FactExpr::Concat(a1, a2), FactExpr::Concat(b1, b2))
                    | (FactExpr::Add(a1, a2), FactExpr::Add(b1, b2))
                    | (FactExpr::Subtract(a1, a2), FactExpr::Subtract(b1, b2)) => {
                        stack.push((Self::Expr(a2), Self::Expr(b2)));
                        stack.push((Self::Expr(a1), Self::Expr(b1)));
                    }
                    (FactExpr::Lower(a), FactExpr::Lower(b))
                    | (FactExpr::NaturalKey(a), FactExpr::NaturalKey(b))
                    | (FactExpr::CharLen(a), FactExpr::CharLen(b))
                    | (FactExpr::FirstInFile(a), FactExpr::FirstInFile(b))
                    | (FactExpr::PrevInFile(a), FactExpr::PrevInFile(b))
                    | (FactExpr::PriorCountInFile(a), FactExpr::PriorCountInFile(b))
                    | (FactExpr::CountInFile(a), FactExpr::CountInFile(b)) => {
                        stack.push((Self::Expr(a), Self::Expr(b)));
                    }
                    (FactExpr::CountMatches(a, pa), FactExpr::CountMatches(b, pb))
                    | (FactExpr::DistinctMatches(a, pa), FactExpr::DistinctMatches(b, pb))
                        if pa == pb =>
                    {
                        stack.push((Self::Expr(a), Self::Expr(b)));
                    }
                    (FactExpr::Maximum(a), FactExpr::Maximum(b))
                    | (FactExpr::DistinctCount(a), FactExpr::DistinctCount(b)) => {
                        stack.push((Self::Series(a), Self::Series(b)));
                    }
                    _ => return false,
                },
                (Self::Series(lhs), Self::Series(rhs)) => match (lhs, rhs) {
                    (FactSeries::Start(a), FactSeries::Start(b)) if a == b => {}
                    (FactSeries::Column(ca, pa), FactSeries::Column(cb, pb))
                        if ca == cb && pa == pb => {}
                    (FactSeries::Difference(a1, a2), FactSeries::Difference(b1, b2))
                    | (FactSeries::PriorMax(a1, a2), FactSeries::PriorMax(b1, b2)) => {
                        stack.push((Self::Series(a2), Self::Series(b2)));
                        stack.push((Self::Series(a1), Self::Series(b1)));
                    }
                    (FactSeries::Value(a), FactSeries::Value(b)) => {
                        stack.push((Self::Expr(a), Self::Expr(b)));
                    }
                    _ => return false,
                },
                _ => return false,
            }
        }
        true
    }
}

impl PartialEq for FactExpr {
    fn eq(&self, other: &Self) -> bool {
        FactEqRef::Expr(self) == FactEqRef::Expr(other)
    }
}

impl PartialEq for FactSeries {
    fn eq(&self, other: &Self) -> bool {
        FactEqRef::Series(self) == FactEqRef::Series(other)
    }
}

/// Work item for total iterative stack-safe `Debug` over `FactExpr` and `FactSeries`.
enum FactDebugStep<'a> {
    /// Format one `FactExpr` node.
    Expr(&'a FactExpr),
    /// Format one `FactSeries` node.
    Series(&'a FactSeries),
    /// Write literal delimiter text.
    Text(&'static str),
    /// Format one literal text leaf.
    Lit(&'a LiteralText),
    /// Format one regex pattern leaf.
    Regex(&'a RegexPattern),
}

impl Debug for FactDebugStep<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let mut stack = vec![match self {
            Self::Expr(expr) => Self::Expr(expr),
            Self::Series(series) => Self::Series(series),
            Self::Text(text) => Self::Text(text),
            Self::Lit(lit) => Self::Lit(lit),
            Self::Regex(pat) => Self::Regex(pat),
        }];
        while let Some(step) = stack.pop() {
            match step {
                Self::Text(text) => f.write_str(text)?,
                Self::Lit(lit) => lit.fmt(f)?,
                Self::Regex(pat) => pat.fmt(f)?,
                Self::Expr(expr) => match expr {
                    FactExpr::Path(q) => write!(f, "Path({q:?})")?,
                    FactExpr::Text(t) => write!(f, "Text({t:?})")?,
                    FactExpr::TextSet(s) => write!(f, "TextSet({s:?})")?,
                    FactExpr::TupleSet(rows) => write!(f, "TupleSet({rows:?})")?,
                    FactExpr::Number(n) => write!(f, "Number({n:?})")?,
                    FactExpr::Read(c, p) => write!(f, "Read({c:?}, {p:?})")?,
                    FactExpr::Between(a, b) => write!(f, "Between({a:?}, {b:?})")?,
                    FactExpr::LeadingGap(c) => write!(f, "LeadingGap({c:?})")?,
                    FactExpr::TrailingGap(c) => write!(f, "TrailingGap({c:?})")?,
                    FactExpr::AncestorCount(c, k) => write!(f, "AncestorCount({c:?}, {k:?})")?,
                    FactExpr::ChildCount(c, k) => write!(f, "ChildCount({c:?}, {k:?})")?,
                    FactExpr::Tuple(items) => {
                        f.write_str("Tuple([")?;
                        stack.push(Self::Text("])"));
                        let last = items.len().saturating_sub(1_usize);
                        stack.extend(items.iter().enumerate().rev().flat_map(|(idx, item)| {
                            let sep = if idx < last {
                                Some(Self::Text(", "))
                            } else {
                                None
                            };
                            sep.into_iter().chain(std::iter::once(Self::Expr(item)))
                        }));
                    }
                    FactExpr::StripPrefix(inner, lit) | FactExpr::StripSuffix(inner, lit) => {
                        let name = if matches!(expr, FactExpr::StripPrefix(..)) {
                            "StripPrefix("
                        } else {
                            "StripSuffix("
                        };
                        f.write_str(name)?;
                        stack.push(Self::Text(")"));
                        stack.push(Self::Lit(lit));
                        stack.push(Self::Text(", "));
                        stack.push(Self::Expr(inner));
                    }
                    FactExpr::CountMatches(inner, pat) | FactExpr::DistinctMatches(inner, pat) => {
                        let name = if matches!(expr, FactExpr::CountMatches(..)) {
                            "CountMatches("
                        } else {
                            "DistinctMatches("
                        };
                        f.write_str(name)?;
                        stack.push(Self::Text(")"));
                        stack.push(Self::Regex(pat));
                        stack.push(Self::Text(", "));
                        stack.push(Self::Expr(inner));
                    }
                    FactExpr::Concat(l, r) | FactExpr::Add(l, r) | FactExpr::Subtract(l, r) => {
                        let name = if matches!(expr, FactExpr::Concat(..)) {
                            "Concat("
                        } else if matches!(expr, FactExpr::Add(..)) {
                            "Add("
                        } else {
                            "Subtract("
                        };
                        f.write_str(name)?;
                        stack.push(Self::Text(")"));
                        stack.push(Self::Expr(r));
                        stack.push(Self::Text(", "));
                        stack.push(Self::Expr(l));
                    }
                    FactExpr::Lower(inner)
                    | FactExpr::NaturalKey(inner)
                    | FactExpr::CharLen(inner)
                    | FactExpr::FirstInFile(inner)
                    | FactExpr::PrevInFile(inner)
                    | FactExpr::PriorCountInFile(inner)
                    | FactExpr::CountInFile(inner) => {
                        let name = if matches!(expr, FactExpr::Lower(..)) {
                            "Lower("
                        } else if matches!(expr, FactExpr::NaturalKey(..)) {
                            "NaturalKey("
                        } else if matches!(expr, FactExpr::CharLen(..)) {
                            "CharLen("
                        } else if matches!(expr, FactExpr::FirstInFile(..)) {
                            "FirstInFile("
                        } else if matches!(expr, FactExpr::PrevInFile(..)) {
                            "PrevInFile("
                        } else if matches!(expr, FactExpr::PriorCountInFile(..)) {
                            "PriorCountInFile("
                        } else {
                            "CountInFile("
                        };
                        f.write_str(name)?;
                        stack.push(Self::Text(")"));
                        stack.push(Self::Expr(inner));
                    }
                    FactExpr::Maximum(series) | FactExpr::DistinctCount(series) => {
                        let name = if matches!(expr, FactExpr::Maximum(..)) {
                            "Maximum("
                        } else {
                            "DistinctCount("
                        };
                        f.write_str(name)?;
                        stack.push(Self::Text(")"));
                        stack.push(Self::Series(series));
                    }
                },
                Self::Series(series) => match series {
                    FactSeries::Start(cap) => write!(f, "Start({cap:?})")?,
                    FactSeries::Column(c, p) => write!(f, "Column({c:?}, {p:?})")?,
                    FactSeries::Difference(l, r) | FactSeries::PriorMax(l, r) => {
                        let name = if matches!(series, FactSeries::Difference(..)) {
                            "Difference("
                        } else {
                            "PriorMax("
                        };
                        f.write_str(name)?;
                        stack.push(Self::Text(")"));
                        stack.push(Self::Series(r));
                        stack.push(Self::Text(", "));
                        stack.push(Self::Series(l));
                    }
                    FactSeries::Value(inner) => {
                        f.write_str("Value(")?;
                        stack.push(Self::Text(")"));
                        stack.push(Self::Expr(inner));
                    }
                },
            }
        }
        Ok(())
    }
}

impl Debug for FactExpr {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        FactDebugStep::Expr(self).fmt(f)
    }
}

impl Debug for FactSeries {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        FactDebugStep::Series(self).fmt(f)
    }
}

impl Hash for CompareValueExpr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let mut stack = vec![self];
        while let Some(expr) = stack.pop() {
            mem::discriminant(expr).hash(state);
            match expr {
                Self::Column { alias, column } => {
                    alias.hash(state);
                    column.hash(state);
                }
                Self::Text(t) => t.hash(state),
                Self::Number(n) => n.hash(state),
                Self::TextSet(s) => s.hash(state),
                Self::NumberSet(s) => s.hash(state),
                Self::Tuple(items) => {
                    items.len().hash(state);
                    stack.extend(items.iter().rev());
                }
                Self::TupleSet(rows) => rows.hash(state),
                Self::Concat(l, r) | Self::Add(l, r) | Self::Subtract(l, r) => {
                    stack.push(r);
                    stack.push(l);
                }
                Self::Capture(inner, pat) => {
                    pat.hash(state);
                    stack.push(inner);
                }
                Self::Lower(inner) | Self::CharLen(inner) | Self::NaturalKey(inner) => {
                    stack.push(inner);
                }
                Self::StripPrefix(inner, lit) | Self::StripSuffix(inner, lit) => {
                    lit.hash(state);
                    stack.push(inner);
                }
            }
        }
    }
}

impl Hash for ComparePredSpec {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let mut stack = vec![self];
        while let Some(pred) = stack.pop() {
            mem::discriminant(pred).hash(state);
            match pred {
                Self::True => {}
                Self::And(l, r) | Self::Or(l, r) => {
                    stack.push(r);
                    stack.push(l);
                }
                Self::Compare {
                    left,
                    comparison,
                    right,
                } => {
                    left.hash(state);
                    comparison.hash(state);
                    right.hash(state);
                }
                Self::NotExists { binding, predicate } | Self::Exists { binding, predicate } => {
                    binding.hash(state);
                    stack.push(predicate);
                }
                Self::Count {
                    binding,
                    distinct,
                    predicate,
                    comparison,
                    rhs,
                } => {
                    binding.hash(state);
                    distinct.hash(state);
                    comparison.hash(state);
                    rhs.hash(state);
                    stack.push(predicate);
                }
                Self::Cyclic {
                    edge_relation,
                    src_column,
                    dst_column,
                    from_expr,
                    to_expr,
                } => (edge_relation, src_column, dst_column, from_expr, to_expr).hash(state),
                Self::ReachableCount {
                    edge_relation,
                    src_column,
                    dst_column,
                    from_expr,
                    comparison,
                    rhs,
                } => (
                    edge_relation,
                    src_column,
                    dst_column,
                    from_expr,
                    comparison,
                    rhs,
                )
                    .hash(state),
            }
        }
    }
}
