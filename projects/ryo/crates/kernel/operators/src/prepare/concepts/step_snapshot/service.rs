//! Deduplicating pool encoder/decoder and [`PreparedStep`] snapshot helpers.

use super::types::{PoolEncoder, SnapshotShapeKey};
use crate::compare::concepts::glob_pattern::types::{
    AuthoredGlob, GlobIndex, OwnedGlobText, TextGlobProgram,
};
use crate::compare::types::{
    AnswerScope, BoundBytes, BoundComparison, BoundPredicate, LiteralWord, Membership,
    NumericValue, Scalar, SuccessorInteger, SymbolSet,
};
use crate::kernels::concepts::recipe::types::{
    BoundOperation, PreparedStep, RecipeScope, StepRecipe,
};
use crate::operator_catalog::collections::operators::rank::types::{RankLayers, RankSpelling};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::concepts::arguments::types::FileDomain;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::prefix_snapshot::types::{
    GlobPoolId, RegexPoolId, SnapshotBytes, SnapshotWord,
};
use crate::prepare::concepts::snapshot::types::{
    BoundNodeSnapshot, BoundOperationSnapshot, BoundPredicateSnapshot, CallPoolId,
    CandidatesSnapshot, ConsumersSnapshot, FaultRiskSnapshot, FileDomainSnapshot, FloatBitPattern,
    GlobByteOffset, GlobPoolEntry, InterpretedGlobSnapshot, MembershipSnapshot,
    MultiplicityBlindnessSnapshot, MultiplicitySnapshot, NodeProfileSnapshot, OptionalAdmission,
    OptionalFloatBits, OptionalNodeFault, OptionalPreparedStep, OptionalSuccessor, PatternString,
    PreparedRestoreFault, PreparedStepSnapshot, ProbeReachabilitySnapshot, ProducerSnapshot,
    RankMappingSnapshot, RecipeScopeSnapshot, RelationDepsMask, RelationOverflowSnapshot,
    ScalarSnapshot, ScanSelectivitySnapshot, SelectionSnapshot, ShapePoolId, StopDepsSnapshot,
    StopFlagsBits, SubgraphWeightValue, SuccessorValue, SymbolSetPoolId, TraversalCostSnapshot,
    WordList,
};
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::types::{
    BoundNode, Consumers, FaultRisk, MultiplicityBlindness, NodeProfile, ProbeReachability,
    Producer, RelationOverflow, ScanSelectivity, StopDeps, TraversalCost,
};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_table::{Count, Shape};
use std::sync::Arc;

/// Restored shared pools indexed during prepared-program restoration.
pub(crate) struct RestoredPools {
    /// Restored `Shape` handles.
    pub(crate) shapes: Vec<Shape>,
    /// Compiled `regex::bytes::Regex` handles compiled once per unique pattern.
    pub(crate) regexes: Vec<regex::bytes::Regex>,
    /// Compiled `TextGlobProgram` handles compiled once per unique entry.
    pub(crate) globs: Vec<TextGlobProgram>,
    /// Restored `OperatorCall` pool.
    pub(crate) calls: Vec<OperatorCall>,
    /// Rebuilt `SymbolSet` bitmask handles.
    pub(crate) symbol_sets: Vec<SymbolSet>,
    /// Total node count for validating `PlanNodeId` references.
    pub(crate) node_count: Count,
}

/// Intern `shape` in `pools` and return its dense [`ShapePoolId`].
pub(crate) fn intern_shape(pools: &mut PoolEncoder, shape: &Shape) -> ShapePoolId {
    let key = SnapshotShapeKey(ryo_table::table::service::columns(shape).to_vec());
    if let Some(&existing) = pools.shape_index.get(&key) {
        return existing;
    }
    let id = ShapePoolId(u32::try_from(pools.shapes.len()).unwrap_or(u32::MAX));
    pools.shapes.push(shape.clone());
    let _prev = pools.shape_index.insert(key, id);
    id
}

