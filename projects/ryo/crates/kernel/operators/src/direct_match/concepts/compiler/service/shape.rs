//! Structural shape lowering into `CompiledShape`.

use super::super::types::{PackIdAllocator, ShapeCtx};
use super::{classify, regex_opt, screening_policy, shape_validate, shape_wrapper};
use crate::direct_match::concepts::compiler_screening::schema::LiteralScreenBuf;
use crate::direct_match::concepts::compiler_shape::constants::{KIND_MASK_BITS, RETAIN_CAP_SMALL};
use crate::direct_match::concepts::compiler_shape::schema::{
    CompileShapeFrame, CompileShapeStep, JoinTestSpec, ScreenTier, ShapeLowerWork, ShapeTestAccum,
};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerStr, SlotCapabilityDomain, WordList, WordSlice,
};
use crate::direct_match::concepts::program_ir::schema::{
    CompiledEdge, CompiledShape, SkipDescendMask,
};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledFactTest, CompiledJoinTest, CompiledRegex, EdgeId, JoinAffix,
    JoinTarget, KeyOrderGuard, LineExact, OpSpellingFilter, RequiredNeedle,
};
use crate::direct_match::errors::DirectCompileError;
use ryo_language::{Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    Comparison, EdgeKey, EdgePath, MatchElement, MatchProperty, Navigation, Seal, StructuralEdge,
    StructuralFactValue, StructuralMatch, StructuralTest,
};

/// Registers literal screening words into `ctx` when `tier` enables pre-parse literal screening.
pub(super) fn screen_words_for_tier(
    tier: ScreenTier,
    words: WordSlice<'_>,
    ctx: &mut ShapeCtx<'_>,
) {
    match tier {
        ScreenTier::Root | ScreenTier::PositiveChild => {
            screening_policy::screen_words(
                words,
                &mut LiteralScreenBuf {
                    needles: &mut ctx.pack.needles,
                    groups: &mut ctx.literal_groups,
                },
            );
        }
        ScreenTier::Unscreened => {}
    }
}

/// Extracts required needles and applies positive-regex screening rules for `tier`.
pub(super) fn screen_pos_regex_for_tier(
    tier: ScreenTier,
    pat: CompilerStr<'_>,
    element: MatchElement,
    ctx: &mut ShapeCtx<'_>,
) -> Vec<RequiredNeedle> {
    match tier {
        ScreenTier::Root => screening_policy::screen_pos_regex_root(pat, element, ctx),
        ScreenTier::PositiveChild => screening_policy::screen_pos_regex_positive(pat, ctx),
        ScreenTier::Unscreened => screening_policy::screen_pos_regex_unscreened(pat),
    }
}

/// Builds the child worklist step across an edge with `edge_seal` under `tier`.
fn child_step_for_tier(
    tier: ScreenTier,
    target: &StructuralMatch,
    edge_seal: Seal,
) -> CompileShapeStep<'_> {
    match tier {
        ScreenTier::Root | ScreenTier::PositiveChild
            if classify::pos_seal(edge_seal) == Flag::Raised =>
        {
            CompileShapeStep::Enter {
                shape: target,
                tier: ScreenTier::PositiveChild,
            }
        }
        ScreenTier::Root | ScreenTier::PositiveChild | ScreenTier::Unscreened => {
            CompileShapeStep::Enter {
                shape: target,
                tier: ScreenTier::Unscreened,
            }
        }
    }
}

/// Validates and appends a `StructuralTest::Fact` entry into `acc`.
pub(super) fn apply_fact_test(
    mut acc: ShapeTestAccum,
    element: MatchElement,
    kinds: &[KindBits],
    property: SyntaxProperty,
    comparison: Comparison,
    value: &StructuralFactValue,
    ctx: &mut ShapeCtx<'_>,
) -> Result<ShapeTestAccum, DirectCompileError> {
    shape_validate::require_element_property_supported(
        ctx.pack.capabilities,
        element,
        kinds,
        ctx.node_kinds,
        property,
    )?;
    if property == SyntaxProperty::FlowPath {
        return Err(DirectCompileError::InvalidRegex);
    }
    if matches!(comparison, Comparison::Matches | Comparison::Excludes)
        && !matches!(
            property,
            SyntaxProperty::StringDecoded
                | SyntaxProperty::StaticName
                | SyntaxProperty::QualifiedName
                | SyntaxProperty::BindingTarget
                | SyntaxProperty::PatternFlags
                | SyntaxProperty::PatternCharacter
                | SyntaxProperty::DecorationItem
                | SyntaxProperty::DecorationTarget
                | SyntaxProperty::NumericDigits
                | SyntaxProperty::NumericSuffix
        )
    {
        return Err(DirectCompileError::InvalidRegex);
    }
    if classify::is_flow(property) == Flag::Raised {
        ctx.needs_cfg = Flag::Raised;
    }
    let expected = shape_wrapper::compile_fact_const(comparison, value, &mut ctx.ids.regex_cache)?;
    acc.fact_tests.push(CompiledFactTest {
        property,
        operator: comparison,
        expected,
    });
    Ok(acc)
}

