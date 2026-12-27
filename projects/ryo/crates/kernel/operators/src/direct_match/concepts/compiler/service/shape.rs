//! Structural shape lowering into `CompiledShape`.

/// Wrapper-branch lowering and tag-set intersection helpers.
mod wrapper;

pub(super) use self::wrapper::compile_child_through;

use self::wrapper::{compile_fact_const, intersect_op_filter, intersect_tags};
use super::super::constants::KIND_MASK_BITS;
use super::super::types::{CompilerStr, ShapeCtx, SlotCapabilityDomain, WordSlice};
use super::{classify, regex_opt, screening, screening_policy, shape_validate};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledFactTest, CompiledJoinTest, CompiledRegex, EdgeId, JoinAffix,
    JoinTarget, KeyOrderGuard, LineExact, OpSpellingFilter, RequiredNeedle,
};
use crate::direct_match::concepts::vm_ir::search::CompiledByteRegex;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_language::{Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchElement, MatchProperty, Navigation, Seal,
    StructuralEdge, StructuralFactValue, StructuralMatch, StructuralTest,
};

/// Static compile-time screening policy for structural shape lowering.
trait ShapeScreenPolicy {
    /// Registers literal screening words into `ctx` when active.
    fn screen_words(words: &[Box<[u8]>], ctx: &mut ShapeCtx<'_>);
    /// Compiles a positive regex pattern and applies this policy's screening.
    fn compile_pos_regex(
        pat: CompilerStr<'_>,
        element: MatchElement,
        needles_out: &mut Vec<RequiredNeedle>,
        ctx: &mut ShapeCtx<'_>,
    ) -> Result<CompiledByteRegex, DirectCompileError>;
    /// Lowers a child edge target with the child screening policy derived from `edge_seal`.
    fn compile_child(
        edge_seal: Seal,
        target: &StructuralMatch,
        ctx: &mut ShapeCtx<'_>,
    ) -> Result<CompiledShape, DirectCompileError>;
}

/// Clause-root screening policy (positive literals, CI words, and whole-file regex screens).
struct RootScreen;

impl ShapeScreenPolicy for RootScreen {
    fn screen_words(words: &[Box<[u8]>], ctx: &mut ShapeCtx<'_>) {
        screening::screen_words(
            WordSlice(words),
            &mut ctx.pack.needles,
            &mut ctx.literal_groups,
        );
    }

    fn compile_pos_regex(
        pat: CompilerStr<'_>,
        element: MatchElement,
        needles_out: &mut Vec<RequiredNeedle>,
        ctx: &mut ShapeCtx<'_>,
    ) -> Result<CompiledByteRegex, DirectCompileError> {
        screening_policy::compile_pos_regex_root(pat, element, needles_out, ctx)
    }

    fn compile_child(
        edge_seal: Seal,
        target: &StructuralMatch,
        ctx: &mut ShapeCtx<'_>,
    ) -> Result<CompiledShape, DirectCompileError> {
        if classify::pos_seal(edge_seal) == Flag::Raised {
            compile_shape_with::<PositiveScreen>(target, ctx)
        } else {
            compile_shape_with::<NoScreen>(target, ctx)
        }
    }
}

/// Non-root positive branch screening policy (literals and CI words, without whole-file regex screens).
struct PositiveScreen;

impl ShapeScreenPolicy for PositiveScreen {
    fn screen_words(words: &[Box<[u8]>], ctx: &mut ShapeCtx<'_>) {
        screening::screen_words(
            WordSlice(words),
            &mut ctx.pack.needles,
            &mut ctx.literal_groups,
        );
    }

    fn compile_pos_regex(
        pat: CompilerStr<'_>,
        _: MatchElement,
        needles_out: &mut Vec<RequiredNeedle>,
        ctx: &mut ShapeCtx<'_>,
    ) -> Result<CompiledByteRegex, DirectCompileError> {
        screening_policy::compile_pos_regex_positive(pat, needles_out, ctx)
    }