/// Intern a compiled regex pattern string in `pools` and return its dense [`RegexPoolId`].
pub(crate) fn intern_regex(pools: &mut PoolEncoder, pattern: PatternString) -> RegexPoolId {
    if let Some(&existing) = pools.regex_index.get(&pattern) {
        return existing;
    }
    let id = RegexPoolId(u32::try_from(pools.regexes.len()).unwrap_or(u32::MAX));
    pools.regexes.push(pattern.clone());
    let _prev = pools.regex_index.insert(pattern, id);
    id
}

/// Intern a [`TextGlobProgram`] in `pools` and return its dense [`GlobPoolId`].
pub(crate) fn intern_glob(pools: &mut PoolEncoder, program: &TextGlobProgram) -> GlobPoolId {
    let entry = GlobPoolEntry {
        compiled_patterns: program
            .compiled
            .patterns()
            .iter()
            .cloned()
            .map(PatternString)
            .collect(),
        interpreted: program
            .interpreted
            .iter()
            .map(|glob| InterpretedGlobSnapshot {
                glob_pattern: PatternString(glob.pattern.0.as_ref().to_owned()),
                required_start: GlobByteOffset(
                    u32::try_from(glob.required.start.0).unwrap_or(u32::MAX),
                ),
                required_end: GlobByteOffset(
                    u32::try_from(glob.required.end.0).unwrap_or(u32::MAX),
                ),
            })
            .collect(),
    };
    if let Some(&existing) = pools.glob_index.get(&entry) {
        return existing;
    }
    let id = GlobPoolId(u32::try_from(pools.globs.len()).unwrap_or(u32::MAX));
    pools.globs.push(entry.clone());
    let _prev = pools.glob_index.insert(entry, id);
    id
}

/// Intern an [`OperatorCall`] in `pools` and return its dense [`CallPoolId`].
pub(crate) fn intern_call(pools: &mut PoolEncoder, call: &OperatorCall) -> CallPoolId {
    if let Some(&existing) = pools.call_index.get(call) {
        return existing;
    }
    let id = CallPoolId(u32::try_from(pools.calls.len()).unwrap_or(u32::MAX));
    pools.calls.push(call.clone());
    let _prev = pools.call_index.insert(call.clone(), id);
    id
}

/// Intern a [`SymbolSet`]'s distinct word slice in `pools` and return its dense [`SymbolSetPoolId`].
pub(crate) fn intern_symbol_set(pools: &mut PoolEncoder, set: &SymbolSet) -> SymbolSetPoolId {
    let words = WordList(set.words.iter().map(|word| SnapshotWord(word.0)).collect());
    if let Some(&existing) = pools.symbol_set_index.get(&words) {
        return existing;
    }
    let id = SymbolSetPoolId(u32::try_from(pools.symbol_sets.len()).unwrap_or(u32::MAX));
    pools.symbol_sets.push(words.clone());
    let _prev = pools.symbol_set_index.insert(words, id);
    id
}

/// Look up a [`Shape`] in `pools` by pool index.
pub(crate) fn lookup_shape(
    pools: &RestoredPools,
    id: ShapePoolId,
) -> Result<Shape, PreparedRestoreFault> {
    let idx = usize::try_from(id.0).map_err(|_err| PreparedRestoreFault::InvalidPoolIndex)?;
    pools
        .shapes
        .get(idx)
        .cloned()
        .ok_or(PreparedRestoreFault::InvalidPoolIndex)
}

/// Look up a compiled [`regex::bytes::Regex`] in `pools` by pool index.
pub(crate) fn lookup_regex(
    pools: &RestoredPools,
    id: RegexPoolId,
) -> Result<regex::bytes::Regex, PreparedRestoreFault> {
    let idx = usize::try_from(id.0).map_err(|_err| PreparedRestoreFault::InvalidPoolIndex)?;
    pools
        .regexes
        .get(idx)
        .cloned()
        .ok_or(PreparedRestoreFault::InvalidPoolIndex)
}