/// Validates and appends a `StructuralTest::Join` entry into `acc`.
pub(super) fn apply_join_test(
    mut acc: ShapeTestAccum,
    element: MatchElement,
    kinds: &[KindBits],
    spec: JoinTestSpec,
    ctx: &mut ShapeCtx<'_>,
) -> Result<ShapeTestAccum, DirectCompileError> {
    if let MatchProperty::Fact(prop) = spec.other_prop {
        let other_domain = match ctx.slot_domains.get(&spec.other_slot) {
            Some(&domain) => domain,
            None => SlotCapabilityDomain::Node,
        };
        shape_validate::require_domain_property_supported(
            ctx.pack.capabilities,
            other_domain,
            prop,
        )?;
        if classify::is_flow(prop) == Flag::Raised {
            ctx.needs_cfg = Flag::Raised;
        }
    }
    if let MatchProperty::Fact(prop) = spec.self_prop {
        shape_validate::require_element_property_supported(
            ctx.pack.capabilities,
            element,
            kinds,
            ctx.node_kinds,
            prop,
        )?;
        if classify::is_flow(prop) == Flag::Raised {
            ctx.needs_cfg = Flag::Raised;
        }
    }
    if spec.other_prop == MatchProperty::FieldIndex || spec.self_prop == MatchProperty::FieldIndex {
        ctx.uses_index = Flag::Raised;
    }
    acc.join_tests.push(CompiledJoinTest {
        other: JoinTarget::Slot(spec.other_slot),
        other_prop: spec.other_prop,
        other_affix: JoinAffix::None,
        self_prop: spec.self_prop,
        self_affix: JoinAffix::None,
        operator: spec.comparison,
    });
    Ok(acc)
}

/// Applies a positive/negative regex or capture test into `acc` under `tier`.
pub(super) fn apply_regex_test(
    mut acc: ShapeTestAccum,
    element: MatchElement,
    tier: ScreenTier,
    test: &StructuralTest,
    ctx: &mut ShapeCtx<'_>,
) -> Result<ShapeTestAccum, DirectCompileError> {
    if !matches!(
        element,
        MatchElement::Token | MatchElement::Line | MatchElement::File
    ) {
        return Err(DirectCompileError::InvalidRegex);
    }
    match test {
        StructuralTest::Capture(pat) => {
            let compiled_raw = regex_opt::compile_raw_regex_cached(
                CompilerStr(pat.as_ref()),
                &mut ctx.ids.regex_cache,
            )?;
            acc.needles.extend(screen_pos_regex_for_tier(
                tier,
                CompilerStr(pat.as_ref()),
                element,
                ctx,
            ));
            acc.capture_pattern = CapturePattern::Group(Box::new(compiled_raw));
        }
        StructuralTest::Matches(pat) => {
            let compiled_re = regex_opt::compile_compiled_regex(
                CompilerStr(pat.as_ref()),
                &mut ctx.ids.regex_cache,
            )?;
            acc.needles.extend(screen_pos_regex_for_tier(
                tier,
                CompilerStr(pat.as_ref()),
                element,
                ctx,
            ));
            acc.matches.push(compiled_re);
        }
        StructuralTest::Excludes(pat) => {
            acc.excludes.push(regex_opt::compile_compiled_regex(
                CompilerStr(pat.as_ref()),
                &mut ctx.ids.regex_cache,
            )?);
        }
        StructuralTest::Tag(_)
        | StructuralTest::Op(_)
        | StructuralTest::ExcludeOp(_)
        | StructuralTest::OpSpelling(_)
        | StructuralTest::ExcludeOpSpelling(_)
        | StructuralTest::Source(_)
        | StructuralTest::ExcludeSource(_)
        | StructuralTest::SourceOneOf(_)
        | StructuralTest::ExcludeSourceOneOf(_)
        | StructuralTest::StartsWith(_)
        | StructuralTest::NotStartsWith(_)
        | StructuralTest::EndsWith(_)
        | StructuralTest::NotEndsWith(_)
        | StructuralTest::LineHead
        | StructuralTest::Line(_)
        | StructuralTest::Fact { .. }
        | StructuralTest::Join { .. } => {}
    }
    Ok(acc)
}

