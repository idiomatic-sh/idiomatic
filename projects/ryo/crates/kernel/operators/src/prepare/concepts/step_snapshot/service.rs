//! Deduplicating pool encoder/decoder and [`PreparedStep`] snapshot helpers.

use super::interface::StepSnapshotServicePort;
use super::types::RestoredNodes;
use super::types::{PoolEncoder, RestoredPools, SnapshotShapeKey};
use crate::compare::concepts::glob_pattern::types::{
    AuthoredGlob, GlobIndex, OwnedGlobText, TextGlobProgram,
};
use crate::compare::types::{
    AnswerScope, BoundBytes, BoundComparison, BoundFinite, BoundNumeric, BoundPredicate,
    BoundSuccessor, LiteralWord, Membership, NumericValue, Scalar, SuccessorInteger, SymbolSet,
};
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::recipe::types::{BoundOperation, RecipeScope, StepRecipe};
use crate::operator_catalog::collections::operators::rank::types::{RankLayers, RankSpelling};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::{
    BoundNode, BoundSource, Consumers, NodeProfile, Producer, StopDeps, StopFlags,
};
use crate::snapshot::schema::{GlobPoolId, RegexPoolId, SnapshotBytes, SnapshotWord};
use crate::snapshot::types::BoundNodeSnapshots;
use crate::snapshot::types::SnapshotNodeProfile;
use crate::snapshot::types::{
    BoundNodeSnapshot, BoundOperationSnapshot, BoundPredicateSnapshot, CallPoolId,
    CandidatesSnapshot, ConsumersSnapshot, FloatBitPattern, GlobByteOffset, GlobPoolEntry,
    InterpretedGlobSnapshot, MembershipSnapshot, MultiplicitySnapshot, OptionalAdmission,
    OptionalFloatBits, OptionalNodeFault, OptionalPreparedStep, OptionalSuccessor, PatternString,
    PreparedRestoreFault, PreparedStepSnapshot, ProducerSnapshot, RankMappingSnapshot,
    RecipeScopeSnapshot, ScalarSnapshot, SelectionSnapshot, ShapePoolId, StopDepsSnapshot,
    StopFlagsBits, SuccessorValue, SymbolSetPoolId, WordList,
};
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use regex::bytes::{Regex, RegexSet};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_table::table::schema::Shape;
use std::sync::Arc;

/// Validate and restore [`StopDeps`] ensuring every dependency strictly precedes `own`.
fn restore_stop_deps(
    own: PlanNodeId,
    deps: StopDepsSnapshot,
    pools: &RestoredPools,
) -> Result<StopDeps, PreparedRestoreFault> {
    match deps {
        StopDepsSnapshot::None => Ok(StopDeps::None),
        StopDepsSnapshot::One(id) => Ok(StopDeps::One(check_prior_node(pools, own, id)?)),
        StopDepsSnapshot::AnyTwo(left, right) => Ok(StopDeps::AnyTwo(
            check_prior_node(pools, own, left)?,
            check_prior_node(pools, own, right)?,
        )),
        StopDepsSnapshot::AnyMany(ids) => {
            let checked = ids
                .into_iter()
                .map(|id| check_prior_node(pools, own, id))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(StopDeps::AnyMany(checked.into_boxed_slice()))
        }
        StopDepsSnapshot::AllOf(ids) => {
            let checked = ids
                .into_iter()
                .map(|id| check_prior_node(pools, own, id))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(StopDeps::AllOf(checked.into_boxed_slice()))
        }
    }
}

