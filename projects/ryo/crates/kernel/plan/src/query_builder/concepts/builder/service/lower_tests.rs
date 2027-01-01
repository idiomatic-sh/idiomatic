//! Pure lowering helpers for Stage-1 inline tests, context paths, and shape frames.

use super::super::super::super::errors::QueryBuildError;
use super::super::super::super::schema::{
    CaptureBinding, ContextEdge, LineAnchor, QueryEdgeKeySpec, Shape,
};
use super::super::super::super::types::WrapperField;
use super::super::super::super::types::{
    BranchCount, ContextAxis, ContextPath, FactProperty, LexicalTest, NodeTest,
};
use super::super::super::super::types::{CaptureName, FileTest, LineScope, OrderComparison};
use super::super::types::{
    AnchorRole, BoundCapture, BuilderPendingEdge, BuilderShapeFrame, BuilderTextSlice,
    ExportedSlot, FrameEdges, LoweredSeal, PendingChild, ScopedMode, SlotTable,
};
use super::{lower_filters, verify};
use crate::pattern_lower::types::ScalarDomain;
use crate::pattern_plan::types::{
    BoundWrapperBranch, BoundWrapperField, CaptureMode, EdgePath, LineSpatialFilter, MatchElement,
    Navigation, Seal, StructuralMatch, StructuralTest, Wrapper,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;

/// Validate compile-time scalar domain compatibility for an inline `Join` test.
fn validate_inline_join_domains(
    other_prop: FactProperty,
    self_prop: FactProperty,
    comparison: OrderComparison,
) -> Result<(), QueryBuildError> {
    let other_domain = lower_filters::fact_property_domain(other_prop);
    let self_domain = lower_filters::fact_property_domain(self_prop);
    if other_domain != self_domain {
        return Err(QueryBuildError::InvalidExpression);
    }
    if other_domain == ScalarDomain::Expression
        && !matches!(
            comparison,
            OrderComparison::Equal | OrderComparison::Unequal
        )
    {
        return Err(QueryBuildError::InvalidExpression);
    }
    Ok(())
}

/// Map `BranchCount` to canonical `LoweredSeal`.
pub(super) fn lower_seal(seal: BranchCount) -> LoweredSeal {
    match seal {
        BranchCount::Exists => LoweredSeal {
            seal: Seal::Exists,
            scoped: ScopedMode::Unscoped,
        },
        BranchCount::First => LoweredSeal {
            seal: Seal::First,
            scoped: ScopedMode::Unscoped,
        },
        BranchCount::Last => LoweredSeal {
            seal: Seal::Last,
            scoped: ScopedMode::Unscoped,
        },
        BranchCount::Absent => LoweredSeal {
            seal: Seal::Absent,
            scoped: ScopedMode::Scoped,
        },
        BranchCount::Count(n) => LoweredSeal {
            seal: Seal::Count(Count(usize::from(n))),
            scoped: ScopedMode::Scoped,
        },
        BranchCount::MoreThan(n) => LoweredSeal {
            seal: Seal::MoreThan(Count(usize::from(n))),
            scoped: ScopedMode::Scoped,
        },
    }
}

/// Lower lexical tests (for `Line`), rejecting duplicate `Capture` regexes, and sort cheapest-first.
pub(super) fn lower_lexical_tests(
    tests: &[LexicalTest],
    table: &SlotTable<'_>,
) -> Result<Vec<StructuralTest>, QueryBuildError> {
    let mut out = Vec::with_capacity(tests.len());
    let mut capture_count = Count::ZERO;
    for test in tests {
        let lowered = match test {
            LexicalTest::Text(lit) => StructuralTest::Source(WordText::from(lit.as_ref())),
            LexicalTest::TextIn(lits) => {
                if lits.is_empty() {
                    return Err(QueryBuildError::InvalidExpression);
                }
                StructuralTest::SourceOneOf(
                    lits.iter().map(|s| WordText::from(s.as_ref())).collect(),
                )
            }
            LexicalTest::TextNotIn(lits) => {
                if lits.is_empty() {
                    return Err(QueryBuildError::InvalidExpression);
                }
                StructuralTest::ExcludeSourceOneOf(
                    lits.iter().map(|s| WordText::from(s.as_ref())).collect(),
                )
            }
            LexicalTest::StartsWith(lit) => {
                StructuralTest::StartsWith(WordText::from(lit.as_ref()))
            }
            LexicalTest::NotStartsWith(lit) => {
                StructuralTest::NotStartsWith(WordText::from(lit.as_ref()))
            }
            LexicalTest::EndsWith(lit) => StructuralTest::EndsWith(WordText::from(lit.as_ref())),
            LexicalTest::NotEndsWith(lit) => {
                StructuralTest::NotEndsWith(WordText::from(lit.as_ref()))
            }
            LexicalTest::Line(line) => {
                let n = usize::from(*line);
                if n == 0_usize {
                    return Err(QueryBuildError::OutOfRange);
                }
                StructuralTest::Line(Count(n))
            }
            LexicalTest::LineHead => StructuralTest::LineHead,
            LexicalTest::Matches(pat) => StructuralTest::Matches(WordText::from(pat.as_ref())),
            LexicalTest::Excludes(pat) => StructuralTest::Excludes(WordText::from(pat.as_ref())),
            LexicalTest::Capture(pat) => {
                capture_count.0 += 1_usize;
                if capture_count.0 > 1_usize {
                    return Err(QueryBuildError::ConflictingCapturePattern);
                }
                StructuralTest::Capture(WordText::from(pat.as_ref()))
            }
            LexicalTest::Fact(fact) => lower_filters::lower_inline_fact(fact)?,
            LexicalTest::Join {
                other,
                other_prop,
                self_prop,
                comparison,
            } => {
                validate_inline_join_domains(*other_prop, *self_prop, *comparison)?;
                let key = BuilderTextSlice(other.as_ref());
                if !table.visible.contains_key(&key) {
                    return Err(QueryBuildError::UnboundCapture(CaptureName::from(
                        other.as_ref(),
                    )));
                }
                let Some(&other_slot) = table.index_by_name.get(&key) else {
                    return Err(QueryBuildError::UnboundCapture(CaptureName::from(
                        other.as_ref(),
                    )));
                };
                StructuralTest::Join {
                    other_slot,
                    other_prop: lower_filters::lower_property(*other_prop),
                    self_prop: lower_filters::lower_property(*self_prop),
                    comparison: lower_filters::lower_order_cmp(*comparison),
                }
            }
        };
        out.push(lowered);
    }
    verify::sort_tests_cheapest_first(out.as_mut_slice());
    Ok(out)
}

/// Lower unified `NodeTest`s validated against the auto-resolved `MatchElement`.
pub(super) fn lower_auto_tests(
    element: MatchElement,
    tests: &[NodeTest],
    table: &SlotTable<'_>,
) -> Result<Vec<StructuralTest>, QueryBuildError> {
    let mut out = Vec::with_capacity(tests.len());
    let mut capture_count = Count::ZERO;
    for test in tests {
        let lowered = match test {
            NodeTest::Tag(kinds) => {
                if element == MatchElement::Token {
                    return Err(QueryBuildError::InvalidStructure);
                }
                StructuralTest::Tag(verify::resolve_kind_list_sorted(
                    table.vocab_index,
                    MatchElement::Element,
                    kinds,
                )?)
            }
            NodeTest::Op(ops) => {
                if element == MatchElement::Token {
                    return Err(QueryBuildError::InvalidStructure);
                }
                StructuralTest::OpSpelling(verify::resolve_operators(table.vocab_index, ops)?)
            }
            NodeTest::ExcludeOp(ops) => {
                if element == MatchElement::Token {
                    return Err(QueryBuildError::InvalidStructure);
                }
                StructuralTest::ExcludeOpSpelling(verify::resolve_operators(
                    table.vocab_index,
                    ops,
                )?)
            }
            NodeTest::Text(lit) => StructuralTest::Source(WordText::from(lit.as_ref())),
            NodeTest::TextIn(lits) => {
                if lits.is_empty() {
                    return Err(QueryBuildError::InvalidExpression);
                }
                StructuralTest::SourceOneOf(
                    lits.iter().map(|s| WordText::from(s.as_ref())).collect(),
                )
            }
            NodeTest::TextNotIn(lits) => {
                if lits.is_empty() {
                    return Err(QueryBuildError::InvalidExpression);
                }
                StructuralTest::ExcludeSourceOneOf(
                    lits.iter().map(|s| WordText::from(s.as_ref())).collect(),
                )
            }
            NodeTest::StartsWith(lit) => StructuralTest::StartsWith(WordText::from(lit.as_ref())),
            NodeTest::NotStartsWith(lit) => {
                StructuralTest::NotStartsWith(WordText::from(lit.as_ref()))
            }
            NodeTest::EndsWith(lit) => StructuralTest::EndsWith(WordText::from(lit.as_ref())),
            NodeTest::NotEndsWith(lit) => StructuralTest::NotEndsWith(WordText::from(lit.as_ref())),
            NodeTest::Line(line) => {
                let n = usize::from(*line);
                if n == 0_usize {
                    return Err(QueryBuildError::OutOfRange);
                }
                StructuralTest::Line(Count(n))
            }
            NodeTest::LineHead => StructuralTest::LineHead,
            NodeTest::Matches(pat) => {
                if element != MatchElement::Token {
                    return Err(QueryBuildError::InvalidStructure);
                }
                StructuralTest::Matches(WordText::from(pat.as_ref()))
            }
            NodeTest::Excludes(pat) => {
                if element != MatchElement::Token {
                    return Err(QueryBuildError::InvalidStructure);
                }
                StructuralTest::Excludes(WordText::from(pat.as_ref()))
            }
            NodeTest::Capture(pat) => {
                if element != MatchElement::Token {
                    return Err(QueryBuildError::InvalidStructure);
                }
                capture_count.0 += 1_usize;
                if capture_count.0 > 1_usize {
                    return Err(QueryBuildError::ConflictingCapturePattern);
                }
                StructuralTest::Capture(WordText::from(pat.as_ref()))
            }
            NodeTest::Fact(fact) => lower_filters::lower_inline_fact(fact)?,
            NodeTest::Join {
                other,
                other_prop,
                self_prop,
                comparison,
            } => {
                validate_inline_join_domains(*other_prop, *self_prop, *comparison)?;
                let key = BuilderTextSlice(other.as_ref());
                if !table.visible.contains_key(&key) {
                    return Err(QueryBuildError::UnboundCapture(CaptureName::from(
                        other.as_ref(),
                    )));
                }
                let Some(&other_slot) = table.index_by_name.get(&key) else {
                    return Err(QueryBuildError::UnboundCapture(CaptureName::from(
                        other.as_ref(),
                    )));
                };
                StructuralTest::Join {
                    other_slot,
                    other_prop: lower_filters::lower_property(*other_prop),
                    self_prop: lower_filters::lower_property(*self_prop),
                    comparison: lower_filters::lower_order_cmp(*comparison),
                }
            }
        };
        out.push(lowered);
    }
    verify::sort_tests_cheapest_first(out.as_mut_slice());
    Ok(out)
}

/// Lower whole-file tests on a `FileAnchor`, rejecting duplicate `Capture` regexes, and sort cheapest-first.
pub(super) fn lower_file_tests(tests: &[FileTest]) -> Result<Vec<StructuralTest>, QueryBuildError> {
    let mut out = Vec::with_capacity(tests.len());
    let mut capture_count = Count::ZERO;
    for test in tests {
        let lowered = match test {
            FileTest::Text(lit) => StructuralTest::Source(WordText::from(lit.as_ref())),
            FileTest::TextIn(lits) => {
                if lits.is_empty() {
                    return Err(QueryBuildError::InvalidExpression);
                }
                StructuralTest::SourceOneOf(
                    lits.iter().map(|s| WordText::from(s.as_ref())).collect(),
                )
            }
            FileTest::TextNotIn(lits) => {
                if lits.is_empty() {
                    return Err(QueryBuildError::InvalidExpression);
                }
                StructuralTest::ExcludeSourceOneOf(
                    lits.iter().map(|s| WordText::from(s.as_ref())).collect(),
                )
            }
            FileTest::StartsWith(lit) => StructuralTest::StartsWith(WordText::from(lit.as_ref())),
            FileTest::NotStartsWith(lit) => {
                StructuralTest::NotStartsWith(WordText::from(lit.as_ref()))
            }
            FileTest::EndsWith(lit) => StructuralTest::EndsWith(WordText::from(lit.as_ref())),
            FileTest::NotEndsWith(lit) => StructuralTest::NotEndsWith(WordText::from(lit.as_ref())),
            FileTest::Matches(pat) => StructuralTest::Matches(WordText::from(pat.as_ref())),
            FileTest::Excludes(pat) => StructuralTest::Excludes(WordText::from(pat.as_ref())),
            FileTest::Capture(pat) => {
                capture_count.0 += 1_usize;
                if capture_count.0 > 1_usize {
                    return Err(QueryBuildError::ConflictingCapturePattern);
                }
                StructuralTest::Capture(WordText::from(pat.as_ref()))
            }
        };
        out.push(lowered);
    }
    verify::sort_tests_cheapest_first(out.as_mut_slice());
    Ok(out)
}

/// Lower a `ContextPath` into canonical `EdgePath`.
pub(super) fn lower_context_path(
    path: &ContextPath,
    table: &SlotTable<'_>,
) -> Result<EdgePath, QueryBuildError> {
    match path {
        ContextPath::Direct => Ok(EdgePath::Direct),
        ContextPath::Through {
            wrapper_kind,
            field,
        } => {
            let kind =
                verify::resolve_single_kind(table.vocab_index, MatchElement::Node, wrapper_kind)?;
            let code = verify::resolve_field(table.vocab_index, field)?;
            Ok(EdgePath::Through(Wrapper { kind, field: code }))
        }
        ContextPath::ThroughAny(branches) => {
            if branches.is_empty() {
                return Err(QueryBuildError::InvalidStructure);
            }
            let out = branches
                .iter()
                .map(|branch| {
                    let kind = verify::resolve_single_kind(
                        table.vocab_index,
                        MatchElement::Node,
                        &branch.wrapper_kind,
                    )?;
                    let field = match &branch.wrapper_field {
                        WrapperField::Field(name) => BoundWrapperField::Field(
                            verify::resolve_field(table.vocab_index, name)?,
                        ),
                        WrapperField::Any => BoundWrapperField::Any,
                    };
                    let tests = lower_auto_tests(MatchElement::Node, &branch.wrapper_tests, table)?;
                    Ok(BoundWrapperBranch { kind, field, tests })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(EdgePath::ThroughAny(out))
        }
        ContextPath::Outside(stops) => Ok(EdgePath::Outside(verify::resolve_kind_list_sorted(
            table.vocab_index,
            MatchElement::Node,
            stops,
        )?)),
    }
}

/// Prepare metadata for one outgoing `ContextEdge`.
pub(super) fn prepare_context_edge<'a>(
    parent_element: MatchElement,
    edge: &'a ContextEdge,
    table: &SlotTable<'_>,
) -> Result<BuilderPendingEdge<'a>, QueryBuildError> {
    if parent_element == MatchElement::Token
        && matches!(
            edge.axis,
            ContextAxis::Field(_) | ContextAxis::Child | ContextAxis::Contains
        )
    {
        return Err(QueryBuildError::InvalidStructure);
    }
    let navigation = match &edge.axis {
        ContextAxis::Field(name) => {
            Navigation::Field(verify::resolve_field(table.vocab_index, name)?)
        }
        ContextAxis::Child => Navigation::Child,
        ContextAxis::Contains => Navigation::Descendant,
        ContextAxis::Parent => Navigation::Parent,
        ContextAxis::Nearest => Navigation::Nearest,
        ContextAxis::Ancestor => Navigation::Ancestor,
        ContextAxis::After => Navigation::After,
        ContextAxis::Before => Navigation::Before,
        ContextAxis::Prev => Navigation::Prev,
        ContextAxis::Next => Navigation::Next,
        ContextAxis::Prior => Navigation::Prior,
        ContextAxis::Leading => Navigation::Leading,
        ContextAxis::Declaration => Navigation::Declaration,
        ContextAxis::Shadowed => Navigation::Shadowed,
    };
    if let QueryEdgeKeySpec::By { sibling, owner, .. } = &edge.key {
        if sibling == owner {
            return Err(QueryBuildError::InvalidStructure);
        }
        let owner_key = BuilderTextSlice(owner.as_ref());
        if !table.visible.contains_key(&owner_key) {
            return Err(QueryBuildError::UnboundCapture(CaptureName::from(
                owner.as_ref(),
            )));
        }
        let sib_key = BuilderTextSlice(sibling.as_ref());
        if table.visible.contains_key(&sib_key) {
            return Err(QueryBuildError::InvalidStructure);
        }
    }
    let through = lower_context_path(&edge.path, table)?;
    let lowered = lower_seal(edge.seal);
    Ok(BuilderPendingEdge {
        navigation,
        through,
        seal: lowered.seal,
        key: &edge.key,
        scoped: lowered.scoped,
        visible_mark: Count(table.visible_undo.len()),
    })
}

impl<'a> SlotTable<'a> {
    /// Bind a logical `CaptureBinding` into `self` and return its physical `BoundCapture`.
    pub(super) fn bind_capture(
        &mut self,
        bind: &'a CaptureBinding,
    ) -> Result<BoundCapture, QueryBuildError> {
        let CaptureBinding::Named(name) = bind else {
            return Ok(BoundCapture {
                mode: CaptureMode::Local,
                exported: ExportedSlot::None,
            });
        };
        let key = BuilderTextSlice(name.as_ref());
        if !self.bound_set.insert(key) {
            return Err(QueryBuildError::DuplicateCapture(CaptureName::from(
                name.as_ref(),
            )));
        }
        if !self.visible.contains_key(&key) {
            let pos = Count(self.visible_undo.len());
            self.visible.extend([(key, pos)]);
            self.visible_undo.push(key);
        }
        match self.index_by_name.get(&key) {
            Some(&slot) if slot == Count::ZERO => Ok(BoundCapture {
                mode: CaptureMode::Project,
                exported: ExportedSlot::Slot(Count::ZERO),
            }),
            Some(&slot) if slot.0 < self.outer_slot_count.0 => Ok(BoundCapture {
                mode: CaptureMode::Operand(slot),
                exported: ExportedSlot::Slot(slot),
            }),
            Some(&slot) => Ok(BoundCapture {
                mode: if self.scoped_depth.0 > 0_usize {
                    CaptureMode::KeyOnly(slot)
                } else {
                    CaptureMode::Operand(slot)
                },
                exported: ExportedSlot::None,
            }),
            None => Ok(BoundCapture {
                mode: CaptureMode::Local,
                exported: ExportedSlot::None,
            }),
        }
    }

    /// Initialize one `BuilderShapeFrame` from a `LineAnchor`.
    pub(super) fn init_line_frame(
        &mut self,
        anchor: &'a LineAnchor,
        role: AnchorRole,
    ) -> Result<BuilderShapeFrame<'a>, QueryBuildError> {
        let line_spatial = match &anchor.scope {
            LineScope::Any => LineSpatialFilter::Any,
            LineScope::Outside(kinds) => {
                if role == AnchorRole::Nested {
                    return Err(QueryBuildError::InvalidStructure);
                }
                LineSpatialFilter::Outside(verify::resolve_kind_list_sorted(
                    self.vocab_index,
                    MatchElement::Node,
                    kinds,
                )?)
            }
            LineScope::Inside(kinds) => {
                if role == AnchorRole::Nested {
                    return Err(QueryBuildError::InvalidStructure);
                }
                LineSpatialFilter::Inside(verify::resolve_kind_list_sorted(
                    self.vocab_index,
                    MatchElement::Node,
                    kinds,
                )?)
            }
        };
        let tests = lower_lexical_tests(&anchor.tests, self)?;
        let bound = self.bind_capture(&anchor.bind)?;
        Ok(BuilderShapeFrame {
            shape: StructuralMatch {
                element: MatchElement::Line,
                kinds: Vec::new(),
                line_spatial,
                tests,
                edges: Vec::with_capacity(anchor.edges.len()),
                capture: bound.mode,
            },
            edges: FrameEdges::Line(anchor.edges.as_slice()),
            next_edge: Count::ZERO,
            pending: PendingChild::Idle,
            exported_slot: bound.exported,
        })
    }

    /// Initialize one `BuilderShapeFrame` from a typed `Shape`.
    pub(super) fn init_shape_frame(
        &mut self,
        shape: &'a Shape,
        role: AnchorRole,
    ) -> Result<BuilderShapeFrame<'a>, QueryBuildError> {
        match shape {
            Shape::Auto(anchor) => {
                if role == AnchorRole::Root {
                    verify::check_root_kind_selection(&anchor.auto_kinds)?;
                }
                let resolved =
                    verify::resolve_kind_selection_auto(self.vocab_index, &anchor.auto_kinds)?;
                let tests = lower_auto_tests(resolved.element, &anchor.auto_tests, self)?;
                let bound = self.bind_capture(&anchor.auto_bind)?;
                Ok(BuilderShapeFrame {
                    shape: StructuralMatch {
                        element: resolved.element,
                        kinds: resolved.kinds,
                        line_spatial: LineSpatialFilter::Any,
                        tests,
                        edges: Vec::with_capacity(anchor.auto_edges.len()),
                        capture: bound.mode,
                    },
                    edges: FrameEdges::Context(anchor.auto_edges.as_slice()),
                    next_edge: Count::ZERO,
                    pending: PendingChild::Idle,
                    exported_slot: bound.exported,
                })
            }
            Shape::File(anchor) => {
                if role == AnchorRole::Nested {
                    return Err(QueryBuildError::InvalidStructure);
                }
                let tests = lower_file_tests(&anchor.tests)?;
                let bound = self.bind_capture(&anchor.bind)?;
                Ok(BuilderShapeFrame {
                    shape: StructuralMatch {
                        element: MatchElement::File,
                        kinds: Vec::new(),
                        line_spatial: LineSpatialFilter::Any,
                        tests,
                        edges: Vec::with_capacity(anchor.edges.len()),
                        capture: bound.mode,
                    },
                    edges: FrameEdges::Context(anchor.edges.as_slice()),
                    next_edge: Count::ZERO,
                    pending: PendingChild::Idle,
                    exported_slot: bound.exported,
                })
            }
            Shape::Line(anchor) => {
                if role == AnchorRole::Nested {
                    return Err(QueryBuildError::InvalidStructure);
                }
                self.init_line_frame(anchor, AnchorRole::Root)
            }
        }
    }
}