/// Applies a single `StructuralTest` into `acc` under `tier`.
pub(super) fn apply_structural_test(
    mut acc: ShapeTestAccum,
    element: MatchElement,
    kinds: &[KindBits],
    tier: ScreenTier,
    test: &StructuralTest,
    ctx: &mut ShapeCtx<'_>,
) -> Result<ShapeTestAccum, DirectCompileError> {
    match test {
        StructuralTest::Tag(tag_set) => {
            if tag_set.is_empty() {
                return Err(DirectCompileError::InvalidRegex);
            }
            if acc.tags.is_empty() {
                acc.tags.extend_from_slice(tag_set);
            } else {
                shape_wrapper::intersect_tags(&mut acc.tags, tag_set);
            }
        }
        StructuralTest::Op(word) => {
            let next: Box<[Box<[u8]>]> = Box::new([word.as_ref().as_bytes().into()]);
            screen_words_for_tier(tier, WordSlice(&next), ctx);
            acc.op_spellings = shape_wrapper::intersect_op_filter(acc.op_spellings, WordList(next));
        }
        StructuralTest::ExcludeOp(word) => {
            acc.exclude_op_spellings
                .push(ByteBox(word.as_ref().as_bytes().into()));
        }
        StructuralTest::OpSpelling(words) => {
            let next: Box<[Box<[u8]>]> = words
                .iter()
                .map(|word| word.as_ref().as_bytes().into())
                .collect();
            screen_words_for_tier(tier, WordSlice(&next), ctx);
            acc.op_spellings = shape_wrapper::intersect_op_filter(acc.op_spellings, WordList(next));
        }
        StructuralTest::ExcludeOpSpelling(words) => {
            acc.exclude_op_spellings.extend(
                words
                    .iter()
                    .map(|word| ByteBox(word.as_ref().as_bytes().into())),
            );
        }
        StructuralTest::Source(word) => {
            let set: Box<[Box<[u8]>]> = Box::new([word.as_ref().as_bytes().into()]);
            screen_words_for_tier(tier, WordSlice(&set), ctx);
            acc.source_one_of.push(WordList(set));
        }
        StructuralTest::ExcludeSource(word) => {
            acc.exclude_source_one_of
                .push(ByteBox(word.as_ref().as_bytes().into()));
        }
        StructuralTest::SourceOneOf(words) => {
            let set: Box<[Box<[u8]>]> = words
                .iter()
                .map(|word| word.as_ref().as_bytes().into())
                .collect();
            screen_words_for_tier(tier, WordSlice(&set), ctx);
            acc.source_one_of.push(WordList(set));
        }
        StructuralTest::ExcludeSourceOneOf(words) => {
            acc.exclude_source_one_of.extend(
                words
                    .iter()
                    .map(|word| ByteBox(word.as_ref().as_bytes().into())),
            );
        }
        StructuralTest::StartsWith(word) => {
            let bytes: Box<[u8]> = word.as_ref().as_bytes().into();
            screen_words_for_tier(tier, WordSlice(std::slice::from_ref(&bytes)), ctx);
            acc.matches.push(CompiledRegex::StartsWith(bytes));
        }
        StructuralTest::NotStartsWith(word) => acc
            .excludes
            .push(CompiledRegex::StartsWith(word.as_ref().as_bytes().into())),
        StructuralTest::EndsWith(word) => {
            let bytes: Box<[u8]> = word.as_ref().as_bytes().into();
            screen_words_for_tier(tier, WordSlice(std::slice::from_ref(&bytes)), ctx);
            acc.matches.push(CompiledRegex::EndsWith(bytes));
        }
        StructuralTest::NotEndsWith(word) => acc
            .excludes
            .push(CompiledRegex::EndsWith(word.as_ref().as_bytes().into())),
        StructuralTest::Matches(_) | StructuralTest::Capture(_) | StructuralTest::Excludes(_) => {
            return apply_regex_test(acc, element, tier, test, ctx);
        }
        StructuralTest::LineHead => acc.line_head = Flag::Raised,
        StructuralTest::Line(line_num) => acc.line_exact = LineExact::Exact(*line_num),
        StructuralTest::Fact {
            property,
            comparison,
            value,
        } => return apply_fact_test(acc, element, kinds, *property, *comparison, value, ctx),
        StructuralTest::Join {
            other_slot,
            other_prop,
            self_prop,
            comparison,
        } => {
            let spec = JoinTestSpec {
                other_slot: *other_slot,
                other_prop: *other_prop,
                self_prop: *self_prop,
                comparison: *comparison,
            };
            return apply_join_test(acc, element, kinds, spec, ctx);
        }
    }
    Ok(acc)
}

