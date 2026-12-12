//! Early emptiness uses already-established facts, without filling an unrequested relation.
use crate::compare::types::Comparator;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::{CountMark, CountedRows};
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::types::PreparedProgram;
use crate::prepare::types::Producer;
use crate::prepare::types::{BoundSource, StepScope, TreeForm};
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::FileBuffers;
use crate::run::types::{FieldWords, NativeExtent, NodeTable, RunPhase};
use crate::stops::interface::Stops;
use crate::stops::types::StopAnswer;

use instrumentation::Instruments;
use ryo_table::Tables;

/// Parameters identifying one symbol column and literal word to probe for early emptiness.
#[derive(Clone, Copy)]
struct FactProbe<'a> {
    /// Prepared graph supplying relation demands.
    program: &'a PreparedProgram,
    /// Bound node whose source is being probed.
    bound: &'a crate::prepare::types::BoundNode,
    /// Source ordinal on `bound`.
    source: SourceOrdinal,
    /// Column within the probed source.
    column: ryo_table::ColumnNumber,
    /// Literal symbol word that must appear in the column.
    word: ryo_table::CellWord,
}

/// Whether a `known` stop decision depends only on immutable file facts or on live `stored()` state.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StopStability {
    /// Derived purely from immutable file facts / syntax / tree witnesses; safe to cache in `known`.
    Cacheable,
    /// Derived from mutable live `stored()` node state; must not be cached across re-seeds.
    Volatile,
}

/// Stop answer together with whether it may be stored in the per-file `known` memo.
#[derive(Clone, Copy)]
struct KnownCheck {
    /// Early emptiness decision.
    answer: StopAnswer,
    /// Whether `answer` is safe to cache in `known`.
    stability: StopStability,
}