/// Look up a compiled [`TextGlobProgram`] in `pools` by pool index.
pub(crate) fn lookup_glob(
    pools: &RestoredPools,
    id: GlobPoolId,
) -> Result<TextGlobProgram, PreparedRestoreFault> {
    let idx = usize::try_from(id.0).map_err(|_err| PreparedRestoreFault::InvalidPoolIndex)?;
    pools
        .globs
        .get(idx)
        .cloned()
        .ok_or(PreparedRestoreFault::InvalidPoolIndex)
}

/// Look up an [`OperatorCall`] in `pools` by pool index.
pub(crate) fn lookup_call(
    pools: &RestoredPools,
    id: CallPoolId,
) -> Result<OperatorCall, PreparedRestoreFault> {
    let idx = usize::try_from(id.0).map_err(|_err| PreparedRestoreFault::InvalidPoolIndex)?;
    pools
        .calls
        .get(idx)
        .cloned()
        .ok_or(PreparedRestoreFault::InvalidPoolIndex)
}

/// Look up a [`SymbolSet`] in `pools` by pool index.
pub(crate) fn lookup_symbol_set(
    pools: &RestoredPools,
    id: SymbolSetPoolId,
) -> Result<SymbolSet, PreparedRestoreFault> {
    let idx = usize::try_from(id.0).map_err(|_err| PreparedRestoreFault::InvalidPoolIndex)?;
    pools
        .symbol_sets
        .get(idx)
        .cloned()
        .ok_or(PreparedRestoreFault::InvalidPoolIndex)
}

/// Validate that `id` addresses a node within `0..pools.node_count`.
pub(crate) fn check_pool_node(
    pools: &RestoredPools,
    id: PlanNodeId,
) -> Result<PlanNodeId, PreparedRestoreFault> {
    let idx =
        usize::try_from(u32::from(id)).map_err(|_err| PreparedRestoreFault::InvalidNodeIndex)?;
    if idx >= usize::from(pools.node_count) {
        return Err(PreparedRestoreFault::InvalidNodeIndex);
    }
    Ok(id)
}

/// Validate that `id` strictly precedes `own` in topological order (`id < own < node_count`).
pub(crate) fn check_prior_node(
    pools: &RestoredPools,
    own: PlanNodeId,
    id: PlanNodeId,
) -> Result<PlanNodeId, PreparedRestoreFault> {
    let checked = check_pool_node(pools, id)?;
    if u32::from(checked) >= u32::from(own) {
        return Err(PreparedRestoreFault::InvalidNodeIndex);
    }
    Ok(checked)
}

/// Compile one [`GlobPoolEntry`] into a shared [`TextGlobProgram`], validating interpreted ranges.
pub(crate) fn compile_glob_entry(
    entry: GlobPoolEntry,
) -> Result<TextGlobProgram, PreparedRestoreFault> {
    let compiled = if entry.compiled_patterns.is_empty() {
        regex::bytes::RegexSet::empty()
    } else {
        regex::bytes::RegexSet::new(entry.compiled_patterns.iter().map(|pat| pat.0.as_str()))
            .map_err(|_err| PreparedRestoreFault::InvalidPatternCompilation)?
    };
    let mut interpreted = Vec::with_capacity(entry.interpreted.len());
    for item in entry.interpreted {
        let start = usize::try_from(item.required_start.0)
            .map_err(|_err| PreparedRestoreFault::InvalidGlobBounds)?;
        let end = usize::try_from(item.required_end.0)
            .map_err(|_err| PreparedRestoreFault::InvalidGlobBounds)?;
        if start > end
            || end > item.glob_pattern.0.len()
            || !item.glob_pattern.0.is_char_boundary(start)
            || !item.glob_pattern.0.is_char_boundary(end)
        {
            return Err(PreparedRestoreFault::InvalidGlobBounds);
        }
        interpreted.push(OwnedGlobText {
            pattern: AuthoredGlob(item.glob_pattern.0.into_boxed_str()),
            required: GlobIndex(start)..GlobIndex(end),
        });
    }
    Ok(TextGlobProgram {
        compiled,
        interpreted: interpreted.into(),
    })
}