    fn compile_child(
        edge_seal: Seal,
        target: &StructuralMatch,
        ctx: &mut ShapeCtx<'_>,
    ) -> Result<CompiledShape, DirectCompileError> {
        if classify::pos_seal(edge_seal) == Flag::Raised {
            compile_shape_with::<PositiveScreen>(target, ctx)
        } else {
            compile_shape_with::<NoScreen>(target, ctx)
        }
    }
}

/// Non-positive branch policy (no pre-parse screening).
struct NoScreen;

impl ShapeScreenPolicy for NoScreen {
    fn screen_words(_: &[Box<[u8]>], _: &mut ShapeCtx<'_>) {}

    fn compile_pos_regex(
        pat: CompilerStr<'_>,
        _: MatchElement,
        needles_out: &mut Vec<RequiredNeedle>,
        _: &mut ShapeCtx<'_>,
    ) -> Result<CompiledByteRegex, DirectCompileError> {
        screening_policy::compile_pos_regex_unscreened(pat, needles_out)
    }

    fn compile_child(
        _: Seal,
        target: &StructuralMatch,
        ctx: &mut ShapeCtx<'_>,
    ) -> Result<CompiledShape, DirectCompileError> {
        compile_shape_with::<NoScreen>(target, ctx)
    }
}

/// Accumulated local tests lowered from a `StructuralMatch`'s test list.
struct ShapeTestAccum {
    /// Required structural tags.
    tags: Vec<KindBits>,
    /// Intersected operator spelling filter.
    op_spellings: OpSpellingFilter,
    /// Excluded operator spellings.
    exclude_op_spellings: Vec<Box<[u8]>>,
    /// Required source-text disjunction groups.
    source_one_of: Vec<Box<[Box<[u8]>]>>,
    /// Excluded source-text literals.
    exclude_source_one_of: Vec<Box<[u8]>>,
    /// Positive regex/prefix/suffix tests.
    matches: Vec<CompiledRegex>,
    /// Negative regex/prefix/suffix tests.
    excludes: Vec<CompiledRegex>,
    /// Required byte needles derived from positive regexes.
    needles: Vec<RequiredNeedle>,
    /// Whether the shape requires matching at the start of a line.
    line_head: Flag,
    /// Optional exact line-number constraint.
    line_exact: LineExact,
    /// Capture group extraction pattern, if any.
    capture_pattern: CapturePattern,
    /// Inline constant fact tests.
    fact_tests: Vec<CompiledFactTest>,
    /// Inline structural join tests.
    join_tests: Vec<CompiledJoinTest>,
}

/// Validates and appends a `StructuralTest::Fact` entry into `acc`.
fn apply_fact_test(
    element: MatchElement,
    kinds: &[KindBits],
    property: SyntaxProperty,
    comparison: Comparison,
    value: &StructuralFactValue,
    ctx: &mut ShapeCtx<'_>,
    acc: &mut ShapeTestAccum,
) -> Result<(), DirectCompileError> {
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
    let expected = compile_fact_const(comparison, value)?;
    acc.fact_tests.push(CompiledFactTest {
        property,
        operator: comparison,
        expected,
    });
    Ok(())
}

/// Unpacked fields of a `StructuralTest::Join` entry.
#[derive(Clone, Copy)]
struct JoinTestSpec {
    /// Other capture slot referenced by the join.
    other_slot: ryo_language::Count,
    /// Property read from `other_slot`.
    other_prop: MatchProperty,
    /// Property read from the current shape.
    self_prop: MatchProperty,
    /// Comparison operator between properties.
    comparison: Comparison,
}

/// Validates and appends a `StructuralTest::Join` entry into `acc`.
fn apply_join_test(
    element: MatchElement,
    kinds: &[KindBits],
    spec: JoinTestSpec,
    ctx: &mut ShapeCtx<'_>,
    acc: &mut ShapeTestAccum,
) -> Result<(), DirectCompileError> {
    if let MatchProperty::Fact(prop) = spec.other_prop {
        let other_domain = ctx
            .slot_domains
            .get(&spec.other_slot)
            .copied()
            .unwrap_or(SlotCapabilityDomain::Node);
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
    Ok(())
}

/// Applies a regex, line, fact, or join `StructuralTest` to `acc`.
fn apply_regex_or_fact_test<P>(
    test: &StructuralTest,
    element: MatchElement,
    kinds: &[KindBits],
    ctx: &mut ShapeCtx<'_>,
    acc: &mut ShapeTestAccum,
) -> Result<(), DirectCompileError>
where
    P: ShapeScreenPolicy,
{
    match test {
        StructuralTest::Matches(pat) | StructuralTest::Capture(pat) => {
            if !matches!(
                element,
                MatchElement::Token | MatchElement::Line | MatchElement::File
            ) {
                return Err(DirectCompileError::InvalidRegex);
            }
            let re =
                P::compile_pos_regex(CompilerStr(pat.as_ref()), element, &mut acc.needles, ctx)?;
            if matches!(test, StructuralTest::Capture(_)) {
                acc.capture_pattern = CapturePattern::Group(Box::new(re));
            } else {
                acc.matches
                    .push(regex_opt::compile_compiled_regex(CompilerStr(
                        pat.as_ref(),
                    ))?);
            }
        }
        StructuralTest::Excludes(pat) => {
            if !matches!(
                element,
                MatchElement::Token | MatchElement::Line | MatchElement::File
            ) {
                return Err(DirectCompileError::InvalidRegex);
            }
            acc.excludes
                .push(regex_opt::compile_compiled_regex(CompilerStr(
                    pat.as_ref(),
                ))?);
        }
        StructuralTest::LineHead => acc.line_head = Flag::Raised,
        StructuralTest::Line(line_num) => acc.line_exact = LineExact::Exact(*line_num),
        StructuralTest::Fact {
            property,
            comparison,
            value,
        } => apply_fact_test(element, kinds, *property, *comparison, value, ctx, acc)?,
        StructuralTest::Join {
            other_slot,
            other_prop,
            self_prop,
            comparison,
        } => apply_join_test(
            element,
            kinds,
            JoinTestSpec {
                other_slot: *other_slot,
                other_prop: *other_prop,
                self_prop: *self_prop,
                comparison: *comparison,
            },
            ctx,
            acc,
        )?,
        StructuralTest::Tag(_)
        | StructuralTest::OpSpelling(_)
        | StructuralTest::ExcludeOpSpelling(_)
        | StructuralTest::Source(_)
        | StructuralTest::SourceOneOf(_)
        | StructuralTest::ExcludeSourceOneOf(_)
        | StructuralTest::StartsWith(_)
        | StructuralTest::NotStartsWith(_)
        | StructuralTest::EndsWith(_)
        | StructuralTest::NotEndsWith(_) => {}
    }
    Ok(())
}

/// Applies a single `StructuralTest` to the shape test accumulator and screening context.
fn apply_structural_test<P>(
    test: &StructuralTest,
    element: MatchElement,
    kinds: &[KindBits],
    ctx: &mut ShapeCtx<'_>,
    acc: &mut ShapeTestAccum,
) -> Result<(), DirectCompileError>
where
    P: ShapeScreenPolicy,
{
    match test {
        StructuralTest::Tag(tag_set) => {
            if tag_set.is_empty() {
                return Err(DirectCompileError::InvalidRegex);
            }
            if acc.tags.is_empty() {
                acc.tags.clone_from(tag_set);
            } else {
                intersect_tags(&mut acc.tags, tag_set);
            }
        }
        StructuralTest::OpSpelling(words) => {
            let next: Box<[Box<[u8]>]> = words
                .iter()
                .map(|word| word.as_ref().as_bytes().into())
                .collect();
            P::screen_words(&next, ctx);
            let prev = std::mem::replace(&mut acc.op_spellings, OpSpellingFilter::Any);
            acc.op_spellings = intersect_op_filter(prev, next);
        }
        StructuralTest::ExcludeOpSpelling(words) => {
            acc.exclude_op_spellings
                .extend(words.iter().map(|word| word.as_ref().as_bytes().into()));
        }
        StructuralTest::Source(word) => {
            let set: Box<[Box<[u8]>]> = Box::new([word.as_ref().as_bytes().into()]);
            P::screen_words(&set, ctx);
            acc.source_one_of.push(set);
        }
        StructuralTest::SourceOneOf(words) => {
            let set: Box<[Box<[u8]>]> = words
                .iter()
                .map(|word| word.as_ref().as_bytes().into())
                .collect();
            P::screen_words(&set, ctx);
            acc.source_one_of.push(set);
        }
        StructuralTest::ExcludeSourceOneOf(words) => {
            acc.exclude_source_one_of
                .extend(words.iter().map(|word| word.as_ref().as_bytes().into()));
        }
        StructuralTest::StartsWith(word) => {
            let bytes: Box<[u8]> = word.as_ref().as_bytes().into();
            P::screen_words(std::slice::from_ref(&bytes), ctx);
            acc.matches.push(CompiledRegex::StartsWith(bytes));
        }
        StructuralTest::NotStartsWith(word) => {
            acc.excludes
                .push(CompiledRegex::StartsWith(word.as_ref().as_bytes().into()));
        }
        StructuralTest::EndsWith(word) => {
            let bytes: Box<[u8]> = word.as_ref().as_bytes().into();
            P::screen_words(std::slice::from_ref(&bytes), ctx);
            acc.matches.push(CompiledRegex::EndsWith(bytes));
        }
        StructuralTest::NotEndsWith(word) => {
            acc.excludes
                .push(CompiledRegex::EndsWith(word.as_ref().as_bytes().into()));
        }
        StructuralTest::Matches(_)
        | StructuralTest::Capture(_)
        | StructuralTest::Excludes(_)
        | StructuralTest::LineHead
        | StructuralTest::Line(_)
        | StructuralTest::Fact { .. }
        | StructuralTest::Join { .. } => {
            apply_regex_or_fact_test::<P>(test, element, kinds, ctx, acc)?;
        }
    }
    Ok(())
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
        let owner_domain = ctx.slot_domains.get(&owner).copied().unwrap_or_else(|| {
            shape_validate::classify_element_domain(shape.element, &shape.kinds, ctx.node_kinds)
        });
        let sibling_domain = ctx.slot_domains.get(&sibling).copied().unwrap_or_else(|| {
            shape_validate::classify_element_domain(
                edge.target.element,
                &edge.target.kinds,
                ctx.node_kinds,
            )
        });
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

/// Validates fact property support on a single wrapper branch's structural tests.
fn validate_wrapper_branch_tests(
    tests: &[StructuralTest],
    ctx: &mut ShapeCtx<'_>,
) -> Result<(), DirectCompileError> {
    for test in tests {
        if let StructuralTest::Fact { property, .. } = test {
            shape_validate::require_property_supported(
                ctx.pack.capabilities.supported_properties,
                *property,
            )?;
            if classify::is_flow(*property) == Flag::Raised {
                ctx.needs_cfg = Flag::Raised;
            }
        }
    }
    Ok(())
}

/// Validates syntax kind bounds and fact capabilities across an edge's `EdgePath`.
fn validate_edge_through(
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
                validate_wrapper_branch_tests(&branch.tests, ctx)?;
            }
            Ok(())
        }
    }
}

/// Lowers a single outgoing structural edge of `shape`.
fn compile_one_edge<P>(
    shape: &StructuralMatch,
    edge: &StructuralEdge,
    ctx: &mut ShapeCtx<'_>,
) -> Result<CompiledEdge, DirectCompileError>
where
    P: ShapeScreenPolicy,
{
    if shape.element != MatchElement::Line
        && matches!(
            edge.navigation,
            Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
        )
    {
        ctx.needs_tokens = Flag::Raised;
    }
    validate_edge_key_capabilities(shape, edge, ctx)?;
    validate_edge_through(&edge.through, ctx)?;
    let target = P::compile_child(edge.seal, &edge.target, ctx)?;
    let id = ctx.pack.next_edge;
    ctx.pack.next_edge = EdgeId(id.0.wrapping_add(1).max(1));
    Ok(CompiledEdge {
        id,
        navigation: edge.navigation,
        through: edge.through.clone(),
        seal: edge.seal,
        key: edge.key,
        order_guard: KeyOrderGuard::Any,
        skip_descend_mask: KindMask::EMPTY,
        row_independent: Flag::Lowered,
        target,
    })
}

/// Lowers and topologically orders all outgoing structural edges of `shape`.
fn compile_shape_edges<P>(
    shape: &StructuralMatch,
    ctx: &mut ShapeCtx<'_>,
) -> Result<Vec<CompiledEdge>, DirectCompileError>
where
    P: ShapeScreenPolicy,
{
    let mut edges = Vec::with_capacity(shape.edges.len());
    for edge in &shape.edges {
        edges.push(compile_one_edge::<P>(shape, edge, ctx)?);
    }
    if ctx.has_window == Flag::Raised {
        shape_validate::order_edges_with_window(&mut edges)?;
    } else {
        shape_validate::order_edges_without_window(&mut edges)?;
    }
    Ok(edges)
}

/// Builds a `TokenSelection` mask from validated in-vocabulary `kinds`.
fn build_kind_selection(kinds: &[KindBits]) -> Result<TokenSelection, DirectCompileError> {
    if kinds.is_empty() {
        return Ok(TokenSelection::All);
    }
    let mut mask = KindMask::EMPTY;
    for &kind in kinds {
        if usize::from(u16::from(kind)) >= KIND_MASK_BITS {
            return Err(DirectCompileError::InvalidCapture);
        }
        mask.extend([kind]);
    }
    Ok(TokenSelection::Only(mask))
}

/// Summary of capture and navigation flags derived from a shape's lowered edges.
struct ShapeEdgeFlags {
    /// Whether the shape or any binding edge exports captures.
    has_captures: Flag,
    /// Whether any positive node edge navigates `After`.
    requires_after: Flag,
    /// Whether any positive node edge navigates `Before`.
    requires_before: Flag,
    /// Whether evaluating this shape requires parent-pointer tracking.
    needs_parent: Flag,
}

/// Derives capture, sibling-direction, and parent-tracking flags for a compiled shape.
fn compute_shape_edge_flags(
    shape: &StructuralMatch,
    edges: &[CompiledEdge],
    ctx: &ShapeCtx<'_>,
) -> ShapeEdgeFlags {
    let has_captures = if shape.capture != CaptureMode::Local
        || edges.iter().any(|edge| {
            classify::bind_seal(edge.seal) == Flag::Raised
                && edge.target.has_captures == Flag::Raised
                && (matches!(edge.key, EdgeKey::Unkeyed)
                    || shape_validate::shape_has_exported_capture(
                        &edge.target,
                        &ctx.key_only_slots,
                    ) == Flag::Raised)
        }) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let requires_after = if edges.iter().any(|edge| {
        classify::pos_seal(edge.seal) == Flag::Raised
            && edge.navigation == Navigation::After
            && edge.target.element == MatchElement::Node
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let requires_before = if edges.iter().any(|edge| {
        classify::pos_seal(edge.seal) == Flag::Raised
            && edge.navigation == Navigation::Before
            && edge.target.element == MatchElement::Node
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let needs_parent = if ctx.uses_index == Flag::Raised
        || ctx.needs_anc_capture == Flag::Raised
        || shape.element != MatchElement::Node
        || edges.iter().any(|edge| {
            matches!(
                edge.navigation,
                Navigation::Parent
                    | Navigation::Nearest
                    | Navigation::Ancestor
                    | Navigation::After
                    | Navigation::Before
                    | Navigation::Prev
                    | Navigation::Prior
                    | Navigation::Next
                    | Navigation::Leading
            ) || edge.target.needs_parent == Flag::Raised
        }) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    ShapeEdgeFlags {
        has_captures,
        requires_after,
        requires_before,
        needs_parent,
    }
}

/// Lowers a clause root `StructuralMatch` tree into a `CompiledShape`.
pub(super) fn compile_root_shape(
    shape: &StructuralMatch,
    ctx: &mut ShapeCtx<'_>,
) -> Result<CompiledShape, DirectCompileError> {
    compile_shape_with::<RootScreen>(shape, ctx)
}

/// Lowers a `StructuralMatch` tree into a `CompiledShape` under screening policy `P`.
fn compile_shape_with<P>(
    shape: &StructuralMatch,
    ctx: &mut ShapeCtx<'_>,
) -> Result<CompiledShape, DirectCompileError>
where
    P: ShapeScreenPolicy,
{
    let element_is_node_only = shape.element == MatchElement::Element
        && !shape.kinds.is_empty()
        && shape
            .kinds
            .iter()
            .all(|&kind| ctx.node_kinds[kind] == Flag::Raised);
    if !matches!(
        shape.element,
        MatchElement::Node | MatchElement::Line | MatchElement::File
    ) && !element_is_node_only
    {
        ctx.needs_tokens = Flag::Raised;
    }
    for &kind in &shape.kinds {
        if usize::from(u16::from(kind)) >= KIND_MASK_BITS {
            return Err(DirectCompileError::InvalidCapture);
        }
        ctx.max_kind.0 = ctx.max_kind.0.max(usize::from(u16::from(kind)) + 1);
    }
    let kind_mask = build_kind_selection(&shape.kinds)?;
    let mut acc = ShapeTestAccum {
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
    };
    for test in &shape.tests {
        apply_structural_test::<P>(test, shape.element, &shape.kinds, ctx, &mut acc)?;
    }
    let edges = compile_shape_edges::<P>(shape, ctx)?;
    let flags = compute_shape_edge_flags(shape, &edges, ctx);
    Ok(CompiledShape {
        element: shape.element,
        kinds: shape.kinds.clone().into_boxed_slice(),
        kind_mask,
        tags: acc.tags.into_boxed_slice(),
        op_spellings: acc.op_spellings,
        exclude_op_spellings: acc.exclude_op_spellings.into_boxed_slice(),
        source_one_of: acc.source_one_of.into_boxed_slice(),
        exclude_source_one_of: acc.exclude_source_one_of.into_boxed_slice(),
        field_index_tests: Box::new([]),
        fact_tests: acc.fact_tests.into_boxed_slice(),
        fact_or_tests: Box::new([]),
        join_tests: acc.join_tests.into_boxed_slice(),
        matches: acc.matches.into_boxed_slice(),
        excludes: acc.excludes.into_boxed_slice(),
        required_needles: acc.needles.into_boxed_slice(),
        line_head: acc.line_head,
        line_exact: acc.line_exact,
        capture: shape.capture,
        capture_pattern: acc.capture_pattern,
        edges: edges.into_boxed_slice(),
        has_captures: flags.has_captures,
        uses_index: ctx.uses_index,
        requires_after: flags.requires_after,
        requires_before: flags.requires_before,
        needs_parent: flags.needs_parent,
    })
}