/// Validates provider capability support for a keyed edge's `Fact` property on both slots.
fn validate_edge_key_capabilities(
    shape: &StructuralMatch,
    edge: &StructuralEdge,
    ctx: &ShapeCtx<'_>,
) -> Result<(), DirectCompileError> {
    if let EdgeKey::Equal {
        sibling,
        owner,
        property: MatchProperty::Fact(prop),
    } = edge.key
    {
        let owner_domain = match ctx.slot_domains.get(&owner) {
            Some(&domain) => domain,
            None => {
                shape_validate::classify_element_domain(shape.element, &shape.kinds, ctx.node_kinds)
            }
        };
        let sibling_domain = match ctx.slot_domains.get(&sibling) {
            Some(&domain) => domain,
            None => shape_validate::classify_element_domain(
                edge.target.element,
                &edge.target.kinds,
                ctx.node_kinds,
            ),
        };
        shape_validate::require_domain_property_supported(
            ctx.pack.capabilities,
            owner_domain,
            prop,
        )?;
        shape_validate::require_domain_property_supported(
            ctx.pack.capabilities,
            sibling_domain,
            prop,
        )?;
    }
    Ok(())
}

/// Validates syntax kind bounds and fact capabilities across an edge's `EdgePath`.
pub(super) fn validate_edge_through(
    through: &EdgePath,
    ctx: &mut ShapeCtx<'_>,
) -> Result<(), DirectCompileError> {
    match through {
        EdgePath::Direct => Ok(()),
        EdgePath::Through(wrapper) => {
            if usize::from(u16::from(wrapper.kind)) >= KIND_MASK_BITS {
                return Err(DirectCompileError::InvalidCapture);
            }
            Ok(())
        }
        EdgePath::Outside(stops) => {
            for &stop in stops {
                if usize::from(u16::from(stop)) >= KIND_MASK_BITS {
                    return Err(DirectCompileError::InvalidCapture);
                }
            }
            Ok(())
        }
        EdgePath::ThroughAny(branches) => {
            for branch in branches {
                if usize::from(u16::from(branch.kind)) >= KIND_MASK_BITS {
                    return Err(DirectCompileError::InvalidCapture);
                }
                ctx.max_kind.0 = ctx.max_kind.0.max(usize::from(u16::from(branch.kind)) + 1);
                shape_wrapper::validate_wrapper_branch_tests(&branch.tests, ctx)?;
            }
            Ok(())
        }
    }
}

/// Validates one outgoing edge of `shape` before descending into its target.
pub(super) fn validate_outgoing_edge(
    shape: &StructuralMatch,
    edge: &StructuralEdge,
    ctx: &mut ShapeCtx<'_>,
) -> Result<(), DirectCompileError> {
    if shape.element != MatchElement::Line
        && matches!(
            edge.navigation,
            Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
        )
    {
        ctx.needs_tokens = Flag::Raised;
    }
    validate_edge_key_capabilities(shape, edge, ctx)?;
    validate_edge_through(&edge.through, ctx)
}