/// Convert [`Membership`] into [`MembershipSnapshot`].
const fn snap_membership(mode: Membership) -> MembershipSnapshot {
    match mode {
        Membership::Inside => MembershipSnapshot::Inside,
        Membership::Outside => MembershipSnapshot::Outside,
        Membership::OutsidePresent => MembershipSnapshot::OutsidePresent,
    }
}

/// Convert [`MembershipSnapshot`] back to [`Membership`].
const fn restore_membership(mode: MembershipSnapshot) -> Membership {
    match mode {
        MembershipSnapshot::Inside => Membership::Inside,
        MembershipSnapshot::Outside => Membership::Outside,
        MembershipSnapshot::OutsidePresent => Membership::OutsidePresent,
    }
}

/// Convert a [`BoundPredicate`] into [`BoundPredicateSnapshot`].
fn snap_predicate(pred: &BoundPredicate, pools: &mut PoolEncoder) -> BoundPredicateSnapshot {
    match pred {
        BoundPredicate::Prefix(bytes) => {
            BoundPredicateSnapshot::Prefix(SnapshotBytes(bytes.0.to_vec()))
        }
        BoundPredicate::Suffix(bytes) => {
            BoundPredicateSnapshot::Suffix(SnapshotBytes(bytes.0.to_vec()))
        }
        BoundPredicate::Regex(regex) => BoundPredicateSnapshot::Regex(intern_regex(
            pools,
            PatternString(regex.as_str().to_owned()),
        )),
        BoundPredicate::Globs(globs) => BoundPredicateSnapshot::Globs(intern_glob(pools, globs)),
        BoundPredicate::Natural(text) => BoundPredicateSnapshot::Natural(text.clone()),
        BoundPredicate::Numeric(val) => BoundPredicateSnapshot::Numeric(match val {
            None => OptionalFloatBits::Absent,
            Some(num) => OptionalFloatBits::Bits(FloatBitPattern(num.0.to_bits())),
        }),
        BoundPredicate::Finite(val) => BoundPredicateSnapshot::Finite(match val {
            None => OptionalFloatBits::Absent,
            Some(num) => OptionalFloatBits::Bits(FloatBitPattern(num.0.to_bits())),
        }),
        BoundPredicate::Successor(val) => BoundPredicateSnapshot::Successor(match val {
            None => OptionalSuccessor::Absent,
            Some(num) => OptionalSuccessor::Value(SuccessorValue(num.0)),
        }),
    }
}

/// Restore a [`BoundPredicateSnapshot`] using `pools`.
fn restore_predicate(
    pred: BoundPredicateSnapshot,
    pools: &RestoredPools,
) -> Result<BoundComparison, PreparedRestoreFault> {
    let inner = match pred {
        BoundPredicateSnapshot::Prefix(bytes) => BoundPredicate::Prefix(BoundBytes(bytes.0.into())),
        BoundPredicateSnapshot::Suffix(bytes) => BoundPredicate::Suffix(BoundBytes(bytes.0.into())),
        BoundPredicateSnapshot::Regex(pool_id) => {
            BoundPredicate::Regex(lookup_regex(pools, pool_id)?)
        }
        BoundPredicateSnapshot::Globs(pool_id) => {
            BoundPredicate::Globs(lookup_glob(pools, pool_id)?)
        }
        BoundPredicateSnapshot::Natural(text) => BoundPredicate::Natural(text),
        BoundPredicateSnapshot::Numeric(bits) => BoundPredicate::Numeric(match bits {
            OptionalFloatBits::Absent => None,
            OptionalFloatBits::Bits(raw) => Some(NumericValue(f64::from_bits(raw.0))),
        }),
        BoundPredicateSnapshot::Finite(bits) => {
            let value = match bits {
                OptionalFloatBits::Absent => None,
                OptionalFloatBits::Bits(raw) => {
                    let parsed = f64::from_bits(raw.0);
                    if !parsed.is_finite() {
                        return Err(PreparedRestoreFault::InvalidFiniteNumber);
                    }
                    Some(NumericValue(parsed))
                }
            };
            BoundPredicate::Finite(value)
        }
        BoundPredicateSnapshot::Successor(val) => BoundPredicate::Successor(match val {
            OptionalSuccessor::Absent => None,
            OptionalSuccessor::Value(count) => Some(SuccessorInteger(count.0)),
        }),
    };
    Ok(BoundComparison::from(inner))
}