/// Restore and validate a [`BoundNodeSnapshot`] at topological index `own` using `pools`.
fn restore_node(
    own: PlanNodeId,
    node: BoundNodeSnapshot,
    pools: &RestoredPools,
) -> Result<BoundNode, PreparedRestoreFault> {
    let call = lookup_call(pools, node.call_id)?;
    let shape = lookup_shape(pools, node.shape_id)?;
    if node.node_sources.len() != node.node_producers.len() {
        return Err(PreparedRestoreFault::InvalidNodeIndex);
    }
    if matches!(node.node_fault, OptionalNodeFault::Absent)
        && node.input_shapes.len() != node.node_sources.len()
    {
        return Err(PreparedRestoreFault::InvalidNodeIndex);
    }
    let inputs = node
        .node_inputs
        .into_iter()
        .map(|id| check_prior_node(pools, own, id))
        .collect::<Result<Vec<_>, _>>()?;
    let mut source_nodes = Vec::with_capacity(inputs.len());
    for source in &node.node_sources {
        if let BoundSource::Node(id) = source {
            source_nodes.push(check_prior_node(pools, own, *id)?);
        }
    }
    if source_nodes != inputs {
        return Err(PreparedRestoreFault::InvalidNodeIndex);
    }
    let producers = node
        .node_producers
        .into_iter()
        .zip(node.node_sources.iter())
        .map(|(prod, src)| match (prod, src) {
            (ProducerSnapshot::Node(id), BoundSource::Node(src_id)) if id == *src_id => {
                Ok(Producer::Node(check_prior_node(pools, own, id)?))
            }
            (ProducerSnapshot::Node(_), _) | (_, BoundSource::Node(_)) => {
                Err(PreparedRestoreFault::InvalidNodeIndex)
            }
            (ProducerSnapshot::Relation(rel), _) => Ok(Producer::Relation(rel)),
            (ProducerSnapshot::Frontier(place), _) => Ok(Producer::Frontier(place)),
            (ProducerSnapshot::Hosted(host), _) => Ok(Producer::Hosted(host)),
            (ProducerSnapshot::Supplied(idx), _) => Ok(Producer::Supplied(idx)),
            (ProducerSnapshot::Observation(obs), _) => Ok(Producer::Observation(obs)),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let source_shapes = node
        .input_shapes
        .into_iter()
        .map(|id| lookup_shape(pools, id))
        .collect::<Result<Vec<_>, _>>()?;
    let binding = match node.step_binding {
        OptionalPreparedStep::Absent => None,
        OptionalPreparedStep::Step(step) => Some(restore_step(step, pools)?),
    };
    let fault = match node.node_fault {
        OptionalNodeFault::Absent => None,
        OptionalNodeFault::Fault(err) => Some(err),
    };
    let stop_deps = restore_stop_deps(own, node.node_stop_deps, pools)?;
    Ok(BoundNode {
        call,
        shape,
        inputs,
        sources: node.node_sources,
        scope: node.subject_scope,
        summary: node.step_summary,
        consumers: match node.consumer_class {
            ConsumersSnapshot::Unused => Consumers::Unused,
            ConsumersSnapshot::Single => Consumers::Single,
            ConsumersSnapshot::Shared => Consumers::Shared,
        },
        consumer_count: node.consumers_total,
        producers,
        source_shapes,
        binding,
        fault,
        lifetime: node.step_lifetime,
        profile: NodeProfile::from(node.node_profile),
        stop_flags: StopFlags(node.node_stop_flags.0),
        stop_deps,
    })
}

/// Intern `shape` in `pools` and return its dense [`ShapePoolId`].
fn intern_shape(pools: &mut PoolEncoder, shape: &Shape) -> ShapePoolId {
    let key = SnapshotShapeKey(shape.as_ref().to_vec());
    if let Some(&existing) = pools.shape_index.get(&key) {
        return existing;
    }
    let id = ShapePoolId(ryo_table::table::types::Count::from(pools.shapes.len()).ordinal());
    pools.shapes.push(shape.clone());
    let _prev = pools.shape_index.insert(key, id);
    id
}

/// Intern a compiled regex pattern string in `pools` and return its dense [`RegexPoolId`].
fn intern_regex(pools: &mut PoolEncoder, pattern: PatternString) -> RegexPoolId {
    if let Some(&existing) = pools.regex_index.get(&pattern) {
        return existing;
    }
    let id = RegexPoolId(ryo_table::table::types::Count::from(pools.regexes.len()).ordinal());
    pools.regexes.push(pattern.clone());
    let _prev = pools.regex_index.insert(pattern, id);
    id
}

/// Intern a [`TextGlobProgram`] in `pools` and return its dense [`GlobPoolId`].
fn intern_glob(pools: &mut PoolEncoder, program: &TextGlobProgram) -> GlobPoolId {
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
                    ryo_table::table::types::Count::from(glob.required.start.0).ordinal(),
                ),
                required_end: GlobByteOffset(
                    ryo_table::table::types::Count::from(glob.required.end.0).ordinal(),
                ),
            })
            .collect(),
    };
    if let Some(&existing) = pools.glob_index.get(&entry) {
        return existing;
    }
    let id = GlobPoolId(ryo_table::table::types::Count::from(pools.globs.len()).ordinal());
    pools.globs.push(entry.clone());
    let _prev = pools.glob_index.insert(entry, id);
    id
}