/// Static stop checks selected by the worker constructor.
#[derive(Clone, Debug)]
pub struct StopsService<I> {
    /// Observer supplied by the composition root.
    instruments: I,
}
impl<I: Instruments> StopsService<I> {
    /// Observe each stop decision through the same worker recorder.
    pub fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Preceding producers form a DAG. Cache only file facts; live made/seeded tables are never cached.
    fn known<S>(
        program: &PreparedProgram,
        node: PlanNodeId,
        file: ryo_table::CellWord,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> StopAnswer
    where
        S: Tables,
    {
        Self::known_checked(program, node, file, buffers, inputs, resources).answer
    }

    /// Evaluates early emptiness while tracking whether any live `stored()` state contributed.
    fn known_checked<S>(
        program: &PreparedProgram,
        node: PlanNodeId,
        file: ryo_table::CellWord,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> KnownCheck
    where
        S: Tables,
    {
        let index = crate::prepare::concepts::demands::service::plan_index(node).0;
        let bound = crate::prepare::service::bound_node(program, node);
        match crate::run::concepts::inputs::service::stored(buffers, node) {
            NodeTable::Empty => {
                return KnownCheck {
                    answer: StopAnswer::Empty,
                    stability: StopStability::Volatile,
                };
            }
            NodeTable::Materialized(table) => {
                let answer = if usize::from(ryo_table::StoredRead::rows(
                    &buffers.as_ref().store.read(table.as_ref()),
                )) == 0
                {
                    StopAnswer::Empty
                } else {
                    StopAnswer::Proceed
                };
                return KnownCheck {
                    answer,
                    stability: StopStability::Volatile,
                };
            }
            NodeTable::Absent => {}
        }
        if bound.lifetime == StepScope::CrossFile || bound.fault.is_some() {
            return KnownCheck {
                answer: StopAnswer::Proceed,
                stability: StopStability::Volatile,
            };
        }
        let state = buffers.as_ref();
        if let Some(entry) = state.known.get(index)
            && entry.epoch == state.known_epoch
        {
            return KnownCheck {
                answer: entry.answer,
                stability: StopStability::Cacheable,
            };
        }
        let select = condition(bound);
        let static_empty = select.is_some_and(|test| {
            excludes(test, &mut |source, column, word| {
                absent_kind(program, buffers, bound, inputs, source, column, word)
            }) == StopAnswer::Empty
        }) || select.is_some_and(|test| {
            crate::compare::service::file_rejection(test, file, resources).is_some()
        }) || Self::empty_from_facts(
            program, bound, select, buffers, inputs, resources,
        ) == StopAnswer::Empty;
        let result = if static_empty {
            KnownCheck {
                answer: StopAnswer::Empty,
                stability: StopStability::Cacheable,
            }
        } else {
            Self::needs_known(program, bound, file, buffers, inputs, resources)
        };
        if result.stability == StopStability::Cacheable {
            let writable = buffers.as_mut();
            let entry = crate::run::types::KnownStop {
                epoch: writable.known_epoch,
                answer: result.answer,
            };
            if let Some(slot) = writable.known.get_mut(index) {
                *slot = entry;
            } else {
                writable.known.resize(
                    index,
                    crate::run::types::KnownStop {
                        epoch: crate::run::types::StopEpoch(0),
                        answer: StopAnswer::Proceed,
                    },
                );
                writable.known.push(entry);
            }
        }
        result
    }

    /// Check whether required upstream producers are already known empty in this file.
    fn needs_known<S>(
        program: &PreparedProgram,
        bound: &crate::prepare::types::BoundNode,
        file: ryo_table::CellWord,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> KnownCheck
    where
        S: Tables,
    {
        let mut stability = StopStability::Cacheable;
        let empty = if matches!(
            bound.call,
            OperatorCall::Select(_)
                | OperatorCall::AsOf(_)
                | OperatorCall::OrderedMatch(_)
                | OperatorCall::Intersection(_)
        ) {
            let mut any_empty = false;
            for source in &bound.producers {
                if let Producer::Node(id) = source {
                    let check = Self::known_checked(program, *id, file, buffers, inputs, resources);
                    if check.stability == StopStability::Volatile {
                        stability = StopStability::Volatile;
                    }
                    if check.answer == StopAnswer::Empty {
                        any_empty = true;
                        stability = check.stability;
                        break;
                    }
                }
            }
            any_empty
        } else if matches!(bound.call, OperatorCall::Axis(_)) {
            let mut any_empty = false;
            for source in [bound.producers.first(), bound.producers.get(2)]
                .into_iter()
                .flatten()
            {
                if let Producer::Node(id) = source {
                    let check = Self::known_checked(program, *id, file, buffers, inputs, resources);
                    if check.stability == StopStability::Volatile {
                        stability = StopStability::Volatile;
                    }
                    if check.answer == StopAnswer::Empty {
                        any_empty = true;
                        stability = check.stability;
                        break;
                    }
                }
            }
            any_empty
        } else if matches!(bound.call, OperatorCall::Union(_)) {
            if bound.producers.is_empty() {
                false
            } else {
                let mut all_empty = true;
                for source in &bound.producers {
                    let is_empty = match source {
                        Producer::Node(id) => {
                            let check =
                                Self::known_checked(program, *id, file, buffers, inputs, resources);
                            if check.stability == StopStability::Volatile {
                                stability = StopStability::Volatile;
                            }
                            check.answer == StopAnswer::Empty
                        }
                        Producer::Relation(_)
                        | Producer::Frontier(_)
                        | Producer::Hosted(_)
                        | Producer::Supplied(_)
                        | Producer::Observation(_) => false,
                    };
                    if !is_empty {
                        all_empty = false;
                        break;
                    }
                }
                all_empty
            }
        } else if let Some(Producer::Node(id)) = required_producer(program, bound) {
            let check = Self::known_checked(program, *id, file, buffers, inputs, resources);
            stability = check.stability;
            check.answer == StopAnswer::Empty
        } else {
            false
        };
        KnownCheck {
            answer: if empty {
                StopAnswer::Empty
            } else {
                StopAnswer::Proceed
            },
            stability,
        }
    }

    /// Read an already-filled relation without ever triggering a new provider fill.
    fn read_already_filled_fact<'t, S>(
        buffers: &FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        source: crate::run::schema::FactSource<'_>,
        slot: &'t std::cell::OnceCell<S::Table>,
    ) -> Result<Option<S::Reader<'t>>, crate::operator_catalog::errors::OperatorFault>
    where
        S: Tables + 't,
    {
        if !buffers.as_ref().fills.contains(&source.relation) {
            return Ok(None);
        }
        crate::run::concepts::inputs::service::read_filled_fact(buffers, inputs, source, slot)
            .map(Some)
    }

    /// Probe one source column for a literal symbol against its native field or already-filled relation.
    fn missing_fact_word<S>(
        probe: FactProbe<'_>,
        buffers: &FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> StopAnswer
    where
        S: Tables,
    {
        use ryo_symbols::Lookup as _;
        use ryo_table::TableRead as _;
        if let Some(resolved) = crate::run::concepts::native_keyed::service::resolve_tree_source(
            probe.program,
            buffers,
            probe.bound,
            probe.source,
        ) && !matches!(
            inputs.native_extent(resolved.relation),
            NativeExtent::Filled
        ) {
            let physical = physical_column(resolved.columns, probe.column);
            if resolved.form != TreeForm::Edges || physical != Some(3.into()) {
                return StopAnswer::Proceed;
            }
            if let ryo_symbols::TextLookup::Found(empty_id) =
                resources.symbols().find([].as_slice().into())
                && u64::from(probe.word) == u64::from(u32::from(empty_id))
            {
                return StopAnswer::Proceed;
            }
            return absent_field(inputs, probe.word);
        }
        let Some(Producer::Relation(id)) = probe.bound.producers.get(usize::from(probe.source))
        else {
            return StopAnswer::Proceed;
        };
        let Some(shape) = probe.bound.source_shapes.get(usize::from(probe.source)) else {
            return StopAnswer::Proceed;
        };
        let slot = std::cell::OnceCell::new();
        match Self::read_already_filled_fact(
            buffers,
            inputs,
            crate::run::schema::FactSource {
                program: probe.program,
                relation: *id,
                shape,
            },
            &slot,
        ) {
            Ok(Some(reader)) if reader.rows_of(probe.column, probe.word).0.is_empty() => {
                StopAnswer::Empty
            }
            Ok(Some(_) | None) | Err(_) => StopAnswer::Proceed,
        }
    }

    /// Check whether every literal symbol word in `words` is absent from `(source, column)`.
    fn all_fact_words_missing<S>(
        probe: FactProbe<'_>,
        words: &[crate::compare::types::LiteralWord],
        buffers: &FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> StopAnswer
    where
        S: Tables,
    {
        for &word in words {
            let mut single = probe;
            single.word = word.0.into();
            if Self::missing_fact_word(single, buffers, inputs, resources) != StopAnswer::Empty {
                return StopAnswer::Proceed;
            }
        }
        StopAnswer::Empty
    }

    /// Evaluate predicate leaves against provider facts without capturing `self` in a closure.
    fn excludes_from_facts<S>(
        test: &crate::compare::types::Scalar,
        program: &PreparedProgram,
        bound: &crate::prepare::types::BoundNode,
        buffers: &FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> StopAnswer
    where
        S: Tables,
    {
        use crate::compare::types::Scalar;
        use ryo_table::CellKind::Symbol;
        match test {
            Scalar::And(left, right) => {
                match Self::excludes_from_facts(left, program, bound, buffers, inputs, resources) {
                    StopAnswer::Empty => StopAnswer::Empty,
                    StopAnswer::Proceed => {
                        Self::excludes_from_facts(right, program, bound, buffers, inputs, resources)
                    }
                }
            }
            Scalar::Or(left, right) => {
                match Self::excludes_from_facts(left, program, bound, buffers, inputs, resources) {
                    StopAnswer::Proceed => StopAnswer::Proceed,
                    StopAnswer::Empty => {
                        Self::excludes_from_facts(right, program, bound, buffers, inputs, resources)
                    }
                }
            }
            Scalar::Compare(Comparator::Equal, left, right) => {
                match (left.as_ref(), right.as_ref()) {
                    (Scalar::Column(source, column, Symbol), Scalar::Value(Symbol, word))
                    | (Scalar::Value(Symbol, word), Scalar::Column(source, column, Symbol)) => {
                        Self::missing_fact_word(
                            FactProbe {
                                program,
                                bound,
                                source: *source,
                                column: *column,
                                word: *word,
                            },
                            buffers,
                            inputs,
                            resources,
                        )
                    }
                    _ => StopAnswer::Proceed,
                }
            }
            Scalar::Member(left, items, crate::compare::types::Membership::Inside)
                if let Scalar::Column(source, column, Symbol) = left.as_ref() =>
            {
                let mut all_empty = true;
                for item in items {
                    let is_empty = matches!(
                        item,
                        Scalar::Value(Symbol, word)
                            if Self::missing_fact_word(
                                FactProbe {
                                    program,
                                    bound,
                                    source: *source,
                                    column: *column,
                                    word: *word,
                                },
                                buffers,
                                inputs,
                                resources,
                            ) == StopAnswer::Empty
                    );
                    if !is_empty {
                        all_empty = false;
                        break;
                    }
                }
                if all_empty {
                    StopAnswer::Empty
                } else {
                    StopAnswer::Proceed
                }
            }
            Scalar::MemberSet(left, Symbol, set, crate::compare::types::Membership::Inside)
                if let Scalar::Column(source, column, Symbol) = left.as_ref() =>
            {
                Self::all_fact_words_missing(
                    FactProbe {
                        program,
                        bound,
                        source: *source,
                        column: *column,
                        word: 0.into(),
                    },
                    &set.words,
                    buffers,
                    inputs,
                    resources,
                )
            }
            Scalar::Column(..)
            | Scalar::Value(..)
            | Scalar::Compare(..)
            | Scalar::Not(_)
            | Scalar::Member(..)
            | Scalar::MemberSet(..)
            | Scalar::Test(..)
            | Scalar::RejectedPattern(..)
            | Scalar::Call(..) => StopAnswer::Proceed,
        }
    }

    /// Check whether an already-filled base relation or its indexed literal leaves prove emptiness.
    fn empty_from_facts<S>(
        program: &PreparedProgram,
        bound: &crate::prepare::types::BoundNode,
        select: Option<&crate::compare::types::Scalar>,
        buffers: &FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> StopAnswer
    where
        S: Tables,
    {
        let empty = match (&bound.call, bound.producers.as_slice()) {
            (OperatorCall::Base(_), [Producer::Relation(id)])
                if !matches!(bound.sources.as_slice(), [BoundSource::Tree { .. }])
                    && let [shape] = bound.source_shapes.as_slice() =>
            {
                let slot = std::cell::OnceCell::new();
                matches!(
                    Self::read_already_filled_fact(
                        buffers,
                        inputs,
                        crate::run::schema::FactSource {
                            program,
                            relation: *id,
                            shape,
                        },
                        &slot,
                    ),
                    Ok(Some(reader)) if usize::from(ryo_table::StoredRead::rows(&reader)) == 0
                )
            }
            _ => match select {
                Some(test) => {
                    Self::excludes_from_facts(test, program, bound, buffers, inputs, resources)
                        == StopAnswer::Empty
                }
                None => false,
            },
        };
        if empty {
            StopAnswer::Empty
        } else {
            StopAnswer::Proceed
        }
    }
}
impl<S: Tables, I: Instruments> Stops<S> for StopsService<I> {
    fn stopped<P, R>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &mut P,
        resources: &mut R,
    ) -> StopAnswer
    where
        P: PlanInputs<S>,
        R: Resources,
    {
        let start = self.instruments.enter(crate::stops::constants::STOP.into());
        let decision = match inputs.phase() {
            RunPhase::AfterLastFile(_) => StopAnswer::Proceed,
            RunPhase::File(file) => {
                match Self::known(program, node, file, buffers, inputs, resources) {
                    StopAnswer::Empty => StopAnswer::Empty,
                    StopAnswer::Proceed => needs(
                        program,
                        crate::prepare::service::bound_node(program, node),
                        |producer| {
                            crate::run::concepts::inputs::service::stored_stop(buffers, producer)
                        },
                    ),
                }
            }
        };
        self.instruments.outcome(
            crate::stops::constants::STOP.into(),
            match decision {
                StopAnswer::Empty => crate::stops::constants::EMPTY.into(),
                StopAnswer::Proceed => crate::stops::constants::PROCEED.into(),
            },
        );
        self.instruments.leave(start, &[]);
        decision
    }
}

/// Build 139's frame input. A select, a union and a worklist each decide which
/// sources are needed inside the kernel. A nondistinct count of a counted select
/// reads the select's source instead of first materializing the select.
pub(crate) fn frame_gate(program: &PreparedProgram, node: PlanNodeId) -> Option<PlanNodeId> {
    let bound = crate::prepare::service::bound_node(program, node);
    match required_producer(program, bound) {
        Some(Producer::Node(producer)) => Some(*producer),
        _ => None,
    }
}

/// The producer to inspect before opening the kernel for this node.
fn required_producer<'a>(
    program: &PreparedProgram,
    bound: &'a crate::prepare::types::BoundNode,
) -> Option<&'a Producer> {
    if matches!(
        bound.call,
        OperatorCall::Select(_)
            | OperatorCall::AsOf(_)
            | OperatorCall::OrderedMatch(_)
            | OperatorCall::Union(_)
            | OperatorCall::Worklist(_)
            | OperatorCall::Rows(_)
            | OperatorCall::Base(_)
    ) {
        return None;
    }
    if let OperatorCall::Intersection(arguments) | OperatorCall::Difference(arguments) = &bound.call
    {
        let position = arguments
            .written_inputs
            .0
            .iter()
            .position(|step| *step == arguments.left)?;
        return bound.producers.get(position);
    }
    if let OperatorCall::GroupCount(arguments) = &bound.call
        && matches!(arguments.distinct, CountedRows::Every)
        && let Some(Producer::Node(id)) = bound.producers.first()
        && matches!(crate::prepare::service::call(program, *id), OperatorCall::Select(source) if source.count == CountMark::Counted)
    {
        return None;
    }
    bound.producers.first()
}

/// The union can still produce rows while any input is unknown or has rows.
/// A join, as-of, ordered-match, intersection, or axis needs every required source, while a difference or antijoin needs its left input.
fn needs(
    program: &PreparedProgram,
    bound: &crate::prepare::types::BoundNode,
    mut decide: impl FnMut(PlanNodeId) -> StopAnswer,
) -> StopAnswer {
    let node_empty = |source: &Producer| matches!(source, Producer::Node(id) if decide(*id) == StopAnswer::Empty);
    let empty = if matches!(
        bound.call,
        OperatorCall::Select(_)
            | OperatorCall::AsOf(_)
            | OperatorCall::OrderedMatch(_)
            | OperatorCall::Intersection(_)
    ) {
        bound.producers.iter().any(node_empty)
    } else if matches!(bound.call, OperatorCall::Axis(_)) {
        [bound.producers.first(), bound.producers.get(2)]
            .into_iter()
            .flatten()
            .any(node_empty)
    } else if matches!(bound.call, OperatorCall::Union(_)) {
        !bound.producers.is_empty() && bound.producers.iter().all(node_empty)
    } else {
        required_producer(program, bound).is_some_and(node_empty)
    };
    if empty {
        StopAnswer::Empty
    } else {
        StopAnswer::Proceed
    }
}

/// Inspect only a Select's prepared predicate when proving a node empty.
fn condition(bound: &crate::prepare::types::BoundNode) -> Option<&crate::compare::types::Scalar> {
    let step = bound.binding.as_ref()?;
    match &step.as_ref().as_ref().data {
        crate::kernels::concepts::recipe::types::BoundOperation::Select(select) => {
            Some(crate::operator_catalog::collections::operators::select::item::condition(select))
        }
        crate::kernels::concepts::recipe::types::BoundOperation::Read
        | crate::kernels::concepts::recipe::types::BoundOperation::Pattern(_)
        | crate::kernels::concepts::recipe::types::BoundOperation::Ranks(_)
        | crate::kernels::concepts::recipe::types::BoundOperation::Columns(_)
        | crate::kernels::concepts::recipe::types::BoundOperation::Rows(_) => None,
    }
}

/// Restore the physical native column underlying a projected or complete view.
fn physical_column(
    columns: &[ryo_table::ColumnNumber],
    column: ryo_table::ColumnNumber,
) -> Option<ryo_table::ColumnNumber> {
    if columns.is_empty() {
        return Some(column);
    }
    let Ok(index) = usize::try_from(u32::from(column)) else {
        return None;
    };
    columns.get(index).copied()
}

/// A kind absent in this source tree can end an Elements query before requesting rows.
fn absent_kind<S>(
    program: &PreparedProgram,
    buffers: &FileBuffers<S>,
    bound: &crate::prepare::types::BoundNode,
    inputs: &impl PlanInputs<S>,
    source: SourceOrdinal,
    column: ryo_table::ColumnNumber,
    word: ryo_table::CellWord,
) -> StopAnswer
where
    S: Tables,
{
    use ryo_tree::TreeRead as _;
    let Some(resolved) = crate::run::concepts::native_keyed::service::resolve_tree_source(
        program, buffers, bound, source,
    ) else {
        return StopAnswer::Proceed;
    };
    if resolved.form != TreeForm::Elements
        || physical_column(resolved.columns, column) != Some(1.into())
        || matches!(
            inputs.native_extent(resolved.relation),
            NativeExtent::Filled
        )
    {
        return StopAnswer::Proceed;
    }
    let kind_words = inputs.kind_words();
    if ryo_tree::tree_read::service::kinds(inputs.tree().kinds_present()).any(|code| {
        let idx = usize::from(u16::from(code));
        idx >= kind_words.len() || kind_words.get(idx) == Some(&word)
    }) {
        StopAnswer::Proceed
    } else {
        StopAnswer::Empty
    }
}

/// A field name is present only when this file both names its code and has an edge using it.
fn absent_field<S>(inputs: &impl PlanInputs<S>, word: ryo_table::CellWord) -> StopAnswer
where
    S: Tables,
{
    use ryo_tree::TreeRead as _;
    let names = match inputs.field_words() {
        FieldWords::Fixed(words) | FieldWords::File(words) => words,
    };
    if names.iter().enumerate().any(|(code, name)| {
        *name == word
            && u16::try_from(code)
                .is_ok_and(|code| !inputs.tree().ids_of_field(code.into()).is_empty())
    }) {
        StopAnswer::Proceed
    } else {
        StopAnswer::Empty
    }
}

/// A positive equality, disjunction or set membership can prove a required spelling absent.
fn excludes(
    test: &crate::compare::types::Scalar,
    missing: &mut impl FnMut(SourceOrdinal, ryo_table::ColumnNumber, ryo_table::CellWord) -> StopAnswer,
) -> StopAnswer {
    use crate::compare::types::Scalar;
    use ryo_table::CellKind::Symbol;
    match test {
        Scalar::And(left, right) => match excludes(left, missing) {
            StopAnswer::Empty => StopAnswer::Empty,
            StopAnswer::Proceed => excludes(right, missing),
        },
        Scalar::Or(left, right) => match excludes(left, missing) {
            StopAnswer::Proceed => StopAnswer::Proceed,
            StopAnswer::Empty => excludes(right, missing),
        },
        Scalar::Compare(Comparator::Equal, left, right) => match (left.as_ref(), right.as_ref()) {
            (Scalar::Column(source, column, Symbol), Scalar::Value(Symbol, word))
            | (Scalar::Value(Symbol, word), Scalar::Column(source, column, Symbol)) => {
                missing(*source, *column, *word)
            }
            _ => StopAnswer::Proceed,
        },
        Scalar::Member(left, items, crate::compare::types::Membership::Inside)
            if let Scalar::Column(source, column, Symbol) = left.as_ref() =>
        {
            if items.iter().all(
                |item| matches!(item,Scalar::Value(Symbol,word) if missing(*source,*column,*word) == StopAnswer::Empty),
            ) { StopAnswer::Empty } else { StopAnswer::Proceed }
        }
        Scalar::MemberSet(left, Symbol, set, crate::compare::types::Membership::Inside)
            if let Scalar::Column(source, column, Symbol) = left.as_ref() =>
        {
            if set
                .words
                .iter()
                .all(|&word| missing(*source, *column, word.0.into()) == StopAnswer::Empty)
            {
                StopAnswer::Empty
            } else {
                StopAnswer::Proceed
            }
        }
        Scalar::Column(..)
        | Scalar::Value(..)
        | Scalar::Compare(..)
        | Scalar::Not(_)
        | Scalar::Member(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..) | Scalar::Call(..) => StopAnswer::Proceed,
    }
}