/// Convert a [`Scalar`] tree into [`ScalarSnapshot`].
fn snap_scalar(scalar: &Scalar, pools: &mut PoolEncoder) -> ScalarSnapshot {
    match scalar {
        Scalar::Column(src, col, kind) => ScalarSnapshot::Column(*src, *col, *kind),
        Scalar::Value(kind, word) => ScalarSnapshot::Value(*kind, *word),
        Scalar::Compare(op, left, right) => ScalarSnapshot::Compare(
            *op,
            Box::new(snap_scalar(left, pools)),
            Box::new(snap_scalar(right, pools)),
        ),
        Scalar::And(left, right) => ScalarSnapshot::And(
            Box::new(snap_scalar(left, pools)),
            Box::new(snap_scalar(right, pools)),
        ),
        Scalar::Or(left, right) => ScalarSnapshot::Or(
            Box::new(snap_scalar(left, pools)),
            Box::new(snap_scalar(right, pools)),
        ),
        Scalar::Not(inner) => ScalarSnapshot::Not(Box::new(snap_scalar(inner, pools))),
        Scalar::Member(subject, items, mode) => ScalarSnapshot::Member(
            Box::new(snap_scalar(subject, pools)),
            items.iter().map(|item| snap_scalar(item, pools)).collect(),
            snap_membership(*mode),
        ),
        Scalar::MemberSet(subject, kind, set, mode) => ScalarSnapshot::MemberSet(
            Box::new(snap_scalar(subject, pools)),
            *kind,
            intern_symbol_set(pools, set),
            snap_membership(*mode),
        ),
        Scalar::Test(comp, subject, _scope) => ScalarSnapshot::Test(
            snap_predicate(comp.as_ref(), pools),
            Box::new(snap_scalar(subject, pools)),
        ),
        Scalar::RejectedPattern(pat, reason, args) => ScalarSnapshot::RejectedPattern(
            pat.clone(),
            reason.as_ref().clone(),
            args.iter().map(|arg| snap_scalar(arg, pools)).collect(),
        ),
        Scalar::Call(func, args) => ScalarSnapshot::Call(
            *func,
            args.iter().map(|arg| snap_scalar(arg, pools)).collect(),
        ),
    }
}

/// Restore a [`ScalarSnapshot`] tree using `pools`.
fn restore_scalar(
    scalar: ScalarSnapshot,
    pools: &RestoredPools,
) -> Result<Scalar, PreparedRestoreFault> {
    match scalar {
        ScalarSnapshot::Column(src, col, kind) => Ok(Scalar::Column(src, col, kind)),
        ScalarSnapshot::Value(kind, word) => Ok(Scalar::Value(kind, word)),
        ScalarSnapshot::Compare(op, left, right) => Ok(Scalar::Compare(
            op,
            Box::new(restore_scalar(*left, pools)?),
            Box::new(restore_scalar(*right, pools)?),
        )),
        ScalarSnapshot::And(left, right) => Ok(Scalar::And(
            Box::new(restore_scalar(*left, pools)?),
            Box::new(restore_scalar(*right, pools)?),
        )),
        ScalarSnapshot::Or(left, right) => Ok(Scalar::Or(
            Box::new(restore_scalar(*left, pools)?),
            Box::new(restore_scalar(*right, pools)?),
        )),
        ScalarSnapshot::Not(inner) => Ok(Scalar::Not(Box::new(restore_scalar(*inner, pools)?))),
        ScalarSnapshot::Member(subject, items, mode) => {
            let restored_items = items
                .into_iter()
                .map(|item| restore_scalar(item, pools))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Scalar::Member(
                Box::new(restore_scalar(*subject, pools)?),
                restored_items,
                restore_membership(mode),
            ))
        }
        ScalarSnapshot::MemberSet(subject, kind, set_id, mode) => Ok(Scalar::MemberSet(
            Box::new(restore_scalar(*subject, pools)?),
            kind,
            lookup_symbol_set(pools, set_id)?,
            restore_membership(mode),
        )),
        ScalarSnapshot::Test(pred, subject) => Ok(Scalar::Test(
            restore_predicate(pred, pools)?,
            Box::new(restore_scalar(*subject, pools)?),
            AnswerScope::Shared,
        )),
        ScalarSnapshot::RejectedPattern(pat, reason, args) => {
            let restored_args = args
                .into_iter()
                .map(|arg| restore_scalar(arg, pools))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Scalar::RejectedPattern(
                pat,
                Arc::new(reason),
                restored_args,
            ))
        }
        ScalarSnapshot::Call(func, args) => {
            let restored_args = args
                .into_iter()
                .map(|arg| restore_scalar(arg, pools))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Scalar::Call(func, restored_args))
        }
    }
}