/// Intern an [`OperatorCall`] in `pools` and return its dense [`CallPoolId`].
fn intern_call(pools: &mut PoolEncoder, call: &OperatorCall) -> CallPoolId {
    if let Some(&existing) = pools.call_index.get(call) {
        return existing;
    }
    let id = CallPoolId(ryo_table::table::types::Count::from(pools.calls.len()).ordinal());
    pools.calls.push(call.clone());
    let _prev = pools.call_index.insert(call.clone(), id);
    id
}

/// Intern a [`SymbolSet`]'s distinct word slice in `pools` and return its dense [`SymbolSetPoolId`].
fn intern_symbol_set(pools: &mut PoolEncoder, set: &SymbolSet) -> SymbolSetPoolId {
    let words = WordList(set.words.iter().map(|word| SnapshotWord(word.0)).collect());
    if let Some(&existing) = pools.symbol_set_index.get(&words) {
        return existing;
    }
    let id =
        SymbolSetPoolId(ryo_table::table::types::Count::from(pools.symbol_sets.len()).ordinal());
    pools.symbol_sets.push(words.clone());
    let _prev = pools.symbol_set_index.insert(words, id);
    id
}

/// Look up a [`Shape`] in `pools` by pool index.
fn lookup_shape(pools: &RestoredPools, id: ShapePoolId) -> Result<Shape, PreparedRestoreFault> {
    let idx = usize::try_from(id.0).map_err(|_err| PreparedRestoreFault::InvalidPoolIndex)?;
    pools
        .shapes
        .get(idx)
        .cloned()
        .ok_or(PreparedRestoreFault::InvalidPoolIndex)
}

/// Look up a compiled [`Regex`] in `pools` by pool index.
fn lookup_regex(pools: &RestoredPools, id: RegexPoolId) -> Result<Regex, PreparedRestoreFault> {
    let idx = usize::try_from(id.0).map_err(|_err| PreparedRestoreFault::InvalidPoolIndex)?;
    pools
        .regexes
        .get(idx)
        .cloned()
        .ok_or(PreparedRestoreFault::InvalidPoolIndex)
}

