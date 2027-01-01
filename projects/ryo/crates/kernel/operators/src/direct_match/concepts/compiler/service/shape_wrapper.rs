//! Wrapper-branch lowering and tag-set intersection helpers for structural shapes.

use super::super::types::{PackRegexCache, ShapeCtx};
use super::{classify, regex_opt, shape_validate};
use crate::direct_match::concepts::compiler_shape::schema::ShapeEdgeFlags;
use crate::direct_match::concepts::compiler_shape::types::{CompilerStr, WordList};
use crate::direct_match::concepts::program_ir::schema::CompiledEdge;
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledFactTest, CompiledRegex, OpSpellingFilter,
};
use crate::direct_match::concepts::vm_ops::schema::{CompiledChildThrough, CompiledWrapperBranch};
use crate::direct_match::errors::DirectCompileError;
use rustc_hash::FxHashSet;
use ryo_language::{Flag, KindBits};
use ryo_plan::pattern_plan::types::{
    BoundWrapperBranch, CaptureMode, Comparison, EdgeKey, EdgePath, MatchElement, Navigation,
    StructuralFactValue, StructuralMatch, StructuralTest,
};

/// Intersects `tags` in place with `tag_set` using an O(N) hash set lookup.
pub(super) fn intersect_tags(tags: &mut Vec<KindBits>, tag_set: &[KindBits]) {
    let allowed = FxHashSet::from_iter(tag_set.iter().copied());
    let mut write = 0_usize;
    for read in 0..tags.len() {
        if let Some(&tag) = tags.get(read)
            && allowed.contains(&tag)
        {
            if let Some(dst) = tags.get_mut(write) {
                *dst = tag;
            }
            write += 1;
        }
    }
    tags.truncate(write);
}

/// Intersects an existing operator-spelling filter with a new set of allowed spellings.
pub(super) fn intersect_op_filter(current: OpSpellingFilter, next: WordList) -> OpSpellingFilter {
    match current {
        OpSpellingFilter::Impossible => OpSpellingFilter::Impossible,
        OpSpellingFilter::Any if next.0.is_empty() => OpSpellingFilter::Impossible,
        OpSpellingFilter::Any => OpSpellingFilter::OneOf(next.0),
        OpSpellingFilter::OneOf(prev_words) => {
            let allowed = FxHashSet::from_iter(next.0.iter().map(Box::as_ref));
            let kept: Box<[Box<[u8]>]> = prev_words
                .into_iter()
                .filter(|word| allowed.contains(word.as_ref()))
                .collect();
            if kept.is_empty() {
                OpSpellingFilter::Impossible
            } else {
                OpSpellingFilter::OneOf(kept)
            }
        }
    }
}