/// Snapshot a [`PreparedStep`] using `pools`.
pub(crate) fn snap_step(step: &PreparedStep, pools: &mut PoolEncoder) -> PreparedStepSnapshot {
    let recipe = step.as_ref();
    let payload = match &recipe.data {
        BoundOperation::Read => BoundOperationSnapshot::Read,
        BoundOperation::Pattern(result) => BoundOperationSnapshot::Pattern(match result {
            Ok(regex) => Ok(intern_regex(
                pools,
                PatternString(regex.as_str().to_owned()),
            )),
            Err(fault) => Err(fault.clone()),
        }),
        BoundOperation::Select(selection) => BoundOperationSnapshot::Select(SelectionSnapshot {
            select_admission: match &selection.admission {
                None => OptionalAdmission::Absent,
                Some(fault) => OptionalAdmission::Fault(fault.clone()),
            },
            select_candidates: match &selection.candidates {
                Candidates::All => CandidatesSnapshot::All,
                Candidates::Literal { column, key } => CandidatesSnapshot::Literal {
                    column: *column,
                    key: *key,
                },
                Candidates::Member { column, keys } => CandidatesSnapshot::Member {
                    column: *column,
                    keys: WordList(keys.iter().map(|word| SnapshotWord(word.0)).collect()),
                },
                Candidates::Pair { left, right } => CandidatesSnapshot::Pair {
                    left: *left,
                    right: *right,
                },
            },
            select_values: selection
                .values
                .iter()
                .map(|scalar| snap_scalar(scalar, pools))
                .collect(),
            select_condition: snap_scalar(&selection.condition, pools),
            select_multiplicity: match selection.multiplicity {
                Multiplicity::All => MultiplicitySnapshot::All,
                Multiplicity::Distinct => MultiplicitySnapshot::Distinct,
            },
        }),
        BoundOperation::Ranks(result) => BoundOperationSnapshot::Ranks(match result {
            Ok(layers) => {
                let mut pairs: Vec<RankMappingSnapshot> = layers
                    .0
                    .iter()
                    .map(|(spelling, word)| RankMappingSnapshot {
                        spelling: SnapshotBytes(spelling.0.to_vec()),
                        word: *word,
                    })
                    .collect();
                pairs.sort_unstable_by(|left, right| left.spelling.0.cmp(&right.spelling.0));
                Ok(pairs)
            }
            Err(fault) => Err(fault.clone()),
        }),
        BoundOperation::Columns(cols) => BoundOperationSnapshot::Columns(cols.to_vec()),
        BoundOperation::Rows(rows) => {
            BoundOperationSnapshot::Rows(rows.iter().map(|row| row.to_vec()).collect())
        }
    };
    let recipe_scope = match recipe.scope {
        RecipeScope::Graph => RecipeScopeSnapshot::Graph,
        RecipeScope::Worker => RecipeScopeSnapshot::Worker,
    };
    PreparedStepSnapshot {
        operator: recipe.name,
        payload,
        recipe_scope,
    }
}

