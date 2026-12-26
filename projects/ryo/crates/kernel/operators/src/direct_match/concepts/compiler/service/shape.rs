//! Structural shape lowering into `CompiledShape`.

use super::super::constants::KIND_MASK_BITS;
use super::super::types::{CompilerStr, ShapeCtx, WordSlice};
use super::{classify, regex_opt, screening, screening_policy, shape_validate};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledChildThrough, CompiledFactConst, CompiledFactTest, CompiledJoinTest,
    CompiledRegex, CompiledWrapperBranch, EdgeId, JoinAffix, JoinTarget, KeyOrderGuard, LineExact,
    OpSpellingFilter,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{CompiledEdge, CompiledShape};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgePath, MatchElement, MatchProperty, Navigation,
    StructuralFactValue, StructuralMatch, StructuralTest, WrapperBranch,
};

pub(super) fn compile_shape(
    shape: &StructuralMatch,
    ctx: &mut ShapeCtx<'_>,
    pos: Flag,
    scr_re: Flag,
) -> Result<CompiledShape, DirectCompileError> {
    if !matches!(
        shape.element,
        MatchElement::Node | MatchElement::Line | MatchElement::File
    ) {
        ctx.needs_tokens = Flag::Raised;
    }
    for &k in &shape.kinds {
        ctx.max_kind.0 = ctx.max_kind.0.max(usize::from(u16::from(k)) + 1);
    }
    let (mut tags, mut op_s, mut ex_op, mut src_in, mut ex_src) = (
        Vec::new(),
        OpSpellingFilter::Any,
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    let (mut matches, mut excludes, mut needles, mut lh, mut le, mut cap_p, mut fact_tests) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Flag::Lowered,
        LineExact::Any,
        CapturePattern::Whole,
        Vec::new(),
    );
    let mut join_tests = Vec::new();
    for t in &shape.tests {
        match t {
            StructuralTest::Tag(ts) => {
                if ts.is_empty() {
                    return Err(DirectCompileError::InvalidRegex);
                }
                if tags.is_empty() {
                    tags = ts.clone();
                } else {
                    tags.retain(|k| ts.contains(k));
                }
            }
            StructuralTest::OpSpelling(ws) => {
                let next: Box<[Box<[u8]>]> =
                    ws.iter().map(|w| w.as_ref().as_bytes().into()).collect();
                op_s = match op_s {
                    OpSpellingFilter::Impossible => OpSpellingFilter::Impossible,
                    OpSpellingFilter::Any if next.is_empty() => OpSpellingFilter::Impossible,
                    OpSpellingFilter::Any => OpSpellingFilter::OneOf(next.clone()),
                    OpSpellingFilter::OneOf(p) => {
                        let i: Box<[Box<[u8]>]> = p
                            .into_vec()
                            .into_iter()
                            .filter(|b| next.contains(b))
                            .collect();
                        if i.is_empty() {
                            OpSpellingFilter::Impossible
                        } else {
                            OpSpellingFilter::OneOf(i)
                        }
                    }
                };
                if pos == Flag::Raised {
                    screening::screen_words(
                        WordSlice(&next),
                        &mut ctx.pack.needles,
                        &mut ctx.literal_groups,
                    );
                }
            }
            StructuralTest::ExcludeOpSpelling(ws) => {
                ex_op.extend(ws.iter().map(|w| w.as_ref().as_bytes().into()))
            }
            StructuralTest::Source(w) => {
                let set: Box<[Box<[u8]>]> = Box::new([w.as_ref().as_bytes().into()]);
                if pos == Flag::Raised {
                    screening::screen_words(
                        WordSlice(&set),
                        &mut ctx.pack.needles,
                        &mut ctx.literal_groups,
                    );
                }
                src_in.push(set);
            }
            StructuralTest::SourceOneOf(ws) => {
                let set: Box<[Box<[u8]>]> =
                    ws.iter().map(|w| w.as_ref().as_bytes().into()).collect();
                if pos == Flag::Raised {
                    screening::screen_words(
                        WordSlice(&set),
                        &mut ctx.pack.needles,
                        &mut ctx.literal_groups,
                    );
                }
                src_in.push(set);
            }
            StructuralTest::ExcludeSourceOneOf(ws) => {
                ex_src.extend(ws.iter().map(|w| w.as_ref().as_bytes().into()))
            }
            StructuralTest::StartsWith(w) => {
                let bytes: Box<[u8]> = w.as_ref().as_bytes().into();
                if pos == Flag::Raised {
                    let set: Box<[Box<[u8]>]> = Box::new([bytes.clone()]);
                    screening::screen_words(
                        WordSlice(&set),
                        &mut ctx.pack.needles,
                        &mut ctx.literal_groups,
                    );
                }
                matches.push(CompiledRegex::StartsWith(bytes));
            }
            StructuralTest::NotStartsWith(w) => {
                excludes.push(CompiledRegex::StartsWith(w.as_ref().as_bytes().into()));
            }
            StructuralTest::EndsWith(w) => {
                let bytes: Box<[u8]> = w.as_ref().as_bytes().into();
                if pos == Flag::Raised {
                    let set: Box<[Box<[u8]>]> = Box::new([bytes.clone()]);
                    screening::screen_words(
                        WordSlice(&set),
                        &mut ctx.pack.needles,
                        &mut ctx.literal_groups,
                    );
                }
                matches.push(CompiledRegex::EndsWith(bytes));
            }
            StructuralTest::NotEndsWith(w) => {
                excludes.push(CompiledRegex::EndsWith(w.as_ref().as_bytes().into()));
            }
            StructuralTest::Matches(p) | StructuralTest::Capture(p) => {
                if !matches!(
                    shape.element,
                    MatchElement::Token | MatchElement::Line | MatchElement::File
                ) {
                    return Err(DirectCompileError::InvalidRegex);
                }
                let re = screening_policy::compile_pos_regex(
                    CompilerStr(p.as_ref()),
                    &mut needles,
                    ctx,
                    pos,
                    scr_re,
                )?;
                if matches!(t, StructuralTest::Capture(_)) {
                    cap_p = CapturePattern::Group(Box::new(re));
                } else {
                    matches.push(regex_opt::compile_compiled_regex(CompilerStr(p.as_ref()))?);
                }
            }
            StructuralTest::Excludes(p) => {
                if !matches!(
                    shape.element,
                    MatchElement::Token | MatchElement::Line | MatchElement::File
                ) {
                    return Err(DirectCompileError::InvalidRegex);
                }
                excludes.push(regex_opt::compile_compiled_regex(CompilerStr(p.as_ref()))?);
            }
            StructuralTest::LineHead => lh = Flag::Raised,
            StructuralTest::Line(n) => le = LineExact::Exact(*n),
            StructuralTest::Fact {
                property,
                comparison,
                value,
            } => {
                if classify::is_flow(*property) == Flag::Raised {
                    ctx.needs_cfg = Flag::Raised;
                }
                let expected = compile_fact_const(*comparison, value)?;
                fact_tests.push(CompiledFactTest {
                    property: *property,
                    operator: *comparison,
                    expected,
                });
            }
            StructuralTest::Join {
                other_slot,
                other_prop,
                self_prop,
                comparison,
            } => {
                if let MatchProperty::Fact(prop) = other_prop
                    && classify::is_flow(*prop) == Flag::Raised
                {
                    ctx.needs_cfg = Flag::Raised;
                }
                if let MatchProperty::Fact(prop) = self_prop
                    && classify::is_flow(*prop) == Flag::Raised
                {
                    ctx.needs_cfg = Flag::Raised;
                }
                if *other_prop == MatchProperty::FieldIndex
                    || *self_prop == MatchProperty::FieldIndex
                {
                    ctx.uses_index = Flag::Raised;
                }
                join_tests.push(CompiledJoinTest {
                    other: JoinTarget::Slot(*other_slot),
                    other_prop: *other_prop,
                    other_affix: JoinAffix::None,
                    self_prop: *self_prop,
                    self_affix: JoinAffix::None,
                    operator: *comparison,
                });
            }
        }
    }
    let mut edges = Vec::with_capacity(shape.edges.len());
    for e in &shape.edges {
        if shape.element != MatchElement::Line
            && matches!(
                e.navigation,
                Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
            )
        {
            ctx.needs_tokens = Flag::Raised;
        }
        if let EdgePath::ThroughAny(branches) = &e.through {
            for branch in branches {
                ctx.max_kind.0 = ctx.max_kind.0.max(usize::from(u16::from(branch.kind)) + 1);
                for test in &branch.tests {
                    if let StructuralTest::Fact { property, .. } = test
                        && classify::is_flow(*property) == Flag::Raised
                    {
                        ctx.needs_cfg = Flag::Raised;
                    }
                }
            }
        }
        let child_pos = if pos == Flag::Raised && classify::pos_seal(e.seal) == Flag::Raised {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let target = compile_shape(&e.target, ctx, child_pos, Flag::Lowered)?;
        let id = ctx.pack.next_edge;
        ctx.pack.next_edge = EdgeId(id.0.wrapping_add(1).max(1));
        edges.push(CompiledEdge {
            id,
            navigation: e.navigation,
            through: e.through.clone(),
            seal: e.seal,
            key: e.key,
            order_guard: KeyOrderGuard::Any,
            skip_descend_mask: KindMask::default(),
            row_independent: Flag::Lowered,
            target,
        });
    }
    shape_validate::order_edges(&mut edges, ctx.has_window)?;
    let has_captures = if shape.capture != CaptureMode::Local
        || edges.iter().any(|e| {
            classify::bind_seal(e.seal) == Flag::Raised && e.target.has_captures == Flag::Raised
        }) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let mut km = KindMask::default();
    let mut fits = !shape.kinds.is_empty();
    for &k in &shape.kinds {
        if usize::from(u16::from(k)) < KIND_MASK_BITS {
            km.extend([k]);
        } else {
            fits = false;
        }
    }
    let requires_after = if edges.iter().any(|e| {
        classify::pos_seal(e.seal) == Flag::Raised
            && e.navigation == Navigation::After
            && e.target.element == MatchElement::Node
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let requires_before = if edges.iter().any(|e| {
        classify::pos_seal(e.seal) == Flag::Raised
            && e.navigation == Navigation::Before
            && e.target.element == MatchElement::Node
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let needs_parent = if ctx.uses_index == Flag::Raised
        || ctx.needs_anc_capture == Flag::Raised
        || shape.element != MatchElement::Node
        || edges.iter().any(|e| {
            matches!(
                e.navigation,
                Navigation::Parent
                    | Navigation::Nearest
                    | Navigation::Ancestor
                    | Navigation::After
                    | Navigation::Before
                    | Navigation::Prev
                    | Navigation::Prior
                    | Navigation::Next
                    | Navigation::Leading
            ) || e.target.needs_parent == Flag::Raised
        }) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    Ok(CompiledShape {
        element: shape.element,
        kinds: shape.kinds.clone().into_boxed_slice(),
        kind_mask: if fits {
            TokenSelection::Only(km)
        } else {
            TokenSelection::All
        },
        tags: tags.into_boxed_slice(),
        op_spellings: op_s,
        exclude_op_spellings: ex_op.into_boxed_slice(),
        source_one_of: src_in.into_boxed_slice(),
        exclude_source_one_of: ex_src.into_boxed_slice(),
        field_index_tests: Box::new([]),
        fact_tests: fact_tests.into_boxed_slice(),
        fact_or_tests: Box::new([]),
        join_tests: join_tests.into_boxed_slice(),
        matches: matches.into_boxed_slice(),
        excludes: excludes.into_boxed_slice(),
        required_needles: needles.into_boxed_slice(),
        line_head: lh,
        line_exact: le,
        capture: shape.capture,
        capture_pattern: cap_p,
        edges: edges.into_boxed_slice(),
        has_captures,
        uses_index: ctx.uses_index,
        requires_after,
        requires_before,
        needs_parent,
    })
}

fn compile_fact_const(
    comparison: Comparison,
    value: &StructuralFactValue,
) -> Result<CompiledFactConst, DirectCompileError> {
    match (comparison, value) {
        (Comparison::Matches | Comparison::Excludes, StructuralFactValue::Bytes(w)) => {
            Ok(CompiledFactConst::Regex(Box::new(
                regex_opt::compile_compiled_regex(CompilerStr(w.as_ref()))?,
            )))
        }
        (_, StructuralFactValue::Number(n)) => Ok(CompiledFactConst::Number(i64::from(*n))),
        (_, StructuralFactValue::Bytes(w)) => {
            Ok(CompiledFactConst::Bytes(w.as_ref().as_bytes().into()))
        }
        (_, StructuralFactValue::ByteSet(ws)) => Ok(CompiledFactConst::ByteSet(
            ws.iter().map(|w| w.as_ref().as_bytes().into()).collect(),
        )),
    }
}

fn compile_wrapper_branch(
    branch: &WrapperBranch,
) -> Result<CompiledWrapperBranch, DirectCompileError> {
    let mut tags = Vec::new();
    let mut op_spellings = OpSpellingFilter::Any;
    let mut exclude_op_spellings = Vec::new();
    let mut source_one_of: Vec<Box<[Box<[u8]>]>> = Vec::new();
    let mut exclude_source_one_of = Vec::new();
    let mut fact_tests = Vec::new();
    let mut matches = Vec::new();
    let mut excludes = Vec::new();
    for test in &branch.tests {
        match test {
            StructuralTest::Tag(ts) => {
                if ts.is_empty() {
                    return Err(DirectCompileError::InvalidRegex);
                }
                if tags.is_empty() {
                    tags = ts.clone();
                } else {
                    tags.retain(|k| ts.contains(k));
                }
            }
            StructuralTest::OpSpelling(ws) => {
                let next: Box<[Box<[u8]>]> =
                    ws.iter().map(|w| w.as_ref().as_bytes().into()).collect();
                op_spellings = match op_spellings {
                    OpSpellingFilter::Impossible => OpSpellingFilter::Impossible,
                    OpSpellingFilter::Any if next.is_empty() => OpSpellingFilter::Impossible,
                    OpSpellingFilter::Any => OpSpellingFilter::OneOf(next),
                    OpSpellingFilter::OneOf(prev) => {
                        let kept: Box<[Box<[u8]>]> = prev
                            .into_vec()
                            .into_iter()
                            .filter(|b| next.contains(b))
                            .collect();
                        if kept.is_empty() {
                            OpSpellingFilter::Impossible
                        } else {
                            OpSpellingFilter::OneOf(kept)
                        }
                    }
                };
            }
            StructuralTest::ExcludeOpSpelling(ws) => {
                exclude_op_spellings.extend(ws.iter().map(|w| w.as_ref().as_bytes().into()));
            }
            StructuralTest::Source(w) => {
                source_one_of.push(Box::new([w.as_ref().as_bytes().into()]));
            }
            StructuralTest::SourceOneOf(ws) => {
                source_one_of.push(ws.iter().map(|w| w.as_ref().as_bytes().into()).collect());
            }
            StructuralTest::ExcludeSourceOneOf(ws) => {
                exclude_source_one_of.extend(ws.iter().map(|w| w.as_ref().as_bytes().into()));
            }
            StructuralTest::StartsWith(w) => {
                matches.push(CompiledRegex::StartsWith(w.as_ref().as_bytes().into()));
            }
            StructuralTest::NotStartsWith(w) => {
                excludes.push(CompiledRegex::StartsWith(w.as_ref().as_bytes().into()));
            }
            StructuralTest::EndsWith(w) => {
                matches.push(CompiledRegex::EndsWith(w.as_ref().as_bytes().into()));
            }
            StructuralTest::NotEndsWith(w) => {
                excludes.push(CompiledRegex::EndsWith(w.as_ref().as_bytes().into()));
            }
            StructuralTest::Fact {
                property,
                comparison,
                value,
            } => {
                let expected = compile_fact_const(*comparison, value)?;
                fact_tests.push(CompiledFactTest {
                    property: *property,
                    operator: *comparison,
                    expected,
                });
            }
            StructuralTest::Matches(_)
            | StructuralTest::Excludes(_)
            | StructuralTest::Capture(_)
            | StructuralTest::LineHead
            | StructuralTest::Line(_)
            | StructuralTest::Join { .. } => return Err(DirectCompileError::InvalidRegex),
        }
    }
    Ok(CompiledWrapperBranch {
        kind: branch.kind,
        field: branch.field,
        tags: tags.into_boxed_slice(),
        op_spellings,
        exclude_op_spellings: exclude_op_spellings.into_boxed_slice(),
        source_one_of: source_one_of.into_boxed_slice(),
        exclude_source_one_of: exclude_source_one_of.into_boxed_slice(),
        fact_tests: fact_tests.into_boxed_slice(),
        matches: matches.into_boxed_slice(),
        excludes: excludes.into_boxed_slice(),
    })
}

pub(super) fn compile_child_through(
    through: &EdgePath,
) -> Result<CompiledChildThrough, DirectCompileError> {
    match through {
        EdgePath::Direct | EdgePath::Outside(_) => Ok(CompiledChildThrough::Direct),
        EdgePath::Through(w) => Ok(CompiledChildThrough::Through(*w)),
        EdgePath::ThroughAny(branches) => {
            let mut compiled = Vec::with_capacity(branches.len());
            for branch in branches {
                compiled.push(compile_wrapper_branch(branch)?);
            }
            Ok(CompiledChildThrough::ThroughAny(compiled.into_boxed_slice()))
        }
    }
}
