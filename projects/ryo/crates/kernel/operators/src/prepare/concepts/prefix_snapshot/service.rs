//! Snapshot and validated restore for [`SyntaxPrefixProgram`].

use super::interface::PrefixSnapshotServicePort;
use super::types::{
    BytePredicateSnapshot, ChildCountIndex, MatcherIndex, MatcherPlanSnapshot, OptionalEdges,
    OptionalMatcherIndex, OptionalNodeBinding, PatternRegIndex, PrefixDedupSnapshot,
    PrefixFingerprintValue, PrefixMatcherSnapshot, PrefixMaterializeModeSnapshot,
    PrefixNodeBindingSnapshot, PrefixOutColSnapshot, PrefixPhysicalColSnapshot, PrefixTextIndex,
    SnapshotBytes, SnapshotWord, SyntaxPrefixSnapshot, UnionBranchSnapshot,
};
use crate::compare::concepts::glob_pattern::types::TextGlobProgram;
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::constants::MAX_UNION_BRANCHES;
use crate::prepare::concepts::prefix::types::{
    BytePredicate, ChildCountIdx, MatcherPlan, NodeCheck, PatternKindDispatch, PrefixDedup,
    PrefixMatcher, PrefixMatcherId, PrefixMaterializeMode, PrefixNodeBinding, PrefixOutCol,
    PrefixPatternBytes, PrefixPhysicalCol, PrefixReg, PrefixTextId, ProbeStep, SyntaxPrefixProgram,
    TreePattern, UnionBranch,
};
use crate::prepare::concepts::prefix_anchors::service::{
    build_kind_dispatch_words, build_pattern_dispatch_words, compute_fingerprint_from_parts,
};
use crate::prepare::concepts::prefix_pattern_snapshot::interface::PrefixPatternSnapshotServicePort;
use crate::prepare::concepts::snapshot::types::{PatternString, PreparedRestoreFault};
use crate::prepare::concepts::step_snapshot::interface::StepSnapshotServicePort;
use crate::prepare::concepts::step_snapshot::types::PoolEncoder;
use crate::prepare::types::BoundNode;
use instrumentation::Instruments;
use ryo_table::table::types::Count;

/// Deferred union matcher awaiting target matcher validation.
struct DeferredUnion {
    /// Index of the union matcher in the restored matcher table.
    matcher_idx: Count,
    /// Snapshot branches to validate and materialize.
    branches: Vec<UnionBranchSnapshot>,
}

/// Convert a [`PrefixPhysicalCol`] into its snapshot enum.
const fn snap_phys_col(col: PrefixPhysicalCol) -> PrefixPhysicalColSnapshot {
    match col {
        PrefixPhysicalCol::Id => PrefixPhysicalColSnapshot::Id,
        PrefixPhysicalCol::Kind => PrefixPhysicalColSnapshot::Kind,
        PrefixPhysicalCol::Text => PrefixPhysicalColSnapshot::Text,
        PrefixPhysicalCol::File => PrefixPhysicalColSnapshot::File,
        PrefixPhysicalCol::Span => PrefixPhysicalColSnapshot::Span,
        PrefixPhysicalCol::Ordinal => PrefixPhysicalColSnapshot::Ordinal,
        PrefixPhysicalCol::Field => PrefixPhysicalColSnapshot::Field,
    }
}

/// Convert a [`PrefixPhysicalColSnapshot`] back to [`PrefixPhysicalCol`].
const fn restore_phys_col(col: PrefixPhysicalColSnapshot) -> PrefixPhysicalCol {
    match col {
        PrefixPhysicalColSnapshot::Id => PrefixPhysicalCol::Id,
        PrefixPhysicalColSnapshot::Kind => PrefixPhysicalCol::Kind,
        PrefixPhysicalColSnapshot::Text => PrefixPhysicalCol::Text,
        PrefixPhysicalColSnapshot::File => PrefixPhysicalCol::File,
        PrefixPhysicalColSnapshot::Span => PrefixPhysicalCol::Span,
        PrefixPhysicalColSnapshot::Ordinal => PrefixPhysicalCol::Ordinal,
        PrefixPhysicalColSnapshot::Field => PrefixPhysicalCol::Field,
    }
}