/// Look up a compiled [`TextGlobProgram`] in `pools` by pool index.
fn lookup_glob(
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
fn lookup_call(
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
fn lookup_symbol_set(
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
fn check_pool_node(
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
fn check_prior_node(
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

/// Convert a [`BoundPredicate`] into [`BoundPredicateSnapshot`].
fn snap_predicate(pred: &BoundPredicate, pools: &mut PoolEncoder) -> BoundPredicateSnapshot {
    let bits = |value: &Option<NumericValue>| match value {
        None => OptionalFloatBits::Absent,
        Some(num) => OptionalFloatBits::Bits(FloatBitPattern(num.0.to_bits())),
    };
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
        BoundPredicate::Numeric(value) => BoundPredicateSnapshot::Numeric(bits(&value.0)),
        BoundPredicate::Finite(value) => BoundPredicateSnapshot::Finite(bits(&value.0)),
        BoundPredicate::Successor(BoundSuccessor(val)) => {
            BoundPredicateSnapshot::Successor(match val {
                None => OptionalSuccessor::Absent,
                Some(num) => OptionalSuccessor::Value(SuccessorValue(num.0)),
            })
        }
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
        BoundPredicateSnapshot::Numeric(bits) => {
            BoundPredicate::Numeric(BoundNumeric(match bits {
                OptionalFloatBits::Absent => None,
                OptionalFloatBits::Bits(raw) => Some(NumericValue(f64::from_bits(raw.0))),
            }))
        }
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
            BoundPredicate::Finite(BoundFinite(value))
        }
        BoundPredicateSnapshot::Successor(val) => {
            BoundPredicate::Successor(BoundSuccessor(match val {
                OptionalSuccessor::Absent => None,
                OptionalSuccessor::Value(count) => Some(SuccessorInteger(count.0)),
            }))
        }
    };
    Ok(BoundComparison(inner))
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
            MembershipSnapshot::from(*mode),
        ),
        Scalar::MemberSet(subject, kind, set, mode) => ScalarSnapshot::MemberSet(
            Box::new(snap_scalar(subject, pools)),
            *kind,
            intern_symbol_set(pools, set),
            MembershipSnapshot::from(*mode),
        ),
        Scalar::Test(comp, subject, _scope) => ScalarSnapshot::Test(
            snap_predicate(&comp.0, pools),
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
                Membership::from(mode),
            ))
        }
        ScalarSnapshot::MemberSet(subject, kind, set_id, mode) => Ok(Scalar::MemberSet(
            Box::new(restore_scalar(*subject, pools)?),
            kind,
            lookup_symbol_set(pools, set_id)?,
            Membership::from(mode),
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
fn snap_step(step: &PreparedStep, pools: &mut PoolEncoder) -> PreparedStepSnapshot {
    let recipe = &step.0;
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
fn restore_step(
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
    Ok(Arc::new(PreparedStep(StepRecipe {
        name: snap.operator,
        data,
        scope,
    })))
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
        node_profile: SnapshotNodeProfile::from(node.profile).0,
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

/// Convert compiled data and validate it on restore.
#[derive(Clone, Debug)]
pub(super) struct StepSnapshotService<I> {
    /// Recorder chosen by the owner.
    instruments: I,
}
impl<I: Instruments> StepSnapshotService<I> {
    /// Bind dependencies once for encoding and restoration.
    #[must_use = "use the configured service"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> StepSnapshotServicePort for StepSnapshotService<I> {
    fn snapshot_nodes(&self, nodes: &[BoundNode], pools: &mut PoolEncoder) -> BoundNodeSnapshots {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::snapshot_nodes)).into(),
            || BoundNodeSnapshots(nodes.iter().map(|node| snap_node(node, pools)).collect()),
        )
    }

    fn compile_regex(&self, pattern: &PatternString) -> Result<Regex, PreparedRestoreFault> {
        Regex::new(&pattern.0).map_err(|_err| PreparedRestoreFault::InvalidPatternCompilation)
    }
    fn compile_glob_entry(
        &self,
        entry: GlobPoolEntry,
    ) -> Result<TextGlobProgram, PreparedRestoreFault> {
        let compiled = if entry.compiled_patterns.is_empty() {
            RegexSet::empty()
        } else {
            RegexSet::new(entry.compiled_patterns.iter().map(|pat| pat.0.as_str()))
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
    fn intern_regex(&self, pools: &mut PoolEncoder, pattern: PatternString) -> RegexPoolId {
        intern_regex(pools, pattern)
    }
    fn intern_glob(&self, pools: &mut PoolEncoder, program: &TextGlobProgram) -> GlobPoolId {
        intern_glob(pools, program)
    }
    fn restore_nodes(
        &self,
        nodes: BoundNodeSnapshots,
        pools: &RestoredPools,
    ) -> Result<RestoredNodes, PreparedRestoreFault> {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::restore_nodes)).into(),
            || {
                nodes
                    .0
                    .into_iter()
                    .enumerate()
                    .map(|(idx, node)| {
                        let own = PlanNodeId::from(
                            u32::try_from(idx)
                                .map_err(|_err| PreparedRestoreFault::InvalidNodeIndex)?,
                        );
                        restore_node(own, node, pools)
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map(RestoredNodes)
            },
        )
    }
}