/// Validates fact property support on a single wrapper branch's structural tests.
pub(super) fn validate_wrapper_branch_tests(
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

/// Compiles a structural fact test's right-hand constant or cached regex value.
pub(super) fn compile_fact_const(
    comparison: Comparison,
    value: &StructuralFactValue,
    cache: &mut PackRegexCache,
) -> Result<CompiledFactConst, DirectCompileError> {
    match (comparison, value) {
        (Comparison::Matches | Comparison::Excludes, StructuralFactValue::Bytes(word)) => {
            Ok(CompiledFactConst::Regex(Box::new(
                regex_opt::compile_compiled_regex(CompilerStr(word.as_ref()), cache)?,
            )))
        }
        (_, StructuralFactValue::Number(num)) => Ok(CompiledFactConst::Number(i64::from(*num))),
        (_, StructuralFactValue::Bytes(word)) => {
            Ok(CompiledFactConst::Bytes(word.as_ref().as_bytes().into()))
        }
        (_, StructuralFactValue::ByteSet(words)) => Ok(CompiledFactConst::ByteSet(
            words
                .iter()
                .map(|word| word.as_ref().as_bytes().into())
                .collect(),
        )),
    }
}

/// Lowers one wrapper branch of a `ThroughAny` child path into `CompiledWrapperBranch`.
fn compile_wrapper_branch(
    branch: &BoundWrapperBranch,
) -> Result<CompiledWrapperBranch, DirectCompileError> {
    let cap = branch.tests.len();
    let mut exclude_op_cap = 0_usize;
    let mut exclude_source_cap = 0_usize;
    for test in &branch.tests {
        match test {
            StructuralTest::ExcludeOp(_) => exclude_op_cap += 1_usize,
            StructuralTest::ExcludeOpSpelling(words) => exclude_op_cap += words.len(),
            StructuralTest::ExcludeSource(_) => exclude_source_cap += 1_usize,
            StructuralTest::ExcludeSourceOneOf(words) => exclude_source_cap += words.len(),
            StructuralTest::Tag(_)
            | StructuralTest::Op(_)
            | StructuralTest::OpSpelling(_)
            | StructuralTest::Source(_)
            | StructuralTest::SourceOneOf(_)
            | StructuralTest::StartsWith(_)
            | StructuralTest::NotStartsWith(_)
            | StructuralTest::EndsWith(_)
            | StructuralTest::NotEndsWith(_)
            | StructuralTest::Fact { .. }
            | StructuralTest::Matches(_)
            | StructuralTest::Excludes(_)
            | StructuralTest::Capture(_)
            | StructuralTest::Line(_)
            | StructuralTest::LineHead
            | StructuralTest::Join { .. } => {}
        }
    }
    let mut tags = Vec::new();
    let mut op_spellings = OpSpellingFilter::Any;
    let mut exclude_op_spellings = Vec::with_capacity(exclude_op_cap);
    let mut source_one_of: Vec<Box<[Box<[u8]>]>> = Vec::with_capacity(cap);
    let mut exclude_source_one_of = Vec::with_capacity(exclude_source_cap);
    let mut fact_tests = Vec::with_capacity(cap);
    let mut matches = Vec::with_capacity(cap);
    let mut excludes = Vec::with_capacity(cap);
    let mut local_cache = regex_opt::empty_regex_cache();
    for test in &branch.tests {
        match test {
            StructuralTest::Tag(tag_set) => {
                if tag_set.is_empty() {
                    return Err(DirectCompileError::InvalidRegex);
                }
                if tags.is_empty() {
                    tags.clone_from(tag_set);
                } else {
                    intersect_tags(&mut tags, tag_set);
                }
            }
            StructuralTest::Op(word) => {
                let next = WordList(Box::new([word.as_ref().as_bytes().into()]));
                op_spellings = intersect_op_filter(op_spellings, next);
            }
            StructuralTest::ExcludeOp(word) => {
                exclude_op_spellings.push(word.as_ref().as_bytes().into());
            }
            StructuralTest::OpSpelling(words) => {
                let next = WordList(
                    words
                        .iter()
                        .map(|word| word.as_ref().as_bytes().into())
                        .collect(),
                );
                op_spellings = intersect_op_filter(op_spellings, next);
            }
            StructuralTest::ExcludeOpSpelling(words) => {
                exclude_op_spellings
                    .extend(words.iter().map(|word| word.as_ref().as_bytes().into()));
            }
            StructuralTest::Source(word) => {
                source_one_of.push(Box::new([word.as_ref().as_bytes().into()]));
            }
            StructuralTest::ExcludeSource(word) => {
                exclude_source_one_of.push(word.as_ref().as_bytes().into());
            }
            StructuralTest::SourceOneOf(words) => {
                source_one_of.push(
                    words
                        .iter()
                        .map(|word| word.as_ref().as_bytes().into())
                        .collect(),
                );
            }
            StructuralTest::ExcludeSourceOneOf(words) => {
                exclude_source_one_of
                    .extend(words.iter().map(|word| word.as_ref().as_bytes().into()));
            }
            StructuralTest::StartsWith(word) => {
                matches.push(CompiledRegex::StartsWith(word.as_ref().as_bytes().into()));
            }
            StructuralTest::NotStartsWith(word) => {
                excludes.push(CompiledRegex::StartsWith(word.as_ref().as_bytes().into()));
            }
            StructuralTest::EndsWith(word) => {
                matches.push(CompiledRegex::EndsWith(word.as_ref().as_bytes().into()));
            }
            StructuralTest::NotEndsWith(word) => {
                excludes.push(CompiledRegex::EndsWith(word.as_ref().as_bytes().into()));
            }
            StructuralTest::Fact {
                property,
                comparison,
                value,
            } => {
                let expected = compile_fact_const(*comparison, value, &mut local_cache)?;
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

/// Copies an `EdgePath`, copying scalar variants inline and cloning wrapper payloads only when present.
pub(super) fn copy_edge_path(through: &EdgePath) -> EdgePath {
    match through {
        EdgePath::Direct => EdgePath::Direct,
        EdgePath::Through(wrapper) => EdgePath::Through(*wrapper),
        EdgePath::Outside(stops) => EdgePath::Outside(stops.clone()),
        EdgePath::ThroughAny(branches) => EdgePath::ThroughAny(branches.clone()),
    }
}

/// Lowers an edge's wrapper-traversal `EdgePath` into a `CompiledChildThrough`.
pub(super) fn compile_child_through(
    through: &EdgePath,
) -> Result<CompiledChildThrough, DirectCompileError> {
    match through {
        EdgePath::Direct | EdgePath::Outside(_) => Ok(CompiledChildThrough::Direct),
        EdgePath::Through(wrapper) => Ok(CompiledChildThrough::Through(*wrapper)),
        EdgePath::ThroughAny(branches) => {
            let compiled: Box<[CompiledWrapperBranch]> = branches
                .iter()
                .map(compile_wrapper_branch)
                .collect::<Result<Box<[_]>, _>>()?;
            Ok(CompiledChildThrough::ThroughAny(compiled))
        }
    }
}

/// Derives capture, sibling-direction, and parent-tracking flags for a compiled shape.
pub(super) fn compute_shape_edge_flags(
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
            ) || (edge.navigation == Navigation::Descendant && edge.key != EdgeKey::Unkeyed)
                || edge.target.needs_parent == Flag::Raised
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