/// Restore a [`PreparedStepSnapshot`] using `pools`.
pub(crate) fn restore_step(
    snap: PreparedStepSnapshot,
    pools: &RestoredPools,
) -> Result<Arc<PreparedStep>, PreparedRestoreFault> {
    let data = match snap.payload {
        BoundOperationSnapshot::Read => BoundOperation::Read,
        BoundOperationSnapshot::Pattern(result) => BoundOperation::Pattern(match result {
            Ok(pool_id) => Ok(lookup_regex(pools, pool_id)?),
            Err(fault) => Err(fault),
        }),
        BoundOperationSnapshot::Select(sel) => {
            let candidates = match sel.select_candidates {
                CandidatesSnapshot::All => Candidates::All,
                CandidatesSnapshot::Literal { column, key } => Candidates::Literal { column, key },
                CandidatesSnapshot::Member { column, keys } => Candidates::Member {
                    column,
                    keys: keys.0.into_iter().map(|word| LiteralWord(word.0)).collect(),
                },
                CandidatesSnapshot::Pair { left, right } => Candidates::Pair { left, right },
            };
            let values = sel
                .select_values
                .into_iter()
                .map(|scalar| restore_scalar(scalar, pools))
                .collect::<Result<Vec<_>, _>>()?;
            let condition = restore_scalar(sel.select_condition, pools)?;
            let multiplicity = match sel.select_multiplicity {
                MultiplicitySnapshot::All => Multiplicity::All,
                MultiplicitySnapshot::Distinct => Multiplicity::Distinct,
            };
            let admission = match sel.select_admission {
                OptionalAdmission::Absent => None,
                OptionalAdmission::Fault(fault) => Some(fault),
            };
            BoundOperation::Select(Selection {
                admission,
                candidates,
                values,
                condition,
                multiplicity,
            })
        }
        BoundOperationSnapshot::Ranks(result) => BoundOperation::Ranks(match result {
            Ok(pairs) => {
                let mut map = FxHashMap::with_capacity_and_hasher(pairs.len(), FxBuildHasher);
                for entry in pairs {
                    let _prev = map.insert(RankSpelling(entry.spelling.0.into()), entry.word);
                }
                Ok(RankLayers(map))
            }
            Err(fault) => Err(fault),
        }),
        BoundOperationSnapshot::Columns(cols) => BoundOperation::Columns(cols.into_boxed_slice()),
        BoundOperationSnapshot::Rows(rows) => BoundOperation::Rows(
            rows.into_iter()
                .map(Vec::into_boxed_slice)
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        ),
    };
    let scope = match snap.recipe_scope {
        RecipeScopeSnapshot::Graph => RecipeScope::Graph,
        RecipeScopeSnapshot::Worker => RecipeScope::Worker,
    };
    Ok(Arc::new(PreparedStep::from(StepRecipe {
        name: snap.operator,
        data,
        scope,
    })))
}

/// Snapshot a [`NodeProfile`] into [`NodeProfileSnapshot`].
const fn snap_profile(profile: NodeProfile) -> NodeProfileSnapshot {
    NodeProfileSnapshot {
        heavy_traversal: match profile.heavy_traversal {
            TraversalCost::Light => TraversalCostSnapshot::Light,
            TraversalCost::Heavy => TraversalCostSnapshot::Heavy,
        },
        subgraph_weight: SubgraphWeightValue(profile.subgraph_weight.0),
        unfiltered_scan: match profile.unfiltered_scan {
            ScanSelectivity::Selective => ScanSelectivitySnapshot::Selective,
            ScanSelectivity::Unfiltered => ScanSelectivitySnapshot::Unfiltered,
        },
        subgraph_may_fault: match profile.subgraph_may_fault {
            FaultRisk::Clean => FaultRiskSnapshot::Clean,
            FaultRisk::MayFault => FaultRiskSnapshot::MayFault,
        },
        file_domain: match profile.file_domain {
            FileDomain::General => FileDomainSnapshot::General,
            FileDomain::SingleFileClean => FileDomainSnapshot::SingleFileClean,
        },
        multiplicity_blind: match profile.multiplicity_blind {
            MultiplicityBlindness::Observing => MultiplicityBlindnessSnapshot::Observing,
            MultiplicityBlindness::BlindDirectDedup => {
                MultiplicityBlindnessSnapshot::BlindDirectDedup
            }
            MultiplicityBlindness::Blind => MultiplicityBlindnessSnapshot::Blind,
        },
        relation_deps_mask: RelationDepsMask(profile.relation_deps.mask.0),
        relation_deps_overflow: match profile.relation_deps.overflow {
            RelationOverflow::Bounded => RelationOverflowSnapshot::Bounded,
            RelationOverflow::Overflow => RelationOverflowSnapshot::Overflow,
        },
        probe_reachable: match profile.probe_reachable {
            ProbeReachability::None => ProbeReachabilitySnapshot::None,
            ProbeReachability::HeavyPartition => ProbeReachabilitySnapshot::HeavyPartition,
        },
    }
}