/// Resets reusable scratch buffers inside `acc` and bounds their retained capacities.
pub(super) fn reset_shape_test_accum(acc: &mut ShapeTestAccum) {
    acc.tags.clear();
    if acc.tags.capacity() > RETAIN_CAP_SMALL {
        acc.tags.shrink_to(RETAIN_CAP_SMALL);
    }
    acc.op_spellings = OpSpellingFilter::Any;
    acc.exclude_op_spellings.clear();
    if acc.exclude_op_spellings.capacity() > RETAIN_CAP_SMALL {
        acc.exclude_op_spellings.shrink_to(RETAIN_CAP_SMALL);
    }
    acc.source_one_of.clear();
    if acc.source_one_of.capacity() > RETAIN_CAP_SMALL {
        acc.source_one_of.shrink_to(RETAIN_CAP_SMALL);
    }
    acc.exclude_source_one_of.clear();
    if acc.exclude_source_one_of.capacity() > RETAIN_CAP_SMALL {
        acc.exclude_source_one_of.shrink_to(RETAIN_CAP_SMALL);
    }
    acc.matches.clear();
    if acc.matches.capacity() > RETAIN_CAP_SMALL {
        acc.matches.shrink_to(RETAIN_CAP_SMALL);
    }
    acc.excludes.clear();
    if acc.excludes.capacity() > RETAIN_CAP_SMALL {
        acc.excludes.shrink_to(RETAIN_CAP_SMALL);
    }
    acc.needles.clear();
    if acc.needles.capacity() > RETAIN_CAP_SMALL {
        acc.needles.shrink_to(RETAIN_CAP_SMALL);
    }
    acc.line_head = Flag::Lowered;
    acc.line_exact = LineExact::Any;
    acc.capture_pattern = CapturePattern::Whole;
    acc.fact_tests.clear();
    if acc.fact_tests.capacity() > RETAIN_CAP_SMALL {
        acc.fact_tests.shrink_to(RETAIN_CAP_SMALL);
    }
    acc.join_tests.clear();
    if acc.join_tests.capacity() > RETAIN_CAP_SMALL {
        acc.join_tests.shrink_to(RETAIN_CAP_SMALL);
    }
}

/// Lowers local predicates on `shape`, validates outgoing edges, and queues child steps.
pub(super) fn enter_shape<'s>(
    mut work: ShapeLowerWork<'s>,
    shape: &'s StructuralMatch,
    tier: ScreenTier,
    ctx: &mut ShapeCtx<'_>,
) -> Result<ShapeLowerWork<'s>, DirectCompileError> {
    let mut all_kinds_are_nodes = !shape.kinds.is_empty();
    for &kind in &shape.kinds {
        if usize::from(u16::from(kind)) >= KIND_MASK_BITS {
            return Err(DirectCompileError::InvalidCapture);
        }
        if ctx.node_kinds[kind] == Flag::Lowered {
            all_kinds_are_nodes = false;
        }
        ctx.max_kind.0 = ctx.max_kind.0.max(usize::from(u16::from(kind)) + 1);
    }
    let element_is_node_only = shape.element == MatchElement::Element && all_kinds_are_nodes;
    if !matches!(
        shape.element,
        MatchElement::Node | MatchElement::Line | MatchElement::File
    ) && !element_is_node_only
    {
        ctx.needs_tokens = Flag::Raised;
    }
    reset_shape_test_accum(&mut work.acc);
    for test in &shape.tests {
        work.acc = apply_structural_test(work.acc, shape.element, &shape.kinds, tier, test, ctx)?;
    }
    for edge in &shape.edges {
        validate_outgoing_edge(shape, edge, ctx)?;
    }
    let partial = CompiledShape {
        element: shape.element,
        kinds: Box::from(shape.kinds.as_slice()),
        tags: Box::from_iter(work.acc.tags.drain(..)),
        op_spellings: std::mem::replace(&mut work.acc.op_spellings, OpSpellingFilter::Any),
        exclude_op_spellings: Box::from_iter(
            work.acc.exclude_op_spellings.drain(..).map(|item| item.0),
        ),
        source_one_of: Box::from_iter(work.acc.source_one_of.drain(..).map(|item| item.0)),
        exclude_source_one_of: Box::from_iter(
            work.acc.exclude_source_one_of.drain(..).map(|item| item.0),
        ),
        field_index_tests: Box::new([]),
        fact_tests: Box::from_iter(work.acc.fact_tests.drain(..)),
        fact_or_tests: Box::new([]),
        join_tests: Box::from_iter(work.acc.join_tests.drain(..)),
        matches: Box::from_iter(work.acc.matches.drain(..)),
        excludes: Box::from_iter(work.acc.excludes.drain(..)),
        required_needles: Box::from_iter(work.acc.needles.drain(..)),
        line_head: work.acc.line_head,
        line_exact: work.acc.line_exact,
        capture: shape.capture,
        capture_pattern: std::mem::replace(&mut work.acc.capture_pattern, CapturePattern::Whole),
        edges: Box::new([]),
        has_captures: Flag::Lowered,
        uses_index: Flag::Lowered,
        requires_after: Flag::Lowered,
        requires_before: Flag::Lowered,
        needs_parent: Flag::Lowered,
    };
    if shape.edges.is_empty() {
        let flags = shape_wrapper::compute_shape_edge_flags(shape, &[], ctx);
        let mut leaf = partial;
        leaf.has_captures = flags.has_captures;
        leaf.uses_index = ctx.uses_index;
        leaf.requires_after = flags.requires_after;
        leaf.requires_before = flags.requires_before;
        leaf.needs_parent = flags.needs_parent;
        work.results.push(leaf);
        return Ok(work);
    }
    work.work
        .push(CompileShapeStep::Finish(Box::new(CompileShapeFrame {
            shape,
            partial,
        })));
    for edge in shape.edges.iter().rev() {
        work.work
            .push(child_step_for_tier(tier, &edge.target, edge.seal));
    }
    Ok(work)
}

