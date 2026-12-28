//! Structural shape lowering into `CompiledShape`.

/// Wrapper-branch lowering and tag-set intersection helpers.
mod wrapper;

pub(super) use self::wrapper::compile_child_through;

use self::wrapper::{
    OpFilterAcc, build_kind_selection, compile_fact_const, compute_shape_edge_flags,
    copy_edge_path, intersect_tags, validate_wrapper_branch_tests,
};
use super::super::constants::KIND_MASK_BITS;
use super::super::types::{CompilerStr, ShapeCtx, SlotCapabilityDomain, WordSlice};
use super::screening_policy::CompiledPosRegex;
use super::{classify, regex_opt, screening, screening_policy, shape_validate};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledFactTest, CompiledJoinTest, CompiledRegex, EdgeId, JoinAffix,
    JoinTarget, KeyOrderGuard, LineExact, RequiredNeedle,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_language::{Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    Comparison, EdgeKey, EdgePath, MatchElement, MatchProperty, Navigation, Seal, StructuralEdge,
    StructuralFactValue, StructuralMatch, StructuralTest,
};

/// Compile-time screening policy for iterative structural shape lowering.
trait ShapeScreenPolicy {
    /// Registers literal screening words into `ctx` when active.
    fn screen_words(words: &[Box<[u8]>], ctx: &mut ShapeCtx<'_>);

    /// Compiles a positive regex pattern and applies this policy's screening rules.
    fn compile_pos_regex(
        pat: CompilerStr<'_>,
        element: MatchElement,
        ctx: &mut ShapeCtx<'_>,
    ) -> Result<CompiledPosRegex, DirectCompileError>;

    /// Builds the child worklist step across an edge with `edge_seal`.
    fn child_step(target: &StructuralMatch, edge_seal: Seal) -> CompileShapeStep<'_>;
}

/// Clause-root screening policy (positive literals, CI words, and whole-file regex screens).
struct RootScreenPolicy;

impl ShapeScreenPolicy for RootScreenPolicy {
    fn screen_words(words: &[Box<[u8]>], ctx: &mut ShapeCtx<'_>) {
        screening::LiteralScreenSink {
            needles: &mut ctx.pack.needles,
            groups: &mut ctx.literal_groups,
        }
        .screen_words(WordSlice(words));
    }

    fn compile_pos_regex(
        pat: CompilerStr<'_>,
        element: MatchElement,
        ctx: &mut ShapeCtx<'_>,
    ) -> Result<CompiledPosRegex, DirectCompileError> {
        screening_policy::compile_pos_regex_root(pat, element, ctx)
    }

    fn child_step(target: &StructuralMatch, edge_seal: Seal) -> CompileShapeStep<'_> {
        if classify::pos_seal(edge_seal) == Flag::Raised {
            CompileShapeStep::EnterPositive(target)
        } else {
            CompileShapeStep::EnterUnscreened(target)
        }
    }
}

/// Non-root positive branch screening policy (literals and CI words, without whole-file regex screens).
struct PositiveScreenPolicy;

impl ShapeScreenPolicy for PositiveScreenPolicy {
    fn screen_words(words: &[Box<[u8]>], ctx: &mut ShapeCtx<'_>) {
        screening::LiteralScreenSink {
            needles: &mut ctx.pack.needles,
            groups: &mut ctx.literal_groups,
        }
        .screen_words(WordSlice(words));
    }

    fn compile_pos_regex(
        pat: CompilerStr<'_>,
        _: MatchElement,
        ctx: &mut ShapeCtx<'_>,
    ) -> Result<CompiledPosRegex, DirectCompileError> {
        screening_policy::compile_pos_regex_positive(pat, ctx)
    }

    fn child_step(target: &StructuralMatch, edge_seal: Seal) -> CompileShapeStep<'_> {
        if classify::pos_seal(edge_seal) == Flag::Raised {
            CompileShapeStep::EnterPositive(target)
        } else {
            CompileShapeStep::EnterUnscreened(target)
        }
    }
}

/// Non-positive branch policy (no pre-parse screening).
struct UnscreenedPolicy;

impl ShapeScreenPolicy for UnscreenedPolicy {
    fn screen_words(_: &[Box<[u8]>], _: &mut ShapeCtx<'_>) {}

    fn compile_pos_regex(
        pat: CompilerStr<'_>,
        _: MatchElement,
        _: &mut ShapeCtx<'_>,
    ) -> Result<CompiledPosRegex, DirectCompileError> {
        screening_policy::compile_pos_regex_unscreened(pat)
    }

    fn child_step(target: &StructuralMatch, _: Seal) -> CompileShapeStep<'_> {
        CompileShapeStep::EnterUnscreened(target)
    }
}