/// Snapshot a [`BoundNode`] using `pools`.
fn snap_node(node: &BoundNode, pools: &mut PoolEncoder) -> BoundNodeSnapshot {
    BoundNodeSnapshot {
        call_id: intern_call(pools, &node.call),
        shape_id: intern_shape(pools, &node.shape),
        node_inputs: node.inputs.clone(),
        node_sources: node.sources.clone(),
        subject_scope: node.scope,
        step_summary: node.summary.clone(),
        consumer_class: match node.consumers {
            Consumers::Unused => ConsumersSnapshot::Unused,
            Consumers::Single => ConsumersSnapshot::Single,
            Consumers::Shared => ConsumersSnapshot::Shared,
        },
        consumers_total: node.consumer_count,
        node_producers: node
            .producers
            .iter()
            .map(|prod| match *prod {
                Producer::Node(id) => ProducerSnapshot::Node(id),
                Producer::Relation(rel) => ProducerSnapshot::Relation(rel),
                Producer::Frontier(place) => ProducerSnapshot::Frontier(place),
                Producer::Hosted(host) => ProducerSnapshot::Hosted(host),
                Producer::Supplied(idx) => ProducerSnapshot::Supplied(idx),
                Producer::Observation(obs) => ProducerSnapshot::Observation(obs),
            })
            .collect(),
        input_shapes: node
            .source_shapes
            .iter()
            .map(|shape| intern_shape(pools, shape))
            .collect(),
        step_binding: match node.binding.as_deref() {
            None => OptionalPreparedStep::Absent,
            Some(step) => OptionalPreparedStep::Step(snap_step(step, pools)),
        },
        node_fault: match &node.fault {
            None => OptionalNodeFault::Absent,
            Some(fault) => OptionalNodeFault::Fault(fault.clone()),
        },
        step_lifetime: node.lifetime,
        node_profile: snap_profile(node.profile),
        node_stop_flags: StopFlagsBits(node.stop_flags.0),
        node_stop_deps: match &node.stop_deps {
            StopDeps::None => StopDepsSnapshot::None,
            StopDeps::One(id) => StopDepsSnapshot::One(*id),
            StopDeps::AnyTwo(left, right) => StopDepsSnapshot::AnyTwo(*left, *right),
            StopDeps::AnyMany(ids) => StopDepsSnapshot::AnyMany(ids.to_vec()),
            StopDeps::AllOf(ids) => StopDepsSnapshot::AllOf(ids.to_vec()),
        },
    }
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::interface::StepSnapshots for Owner
{
    fn snapshot_nodes(
        &self,
        nodes: &[BoundNode],
        pools: &mut PoolEncoder,
    ) -> Vec<BoundNodeSnapshot> {
        use instrumentation::Instruments as _;
        self.operation_observer().measure(
            concat!(module_path!(), stringify!(::snapshot_nodes)).into(),
            || nodes.iter().map(|node| snap_node(node, pools)).collect(),
        )
    }
}