impl PackIdAllocator {
    /// Allocates the next strictly positive pack-wide [`EdgeId`], failing closed on overflow.
    pub(super) fn alloc_edge_id(&mut self) -> Result<EdgeId, DirectCompileError> {
        let id = self.next_edge;
        let Some(next) = id.0.checked_add(1) else {
            return Err(DirectCompileError::VmCapacityExceeded);
        };
        self.next_edge = EdgeId(next);
        Ok(id)
    }
}

/// Assembles one `CompiledShape` from `frame` and its compiled child shapes.
pub(super) fn finish_shape<'s>(
    mut work: ShapeLowerWork<'s>,
    mut frame: CompileShapeFrame<'s>,
    ctx: &mut ShapeCtx<'_>,
) -> Result<ShapeLowerWork<'s>, DirectCompileError> {
    let shape = frame.shape;
    let start = work
        .results
        .len()
        .checked_sub(shape.edges.len())
        .ok_or(DirectCompileError::InvalidCapture)?;
    work.edges_scratch.clear();
    if work.edges_scratch.capacity() > RETAIN_CAP_SMALL {
        work.edges_scratch.shrink_to(RETAIN_CAP_SMALL);
    }
    {
        let mut drained = work.results.drain(start..);
        for edge in &shape.edges {
            let target = drained.next().ok_or(DirectCompileError::InvalidCapture)?;
            let id = ctx.ids.alloc_edge_id()?;
            work.edges_scratch.push(CompiledEdge {
                id,
                navigation: edge.navigation,
                through: shape_wrapper::copy_edge_path(&edge.through),
                seal: edge.seal,
                key: edge.key,
                order_guard: KeyOrderGuard::Any,
                skip_descend_mask: SkipDescendMask::Empty,
                row_independent: Flag::Lowered,
                target,
            });
        }
    }
    if ctx.has_window == Flag::Raised {
        shape_validate::order_edges_with_window(&mut work.edges_scratch)?;
    } else {
        shape_validate::order_edges_without_window(&mut work.edges_scratch)?;
    }
    let flags = shape_wrapper::compute_shape_edge_flags(shape, &work.edges_scratch, ctx);
    frame.partial.edges = Box::from_iter(work.edges_scratch.drain(..));
    frame.partial.has_captures = flags.has_captures;
    frame.partial.uses_index = ctx.uses_index;
    frame.partial.requires_after = flags.requires_after;
    frame.partial.requires_before = flags.requires_before;
    frame.partial.needs_parent = flags.needs_parent;
    work.results.push(frame.partial);
    Ok(work)
}

/// Lowers a clause root `StructuralMatch` tree into a `CompiledShape` iteratively (zero recursion).
pub(super) fn compile_root_shape(
    shape: &StructuralMatch,
    ctx: &mut ShapeCtx<'_>,
) -> Result<CompiledShape, DirectCompileError> {
    let mut work = ShapeLowerWork {
        work: vec![CompileShapeStep::Enter {
            shape,
            tier: ScreenTier::Root,
        }],
        results: Vec::new(),
        edges_scratch: Vec::new(),
        acc: ShapeTestAccum {
            tags: Vec::new(),
            op_spellings: OpSpellingFilter::Any,
            exclude_op_spellings: Vec::new(),
            source_one_of: Vec::new(),
            exclude_source_one_of: Vec::new(),
            matches: Vec::new(),
            excludes: Vec::new(),
            needles: Vec::new(),
            line_head: Flag::Lowered,
            line_exact: LineExact::Any,
            capture_pattern: CapturePattern::Whole,
            fact_tests: Vec::new(),
            join_tests: Vec::new(),
        },
    };
    while let Some(step) = work.work.pop() {
        work = match step {
            CompileShapeStep::Enter { shape: cur, tier } => enter_shape(work, cur, tier, ctx)?,
            CompileShapeStep::Finish(frame) => finish_shape(work, *frame, ctx)?,
        };
    }
    work.results.pop().ok_or(DirectCompileError::InvalidCapture)
}