/// Accumulated local tests lowered from a `StructuralMatch`'s test list.
struct ShapeTestAccum {
    /// Required structural tags.
    tags: Vec<KindBits>,
    /// Intersected operator spelling filter accumulator.
    op_spellings: OpFilterAcc,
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

/// Cohesive lowering state applying a shape's local `StructuralTest`s into `acc`.
struct ShapeTestLowerer<'a, 'b> {
    /// Shared shape lowering context.
    ctx: &'a mut ShapeCtx<'b>,
    /// Element domain of the current shape.
    element: MatchElement,
    /// Syntax kinds of the current shape.
    kinds: &'a [KindBits],
    /// Accumulated local predicates.
    acc: ShapeTestAccum,
}

impl<'a, 'b> ShapeTestLowerer<'a, 'b> {
    /// Creates an empty local test lowerer for `(element, kinds)`.
    fn new(ctx: &'a mut ShapeCtx<'b>, element: MatchElement, kinds: &'a [KindBits]) -> Self {
        Self {
            ctx,
            element,
            kinds,
            acc: ShapeTestAccum {
                tags: Vec::new(),
                op_spellings: OpFilterAcc::new(),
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
        }
    }

    /// Validates and appends a `StructuralTest::Fact` entry.
    fn apply_fact_test(
        &mut self,
        property: SyntaxProperty,
        comparison: Comparison,
        value: &StructuralFactValue,
    ) -> Result<(), DirectCompileError> {
        shape_validate::require_element_property_supported(
            self.ctx.pack.capabilities,
            self.element,
            self.kinds,
            self.ctx.node_kinds,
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
            self.ctx.needs_cfg = Flag::Raised;
        }
        let expected = compile_fact_const(comparison, value)?;
        self.acc.fact_tests.push(CompiledFactTest {
            property,
            operator: comparison,
            expected,
        });
        Ok(())
    }

    /// Validates and appends a `StructuralTest::Join` entry.
    fn apply_join_test(&mut self, spec: JoinTestSpec) -> Result<(), DirectCompileError> {
        if let MatchProperty::Fact(prop) = spec.other_prop {
            let other_domain = match self.ctx.slot_domains.get(&spec.other_slot) {
                Some(&domain) => domain,
                None => SlotCapabilityDomain::Node,
            };
            shape_validate::require_domain_property_supported(
                self.ctx.pack.capabilities,
                other_domain,
                prop,
            )?;
            if classify::is_flow(prop) == Flag::Raised {
                self.ctx.needs_cfg = Flag::Raised;
            }
        }
        if let MatchProperty::Fact(prop) = spec.self_prop {
            shape_validate::require_element_property_supported(
                self.ctx.pack.capabilities,
                self.element,
                self.kinds,
                self.ctx.node_kinds,
                prop,
            )?;
            if classify::is_flow(prop) == Flag::Raised {
                self.ctx.needs_cfg = Flag::Raised;
            }
        }
        if spec.other_prop == MatchProperty::FieldIndex
            || spec.self_prop == MatchProperty::FieldIndex
        {
            self.ctx.uses_index = Flag::Raised;
        }
        self.acc.join_tests.push(CompiledJoinTest {
            other: JoinTarget::Slot(spec.other_slot),
            other_prop: spec.other_prop,
            other_affix: JoinAffix::None,
            self_prop: spec.self_prop,
            self_affix: JoinAffix::None,
            operator: spec.comparison,
        });
        Ok(())
    }

    /// Applies a positive/negative regex or capture test under screening policy `P`.
    fn apply_regex_test<P>(&mut self, test: &StructuralTest) -> Result<(), DirectCompileError>
    where
        P: ShapeScreenPolicy,
    {
        if !matches!(
            self.element,
            MatchElement::Token | MatchElement::Line | MatchElement::File
        ) {
            return Err(DirectCompileError::InvalidRegex);
        }
        match test {
            StructuralTest::Matches(pat) | StructuralTest::Capture(pat) => {
                let compiled =
                    P::compile_pos_regex(CompilerStr(pat.as_ref()), self.element, self.ctx)?;
                self.acc.needles.extend(compiled.needles);
                if matches!(test, StructuralTest::Capture(_)) {
                    self.acc.capture_pattern = CapturePattern::Group(Box::new(compiled.regex));
                } else {
                    self.acc
                        .matches
                        .push(regex_opt::compile_compiled_regex(CompilerStr(
                            pat.as_ref(),
                        ))?);
                }
            }
            StructuralTest::Excludes(pat) => {
                self.acc
                    .excludes
                    .push(regex_opt::compile_compiled_regex(CompilerStr(
                        pat.as_ref(),
                    ))?);
            }
            StructuralTest::Tag(_)
            | StructuralTest::OpSpelling(_)
            | StructuralTest::ExcludeOpSpelling(_)
            | StructuralTest::Source(_)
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
        Ok(())
    }

    /// Applies a single `StructuralTest` under screening policy `P`.
    fn apply_test<P>(&mut self, test: &StructuralTest) -> Result<(), DirectCompileError>
    where
        P: ShapeScreenPolicy,
    {
        match test {
            StructuralTest::Tag(tag_set) => {
                if tag_set.is_empty() {
                    return Err(DirectCompileError::InvalidRegex);
                }
                if self.acc.tags.is_empty() {
                    self.acc.tags.clone_from(tag_set);
                } else {
                    intersect_tags(&mut self.acc.tags, tag_set);
                }
            }
            StructuralTest::OpSpelling(words) => {
                let next: Box<[Box<[u8]>]> = words
                    .iter()
                    .map(|word| word.as_ref().as_bytes().into())
                    .collect();
                P::screen_words(&next, self.ctx);
                self.acc.op_spellings.intersect(next);
            }
            StructuralTest::ExcludeOpSpelling(words) => {
                self.acc
                    .exclude_op_spellings
                    .extend(words.iter().map(|word| word.as_ref().as_bytes().into()));
            }
            StructuralTest::Source(word) => {
                let set: Box<[Box<[u8]>]> = Box::new([word.as_ref().as_bytes().into()]);
                P::screen_words(&set, self.ctx);
                self.acc.source_one_of.push(set);
            }
            StructuralTest::SourceOneOf(words) => {
                let set: Box<[Box<[u8]>]> = words
                    .iter()
                    .map(|word| word.as_ref().as_bytes().into())
                    .collect();
                P::screen_words(&set, self.ctx);
                self.acc.source_one_of.push(set);
            }
            StructuralTest::ExcludeSourceOneOf(words) => {
                self.acc
                    .exclude_source_one_of
                    .extend(words.iter().map(|word| word.as_ref().as_bytes().into()));
            }
            StructuralTest::StartsWith(word) => {
                let bytes: Box<[u8]> = word.as_ref().as_bytes().into();
                P::screen_words(std::slice::from_ref(&bytes), self.ctx);
                self.acc.matches.push(CompiledRegex::StartsWith(bytes));
            }
            StructuralTest::NotStartsWith(word) => {
                self.acc
                    .excludes
                    .push(CompiledRegex::StartsWith(word.as_ref().as_bytes().into()));
            }
            StructuralTest::EndsWith(word) => {
                let bytes: Box<[u8]> = word.as_ref().as_bytes().into();
                P::screen_words(std::slice::from_ref(&bytes), self.ctx);
                self.acc.matches.push(CompiledRegex::EndsWith(bytes));
            }
            StructuralTest::NotEndsWith(word) => {
                self.acc
                    .excludes
                    .push(CompiledRegex::EndsWith(word.as_ref().as_bytes().into()));
            }
            StructuralTest::Matches(_)
            | StructuralTest::Capture(_)
            | StructuralTest::Excludes(_) => self.apply_regex_test::<P>(test)?,
            StructuralTest::LineHead => self.acc.line_head = Flag::Raised,
            StructuralTest::Line(line_num) => self.acc.line_exact = LineExact::Exact(*line_num),
            StructuralTest::Fact {
                property,
                comparison,
                value,
            } => self.apply_fact_test(*property, *comparison, value)?,
            StructuralTest::Join {
                other_slot,
                other_prop,
                self_prop,
                comparison,
            } => self.apply_join_test(JoinTestSpec {
                other_slot: *other_slot,
                other_prop: *other_prop,
                self_prop: *self_prop,
                comparison: *comparison,
            })?,
        }
        Ok(())
    }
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

/// Deferred assembly frame for iterative `compile_root_shape`.
struct CompileShapeFrame<'a> {
    /// Original source shape awaiting assembled child edges.
    shape: &'a StructuralMatch,
    /// Pre-validated token selection kind mask.
    kind_mask: TokenSelection,
    /// Accumulated local predicates for `shape`.
    acc: ShapeTestAccum,
}

/// Worklist item for stack-independent iterative `CompiledShape` lowering.
enum CompileShapeStep<'a> {
    /// Lower clause-root `shape` with full root screening.
    EnterRoot(&'a StructuralMatch),
    /// Lower positive-branch `shape` with literal/regex screening.
    EnterPositive(&'a StructuralMatch),
    /// Lower non-positive `shape` without pre-parse screening.
    EnterUnscreened(&'a StructuralMatch),
    /// Assemble `CompiledEdge`s from compiled child results and construct `CompiledShape`.
    Finish(Box<CompileShapeFrame<'a>>),
}

/// Stateful iterative lowering driver for `StructuralMatch` trees.
struct ShapeCompiler<'a, 'b, 's> {
    /// Shared shape lowering context.
    ctx: &'a mut ShapeCtx<'b>,
    /// Explicit DFS worklist stack.
    work: Vec<CompileShapeStep<'s>>,
    /// Post-order compiled child shapes awaiting parent assembly.
    results: Vec<CompiledShape>,
    /// Reusable edge buffer assembled per finished shape frame.
    edges_scratch: Vec<CompiledEdge>,
}

impl<'a, 'b, 's> ShapeCompiler<'a, 'b, 's> {
    /// Creates an iterative compiler seeded with the clause root `shape`.
    fn new(shape: &'s StructuralMatch, ctx: &'a mut ShapeCtx<'b>) -> Self {
        Self {
            ctx,
            work: vec![CompileShapeStep::EnterRoot(shape)],
            results: Vec::with_capacity(8),
            edges_scratch: Vec::with_capacity(8),
        }
    }

    /// Validates syntax kind bounds and fact capabilities across an edge's `EdgePath`.
    fn validate_edge_through(&mut self, through: &EdgePath) -> Result<(), DirectCompileError> {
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
                    self.ctx.max_kind.0 = self
                        .ctx
                        .max_kind
                        .0
                        .max(usize::from(u16::from(branch.kind)) + 1);
                    validate_wrapper_branch_tests(&branch.tests, self.ctx)?;
                }
                Ok(())
            }
        }
    }

    /// Validates one outgoing edge of `shape` before descending into its target.
    fn validate_outgoing_edge(
        &mut self,
        shape: &StructuralMatch,
        edge: &StructuralEdge,
    ) -> Result<(), DirectCompileError> {
        if shape.element != MatchElement::Line
            && matches!(
                edge.navigation,
                Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
            )
        {
            self.ctx.needs_tokens = Flag::Raised;
        }
        validate_edge_key_capabilities(shape, edge, self.ctx)?;
        self.validate_edge_through(&edge.through)
    }

    /// Lowers local predicates on `shape`, validates outgoing edges, and pushes child steps.
    fn enter_shape<P>(&mut self, shape: &'s StructuralMatch) -> Result<(), DirectCompileError>
    where
        P: ShapeScreenPolicy,
    {
        let mut all_kinds_are_nodes = !shape.kinds.is_empty();
        for &kind in &shape.kinds {
            if usize::from(u16::from(kind)) >= KIND_MASK_BITS {
                return Err(DirectCompileError::InvalidCapture);
            }
            if self.ctx.node_kinds[kind] == Flag::Lowered {
                all_kinds_are_nodes = false;
            }
            self.ctx.max_kind.0 = self.ctx.max_kind.0.max(usize::from(u16::from(kind)) + 1);
        }
        let element_is_node_only = shape.element == MatchElement::Element && all_kinds_are_nodes;
        if !matches!(
            shape.element,
            MatchElement::Node | MatchElement::Line | MatchElement::File
        ) && !element_is_node_only
        {
            self.ctx.needs_tokens = Flag::Raised;
        }
        let kind_mask = build_kind_selection(&shape.kinds)?;
        let mut lowerer = ShapeTestLowerer::new(self.ctx, shape.element, &shape.kinds);
        for test in &shape.tests {
            lowerer.apply_test::<P>(test)?;
        }
        let acc = lowerer.acc;
        for edge in &shape.edges {
            self.validate_outgoing_edge(shape, edge)?;
        }
        self.work
            .push(CompileShapeStep::Finish(Box::new(CompileShapeFrame {
                shape,
                kind_mask,
                acc,
            })));
        for edge in shape.edges.iter().rev() {
            self.work.push(P::child_step(&edge.target, edge.seal));
        }
        Ok(())
    }

    /// Assembles one `CompiledShape` from `frame` and its compiled child shapes.
    fn finish_shape(
        &mut self,
        frame: CompileShapeFrame<'s>,
    ) -> Result<CompiledShape, DirectCompileError> {
        const RETAIN_CAP: usize = 32;
        let shape = frame.shape;
        let start = self
            .results
            .len()
            .checked_sub(shape.edges.len())
            .ok_or(DirectCompileError::InvalidCapture)?;
        self.edges_scratch.clear();
        if self.edges_scratch.capacity() > RETAIN_CAP {
            self.edges_scratch.shrink_to(RETAIN_CAP);
        }
        let mut drained = self.results.drain(start..);
        for edge in &shape.edges {
            let target = drained.next().ok_or(DirectCompileError::InvalidCapture)?;
            let id = self.ctx.pack.next_edge;
            self.ctx.pack.next_edge = EdgeId(id.0.wrapping_add(1).max(1));
            self.edges_scratch.push(CompiledEdge {
                id,
                navigation: edge.navigation,
                through: copy_edge_path(&edge.through),
                seal: edge.seal,
                key: edge.key,
                order_guard: KeyOrderGuard::Any,
                skip_descend_mask: KindMask::EMPTY,
                row_independent: Flag::Lowered,
                target,
            });
        }
        if self.ctx.has_window == Flag::Raised {
            shape_validate::order_edges_with_window(&mut self.edges_scratch)?;
        } else {
            shape_validate::order_edges_without_window(&mut self.edges_scratch)?;
        }
        let flags = compute_shape_edge_flags(shape, &self.edges_scratch, self.ctx);
        let edges: Box<[CompiledEdge]> = Box::from_iter(self.edges_scratch.drain(..));
        // Direct plan callers and the RyoQL resolver must agree on set semantics.
        let mut kinds = shape.kinds.clone();
        kinds.sort_unstable();
        kinds.dedup();
        Ok(CompiledShape {
            element: shape.element,
            kinds: kinds.into_boxed_slice(),
            kind_mask: frame.kind_mask,
            tags: frame.acc.tags.into_boxed_slice(),
            op_spellings: frame.acc.op_spellings.into_filter(),
            exclude_op_spellings: frame.acc.exclude_op_spellings.into_boxed_slice(),
            source_one_of: frame.acc.source_one_of.into_boxed_slice(),
            exclude_source_one_of: frame.acc.exclude_source_one_of.into_boxed_slice(),
            field_index_tests: Box::new([]),
            fact_tests: frame.acc.fact_tests.into_boxed_slice(),
            fact_or_tests: Box::new([]),
            join_tests: frame.acc.join_tests.into_boxed_slice(),
            matches: frame.acc.matches.into_boxed_slice(),
            excludes: frame.acc.excludes.into_boxed_slice(),
            required_needles: frame.acc.needles.into_boxed_slice(),
            line_head: frame.acc.line_head,
            line_exact: frame.acc.line_exact,
            capture: shape.capture,
            capture_pattern: frame.acc.capture_pattern,
            edges,
            has_captures: flags.has_captures,
            uses_index: self.ctx.uses_index,
            requires_after: flags.requires_after,
            requires_before: flags.requires_before,
            needs_parent: flags.needs_parent,
        })
    }
}

/// Lowers a clause root `StructuralMatch` tree into a `CompiledShape` iteratively (zero recursion).
pub(super) fn compile_root_shape(
    shape: &StructuralMatch,
    ctx: &mut ShapeCtx<'_>,
) -> Result<CompiledShape, DirectCompileError> {
    let mut compiler = ShapeCompiler::new(shape, ctx);
    while let Some(step) = compiler.work.pop() {
        match step {
            CompileShapeStep::EnterRoot(cur) => compiler.enter_shape::<RootScreenPolicy>(cur)?,
            CompileShapeStep::EnterPositive(cur) => {
                compiler.enter_shape::<PositiveScreenPolicy>(cur)?;
            }
            CompileShapeStep::EnterUnscreened(cur) => {
                compiler.enter_shape::<UnscreenedPolicy>(cur)?;
            }
            CompileShapeStep::Finish(frame) => {
                let lowered = compiler.finish_shape(*frame)?;
                compiler.results.push(lowered);
            }
        }
    }
    compiler
        .results
        .pop()
        .ok_or(DirectCompileError::InvalidCapture)
}