/// Convert a [`PrefixOutCol`] into its snapshot enum.
const fn snap_out_col(col: PrefixOutCol) -> PrefixOutColSnapshot {
    match col {
        PrefixOutCol::Tree(reg, phys) => {
            PrefixOutColSnapshot::Tree(PatternRegIndex(reg.0), snap_phys_col(phys))
        }
        PrefixOutCol::Const(kind, word) => PrefixOutColSnapshot::Const(kind, word),
        PrefixOutCol::ConstText(text_id) => {
            PrefixOutColSnapshot::ConstText(PrefixTextIndex(text_id.0))
        }
        PrefixOutCol::ChildCount(reg, idx) => {
            PrefixOutColSnapshot::ChildCount(PatternRegIndex(reg.0), ChildCountIndex(idx.0))
        }
    }
}

/// Convert a [`PrefixDedup`] into its snapshot enum.
const fn snap_dedup(dedup: PrefixDedup) -> PrefixDedupSnapshot {
    match dedup {
        PrefixDedup::None => PrefixDedupSnapshot::None,
        PrefixDedup::Distinct => PrefixDedupSnapshot::Distinct,
    }
}

/// Convert a [`PrefixDedupSnapshot`] back to [`PrefixDedup`].
const fn restore_dedup(dedup: PrefixDedupSnapshot) -> PrefixDedup {
    match dedup {
        PrefixDedupSnapshot::None => PrefixDedup::None,
        PrefixDedupSnapshot::Distinct => PrefixDedup::Distinct,
    }
}

/// Convert a [`PrefixMaterializeMode`] into its snapshot enum.
const fn snap_mode(mode: PrefixMaterializeMode) -> PrefixMaterializeModeSnapshot {
    match mode {
        PrefixMaterializeMode::Direct => PrefixMaterializeModeSnapshot::Direct,
        PrefixMaterializeMode::Fallback => PrefixMaterializeModeSnapshot::Fallback,
    }
}

/// Convert a [`PrefixMaterializeModeSnapshot`] back to [`PrefixMaterializeMode`].
const fn restore_mode(mode: PrefixMaterializeModeSnapshot) -> PrefixMaterializeMode {
    match mode {
        PrefixMaterializeModeSnapshot::Direct => PrefixMaterializeMode::Direct,
        PrefixMaterializeModeSnapshot::Fallback => PrefixMaterializeMode::Fallback,
    }
}

/// Validate a slice of [`PrefixOutColSnapshot`] against a target matcher and text table.
fn restore_out_cols(
    cols: Vec<PrefixOutColSnapshot>,
    matcher: &PrefixMatcher,
    text_count: Count,
) -> Result<Box<[PrefixOutCol]>, PreparedRestoreFault> {
    let (slot_limit, child_count_limit) = match &matcher.plan {
        MatcherPlan::SingleNode { .. } => (1_usize, 0_usize),
        MatcherPlan::TreePattern(pat) => (pat.emit_regs.len(), pat.child_counts.len()),
        MatcherPlan::Union(_) => (0_usize, 0_usize),
    };
    let text_limit = usize::from(text_count);
    cols.into_iter()
        .map(|col| match col {
            PrefixOutColSnapshot::Tree(reg, phys) => {
                if usize::from(reg.0) >= slot_limit {
                    return Err(PreparedRestoreFault::InvalidPrefixRegister);
                }
                Ok(PrefixOutCol::Tree(PrefixReg(reg.0), restore_phys_col(phys)))
            }
            PrefixOutColSnapshot::Const(kind, word) => Ok(PrefixOutCol::Const(kind, word)),
            PrefixOutColSnapshot::ConstText(text_id) => {
                let idx = usize::try_from(text_id.0)
                    .map_err(|_err| PreparedRestoreFault::InvalidPrefixIndex)?;
                if idx >= text_limit {
                    return Err(PreparedRestoreFault::InvalidPrefixIndex);
                }
                Ok(PrefixOutCol::ConstText(PrefixTextId(text_id.0)))
            }
            PrefixOutColSnapshot::ChildCount(reg, idx) => {
                if usize::from(reg.0) >= slot_limit || usize::from(idx.0) >= child_count_limit {
                    return Err(PreparedRestoreFault::InvalidPrefixIndex);
                }
                Ok(PrefixOutCol::ChildCount(
                    PrefixReg(reg.0),
                    ChildCountIdx(idx.0),
                ))
            }
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Vec::into_boxed_slice)
}

/// Validate that every `NodeCheck::seed` inside `check` references a `SingleNode` matcher.
fn validate_seed_target(
    check: &NodeCheck,
    matchers: &[PrefixMatcher],
) -> Result<(), PreparedRestoreFault> {
    if let Some(seed_id) = check.seed {
        let idx =
            usize::try_from(seed_id.0).map_err(|_err| PreparedRestoreFault::InvalidPrefixIndex)?;
        let Some(target) = matchers.get(idx) else {
            return Err(PreparedRestoreFault::InvalidPrefixIndex);
        };
        if !matches!(target.plan, MatcherPlan::SingleNode { .. }) {
            return Err(PreparedRestoreFault::InvalidPrefixIndex);
        }
    }
    Ok(())
}

/// Validate all `NodeCheck::seed` references across `pat`.
fn validate_pattern_seeds(
    pat: &TreePattern,
    matchers: &[PrefixMatcher],
) -> Result<(), PreparedRestoreFault> {
    for node in &pat.nodes {
        validate_seed_target(node, matchers)?;
    }
    for axis in &pat.axes {
        validate_seed_target(&axis.domain, matchers)?;
    }
    for spec in &pat.child_counts {
        validate_seed_target(&spec.child_check, matchers)?;
    }
    for check in &pat.checks {
        validate_seed_target(&check.host_cond, matchers)?;
        for step in &check.steps {
            match step {
                ProbeStep::ToParent { target, .. }
                | ProbeStep::ToChild { target }
                | ProbeStep::ToSibling { target, .. } => validate_seed_target(target, matchers)?,
                ProbeStep::Axis { domain, target, .. } => {
                    validate_seed_target(domain, matchers)?;
                    validate_seed_target(target, matchers)?;
                }
            }
        }
    }
    Ok(())
}

/// Restore deduplicated byte predicates against the compiled regex and glob pools.
fn restore_predicates(
    preds: Vec<BytePredicateSnapshot>,
    regexes: &[regex::bytes::Regex],
    globs: &[TextGlobProgram],
) -> Result<Vec<BytePredicate>, PreparedRestoreFault> {
    preds
        .into_iter()
        .map(|pred| match pred {
            BytePredicateSnapshot::Eq(bytes) => {
                Ok(BytePredicate::Eq(PrefixPatternBytes(bytes.0.into())))
            }
            BytePredicateSnapshot::Ne(bytes) => {
                Ok(BytePredicate::Ne(PrefixPatternBytes(bytes.0.into())))
            }
            BytePredicateSnapshot::InSet(items) => Ok(BytePredicate::InSet(
                items
                    .into_iter()
                    .map(|item| PrefixPatternBytes(item.0.into()))
                    .collect(),
            )),
            BytePredicateSnapshot::NotInSet(items) => Ok(BytePredicate::NotInSet(
                items
                    .into_iter()
                    .map(|item| PrefixPatternBytes(item.0.into()))
                    .collect(),
            )),
            BytePredicateSnapshot::StartsWith(bytes) => Ok(BytePredicate::StartsWith(
                PrefixPatternBytes(bytes.0.into()),
            )),
            BytePredicateSnapshot::EndsWith(bytes) => {
                Ok(BytePredicate::EndsWith(PrefixPatternBytes(bytes.0.into())))
            }
            BytePredicateSnapshot::Regex(pool_id) => {
                let idx = usize::try_from(pool_id.0)
                    .map_err(|_err| PreparedRestoreFault::InvalidPoolIndex)?;
                let compiled = regexes
                    .get(idx)
                    .ok_or(PreparedRestoreFault::InvalidPoolIndex)?;
                Ok(BytePredicate::Regex(compiled.clone()))
            }
            BytePredicateSnapshot::Glob(pool_id) => {
                let idx = usize::try_from(pool_id.0)
                    .map_err(|_err| PreparedRestoreFault::InvalidPoolIndex)?;
                let compiled = globs
                    .get(idx)
                    .ok_or(PreparedRestoreFault::InvalidPoolIndex)?;
                Ok(BytePredicate::Glob(compiled.clone()))
            }
        })
        .collect()
}

impl<S, P, I> PrefixSnapshotService<S, P, I> {
    /// Restore all prefix matchers, validating non-cyclic union branches and single-node seeds.
    fn restore_matchers(
        &self,
        snaps: Vec<PrefixMatcherSnapshot>,
        pred_count: Count,
        text_count: Count,
    ) -> Result<Vec<PrefixMatcher>, PreparedRestoreFault>
    where
        P: PrefixPatternSnapshotServicePort,
    {
        let matcher_count = Count::from(snaps.len());
        let mut deferred_unions: Vec<DeferredUnion> = Vec::new();
        let mut matchers = Vec::with_capacity(snaps.len());

        for (matcher_idx, matcher_snap) in snaps.into_iter().enumerate() {
            let plan = match matcher_snap.matcher_plan {
                MatcherPlanSnapshot::SingleNode {
                    required_kinds,
                    condition,
                    reads_base_text,
                    needs_text,
                    needs_span,
                } => MatcherPlan::SingleNode {
                    required_kinds: required_kinds
                        .into_iter()
                        .map(|word| LiteralWord(word.0))
                        .collect(),
                    condition: self.patterns.restore_condition(condition, pred_count)?,
                    reads_base_text,
                    needs_text,
                    needs_span,
                },
                MatcherPlanSnapshot::TreePattern(pat) => MatcherPlan::TreePattern(Box::new(
                    self.patterns
                        .restore_tree_pattern(*pat, pred_count, matcher_count)?,
                )),
                MatcherPlanSnapshot::Union(branches) => {
                    if branches.is_empty() || branches.len() > MAX_UNION_BRANCHES {
                        return Err(PreparedRestoreFault::InvalidPrefixIndex);
                    }
                    deferred_unions.push(DeferredUnion {
                        matcher_idx: Count::from(matcher_idx),
                        branches,
                    });
                    MatcherPlan::Union(Box::new([]))
                }
            };
            let edges_relation = match matcher_snap.edges_input {
                OptionalEdges::Absent => None,
                OptionalEdges::Relation(rel) => Some(rel),
            };
            matchers.push(PrefixMatcher {
                relation: matcher_snap.tree_relation,
                edges_relation,
                plan,
            });
        }

        for matcher in &matchers {
            if let MatcherPlan::TreePattern(pat) = &matcher.plan {
                validate_pattern_seeds(pat, &matchers)?;
            }
        }

        for deferred in deferred_unions {
            let mut restored_branches = Vec::with_capacity(deferred.branches.len());
            for branch in deferred.branches {
                let target_idx = usize::try_from(branch.branch_matcher.0)
                    .map_err(|_err| PreparedRestoreFault::InvalidPrefixIndex)?;
                let target = matchers
                    .get(target_idx)
                    .ok_or(PreparedRestoreFault::InvalidPrefixIndex)?;
                if matches!(target.plan, MatcherPlan::Union(_)) {
                    return Err(PreparedRestoreFault::InvalidPrefixIndex);
                }
                let output = restore_out_cols(branch.branch_output, target, text_count)?;
                restored_branches.push(UnionBranch {
                    matcher: PrefixMatcherId(branch.branch_matcher.0),
                    output,
                    dedup: restore_dedup(branch.branch_dedup),
                });
            }
            if let Some(slot) = matchers.get_mut(usize::from(deferred.matcher_idx)) {
                slot.plan = MatcherPlan::Union(restored_branches.into_boxed_slice());
            }
        }
        Ok(matchers)
    }
}
/// Convert compiled data and validate it on restore.
#[derive(Clone, Debug)]
pub(super) struct PrefixSnapshotService<S, P, I> {
    /// Shared pool operations.
    steps: S,
    /// Tree pattern conversion.
    patterns: P,

    /// Recorder chosen by the owner.
    instruments: I,
}
impl<S, P, I: Instruments> PrefixSnapshotService<S, P, I> {
    /// Bind dependencies once for encoding and restoration.
    #[must_use = "use the configured service"]
    pub(super) const fn new(steps: S, patterns: P, instruments: I) -> Self {
        Self {
            steps,
            patterns,
            instruments,
        }
    }
}
impl<S: StepSnapshotServicePort, P: PrefixPatternSnapshotServicePort, I: Instruments>
    PrefixSnapshotServicePort for PrefixSnapshotService<S, P, I>
{
    fn snap_matchers(&self, matchers: &[PrefixMatcher]) -> Vec<PrefixMatcherSnapshot> {
        matchers
            .iter()
            .map(|matcher| PrefixMatcherSnapshot {
                tree_relation: matcher.relation,
                edges_input: match matcher.edges_relation {
                    None => OptionalEdges::Absent,
                    Some(rel) => OptionalEdges::Relation(rel),
                },
                matcher_plan: match &matcher.plan {
                    MatcherPlan::SingleNode {
                        required_kinds,
                        condition,
                        reads_base_text,
                        needs_text,
                        needs_span,
                    } => MatcherPlanSnapshot::SingleNode {
                        required_kinds: required_kinds
                            .iter()
                            .map(|word| SnapshotWord(word.0))
                            .collect(),
                        condition: self.patterns.snap_condition(condition),
                        reads_base_text: *reads_base_text,
                        needs_text: *needs_text,
                        needs_span: *needs_span,
                    },
                    MatcherPlan::TreePattern(pat) => MatcherPlanSnapshot::TreePattern(Box::new(
                        self.patterns.snap_tree_pattern(pat),
                    )),
                    MatcherPlan::Union(branches) => MatcherPlanSnapshot::Union(
                        branches
                            .iter()
                            .map(|branch| UnionBranchSnapshot {
                                branch_matcher: MatcherIndex(branch.matcher.0),
                                branch_output: branch
                                    .output
                                    .iter()
                                    .copied()
                                    .map(snap_out_col)
                                    .collect(),
                                branch_dedup: snap_dedup(branch.dedup),
                            })
                            .collect(),
                    ),
                },
            })
            .collect()
    }

    fn snapshot_prefix(
        &self,
        prefix: &SyntaxPrefixProgram,
        pools: &mut PoolEncoder,
    ) -> SyntaxPrefixSnapshot {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::snapshot_prefix)).into(),
            || {
                let byte_predicates = prefix
                    .predicates
                    .iter()
                    .map(|pred| match pred {
                        BytePredicate::Eq(bytes) => {
                            BytePredicateSnapshot::Eq(SnapshotBytes(bytes.0.to_vec()))
                        }
                        BytePredicate::Ne(bytes) => {
                            BytePredicateSnapshot::Ne(SnapshotBytes(bytes.0.to_vec()))
                        }
                        BytePredicate::InSet(items) => BytePredicateSnapshot::InSet(
                            items
                                .iter()
                                .map(|item| SnapshotBytes(item.0.to_vec()))
                                .collect(),
                        ),
                        BytePredicate::NotInSet(items) => BytePredicateSnapshot::NotInSet(
                            items
                                .iter()
                                .map(|item| SnapshotBytes(item.0.to_vec()))
                                .collect(),
                        ),
                        BytePredicate::StartsWith(bytes) => {
                            BytePredicateSnapshot::StartsWith(SnapshotBytes(bytes.0.to_vec()))
                        }
                        BytePredicate::EndsWith(bytes) => {
                            BytePredicateSnapshot::EndsWith(SnapshotBytes(bytes.0.to_vec()))
                        }
                        BytePredicate::Regex(regex) => BytePredicateSnapshot::Regex(
                            self.steps
                                .intern_regex(pools, PatternString(regex.as_str().to_owned())),
                        ),
                        BytePredicate::Glob(glob) => {
                            BytePredicateSnapshot::Glob(self.steps.intern_glob(pools, glob))
                        }
                    })
                    .collect();
                let const_texts = prefix
                    .texts
                    .iter()
                    .map(|text| SnapshotBytes(text.0.to_vec()))
                    .collect();
                let matchers = self.snap_matchers(&prefix.matchers);
                let node_bindings = prefix
                    .node_to_binding
                    .iter()
                    .map(|entry| match entry {
                        None => OptionalNodeBinding::Absent,
                        Some(binding) => OptionalNodeBinding::Bound(PrefixNodeBindingSnapshot {
                            bound_matcher: MatcherIndex(binding.matcher.0),
                            bound_output: binding
                                .output
                                .iter()
                                .copied()
                                .map(snap_out_col)
                                .collect(),
                            bound_dedup: snap_dedup(binding.dedup),
                            bound_mode: snap_mode(binding.mode),
                        }),
                    })
                    .collect();
                let node_matchers = prefix
                    .node_to_matcher
                    .iter()
                    .map(|entry| match entry {
                        None => OptionalMatcherIndex::Absent,
                        Some(id) => OptionalMatcherIndex::Matcher(MatcherIndex(id.0)),
                    })
                    .collect();
                SyntaxPrefixSnapshot {
                    prefix_fingerprint: PrefixFingerprintValue(prefix.fingerprint.0),
                    kind_words: prefix
                        .kind_words_snapshot
                        .iter()
                        .map(|word| SnapshotWord(word.0))
                        .collect(),
                    byte_predicates,
                    const_texts,
                    matchers,
                    node_bindings,
                    node_matchers,
                }
            },
        )
    }
    /// Restore and fully validate a [`SyntaxPrefixSnapshot`] against shared regex/glob pools.
    fn restore_prefix(
        &self,
        snap: SyntaxPrefixSnapshot,
        regexes: &[regex::bytes::Regex],
        globs: &[TextGlobProgram],
        nodes: &[BoundNode],
    ) -> Result<SyntaxPrefixProgram, PreparedRestoreFault> {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::restore_prefix)).into(),
            || {
                let predicates = restore_predicates(snap.byte_predicates, regexes, globs)?;
                let texts: Box<[PrefixPatternBytes]> = snap
                    .const_texts
                    .into_iter()
                    .map(|text| PrefixPatternBytes(text.0.into()))
                    .collect();
                let text_count = Count::from(texts.len());
                let matchers = self.restore_matchers(
                    snap.matchers,
                    Count::from(predicates.len()),
                    text_count,
                )?;

                let expected_nodes = nodes.len();
                if !snap.node_bindings.is_empty() && snap.node_bindings.len() != expected_nodes {
                    return Err(PreparedRestoreFault::InvalidNodeCount);
                }
                let node_to_binding = snap
                    .node_bindings
                    .into_iter()
                    .map(|entry| match entry {
                        OptionalNodeBinding::Absent => Ok(None),
                        OptionalNodeBinding::Bound(binding) => {
                            let target_idx = usize::try_from(binding.bound_matcher.0)
                                .map_err(|_err| PreparedRestoreFault::InvalidPrefixIndex)?;
                            let target = matchers
                                .get(target_idx)
                                .ok_or(PreparedRestoreFault::InvalidPrefixIndex)?;
                            let output =
                                restore_out_cols(binding.bound_output, target, text_count)?;
                            Ok(Some(PrefixNodeBinding {
                                matcher: PrefixMatcherId(binding.bound_matcher.0),
                                output,
                                dedup: restore_dedup(binding.bound_dedup),
                                mode: restore_mode(binding.bound_mode),
                            }))
                        }
                    })
                    .collect::<Result<Vec<_>, _>>()?;

                if !snap.node_matchers.is_empty() && snap.node_matchers.len() != expected_nodes {
                    return Err(PreparedRestoreFault::InvalidNodeCount);
                }
                let node_to_matcher = snap
                    .node_matchers
                    .into_iter()
                    .map(|entry| match entry {
                        OptionalMatcherIndex::Absent => Ok(None),
                        OptionalMatcherIndex::Matcher(id) => {
                            let idx = usize::try_from(id.0)
                                .map_err(|_err| PreparedRestoreFault::InvalidPrefixIndex)?;
                            if idx >= matchers.len() {
                                return Err(PreparedRestoreFault::InvalidPrefixIndex);
                            }
                            Ok(Some(PrefixMatcherId(id.0)))
                        }
                    })
                    .collect::<Result<Vec<_>, _>>()?;

                let mut kind_offsets = Vec::new();
                let mut kind_entries = Vec::new();
                let (kind_words_snapshot, pattern_dispatch) = if snap.kind_words.is_empty() {
                    (Box::default(), PatternKindDispatch::default())
                } else {
                    let literal_words: Box<[LiteralWord]> = snap
                        .kind_words
                        .into_iter()
                        .map(|word| LiteralWord(word.0))
                        .collect();
                    build_kind_dispatch_words(
                        &matchers,
                        &literal_words,
                        &mut kind_offsets,
                        &mut kind_entries,
                    );
                    let pat_disp = build_pattern_dispatch_words(&matchers, &literal_words);
                    (literal_words, pat_disp)
                };

                let fingerprint = compute_fingerprint_from_parts(
                    nodes,
                    &predicates,
                    &texts,
                    &matchers,
                    &node_to_matcher,
                );

                Ok(SyntaxPrefixProgram {
                    fingerprint,
                    kind_words_snapshot,
                    kind_offsets: kind_offsets.into_boxed_slice(),
                    kind_entries: kind_entries.into_boxed_slice(),
                    pattern_dispatch,
                    predicates: predicates.into_boxed_slice(),
                    texts,
                    matchers: matchers.into_boxed_slice(),
                    node_to_binding: node_to_binding.into_boxed_slice(),
                    node_to_matcher: node_to_matcher.into_boxed_slice(),
                })
            },
        )
    }
}
