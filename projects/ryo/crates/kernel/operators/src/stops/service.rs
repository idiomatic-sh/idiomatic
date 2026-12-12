//! Early emptiness uses already-established facts, without filling an unrequested relation.
use crate::compare::types::Comparator;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::concepts::stop_meta::service::{frame_gate_producer, has_stop_flag};
use crate::prepare::constants::{
    STOP_FLAG_BASE_FACT, STOP_FLAG_FACT_WORDS, STOP_FLAG_FILE, STOP_FLAG_KIND,
};
use crate::prepare::types::PreparedProgram;
use crate::prepare::types::Producer;
use crate::prepare::types::{BoundSource, StepScope, StopDeps, StopFlags, TreeForm};
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::FileBuffers;
use crate::run::types::{NativeExtent, NodeTable, RunPhase};
use crate::stops::concepts::sets::service::{
    absent_field, absent_field_items, absent_field_set, absent_kind, absent_kind_items,
    absent_kind_set, physical_column, symbol_set_contains,
};
use crate::stops::interface::Stops;
use crate::stops::types::StopAnswer;

use instrumentation::Instruments;
use ryo_table::{CellWord, Tables};
use ryo_tree::Presence;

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
    word: CellWord,
}

/// Static stop checks selected by the worker constructor.
#[derive(Clone, Debug)]
pub struct StopsService<I> {
    /// Observer supplied by the composition root.
    functions: crate::compare::service::ScalarFunctions<I>,
}
impl<I: Instruments> StopsService<I> {
    /// Observe each stop decision through the same worker recorder.
    pub fn new(instruments: I) -> Self {
        Self {
            functions: crate::compare::service::ScalarFunctions::new(instruments),
        }
    }

    /// Preceding producers form a DAG. Cache per-file stop answers in O(1); any overwrite of a
    /// previously populated slot (`replace_frame` / `replace` / `seed`) advances `known_epoch`.
    fn known<S>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        file: CellWord,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> StopAnswer
    where
        S: Tables,
    {
        let index = crate::prepare::concepts::demands::service::plan_index(node).0;
        let bound = crate::prepare::service::bound_node(program, node);
        match crate::run::concepts::inputs::service::stored(buffers, node) {
            NodeTable::Empty => return StopAnswer::Empty,
            NodeTable::Materialized(table) => {
                return if usize::from(ryo_table::StoredRead::rows(
                    &buffers.as_ref().store.read(table.as_ref()),
                )) == 0
                {
                    StopAnswer::Empty
                } else {
                    StopAnswer::Proceed
                };
            }
            NodeTable::Absent => {}
        }
        if bound.lifetime == StepScope::CrossFile || bound.fault.is_some() {
            return StopAnswer::Proceed;
        }
        let (cached, try_prefix) = {
            let state = buffers.as_ref();
            let entry = state
                .known
                .get(index)
                .copied()
                .filter(|item| item.epoch == state.known_epoch);
            let prefix_eligible = state.prefix_ref().is_some_and(|prefix| {
                prefix.suspended_depth.0 == 0
                    && prefix.evaluated_fingerprint == program.as_ref().prefix.fingerprint
            }) && program
                .as_ref()
                .prefix
                .node_to_matcher
                .get(index)
                .is_some_and(Option::is_some);
            (entry, prefix_eligible)
        };
        if cached.is_some_and(|entry| entry.answer == StopAnswer::Empty) {
            return StopAnswer::Empty;
        }
        if try_prefix
            && crate::run::concepts::prefix::service::is_known_empty(
                program, node, buffers, inputs, resources,
            ) == Presence::Present
        {
            return StopAnswer::Empty;
        }
        if let Some(entry) = cached {
            let after = buffers.as_ref();
            let deps = bound.profile.relation_deps;
            let mask_clean =
                (deps.mask.0 & (after.empty_fills_mask.0 ^ entry.seen_empty_mask.0)) == 0;
            let overflow_clean = deps.overflow == crate::prepare::types::RelationOverflow::Bounded
                || entry.seen_overflow == after.empty_fills_overflow;
            if mask_clean && overflow_clean {
                return StopAnswer::Proceed;
            }
        }
        let flags = bound.stop_flags;
        let select_mask = StopFlags(STOP_FLAG_KIND.0 | STOP_FLAG_FILE.0 | STOP_FLAG_FACT_WORDS.0);
        let select = if has_stop_flag(flags, select_mask) == Presence::Present {
            condition(bound)
        } else {
            None
        };
        let fact_mask = StopFlags(STOP_FLAG_BASE_FACT.0 | STOP_FLAG_FACT_WORDS.0);
        let known_empty = (has_stop_flag(flags, STOP_FLAG_KIND) == Presence::Present
            && select.is_some_and(|test| {
                excludes_kinds(program, buffers, bound, inputs, test) == StopAnswer::Empty
            }))
            || (has_stop_flag(flags, STOP_FLAG_FILE) == Presence::Present
                && select.is_some_and(|test| {
                    self.functions
                        .file_rejection(test, file, bound.profile.file_domain, resources)
                        .is_some()
                }))
            || self.needs_known(program, bound, file, buffers, inputs, resources)
                == StopAnswer::Empty
            || (has_stop_flag(flags, fact_mask) == Presence::Present
                && Self::empty_from_facts(program, bound, select, buffers, inputs, resources)
                    == StopAnswer::Empty);
        let decision = if known_empty {
            StopAnswer::Empty
        } else {
            StopAnswer::Proceed
        };
        Self::cache_known(buffers, node, decision);
        decision
    }

    /// Store `decision` in the per-file known-stop table for `node`.
    fn cache_known<S>(buffers: &mut FileBuffers<S>, node: PlanNodeId, decision: StopAnswer)
    where
        S: Tables,
    {
        let index = crate::prepare::concepts::demands::service::plan_index(node).0;
        let writable = buffers.as_mut();
        let entry = crate::run::types::KnownStop {
            epoch: writable.known_epoch,
            seen_empty_mask: writable.empty_fills_mask,
            seen_overflow: writable.empty_fills_overflow,
            answer: decision,
        };
        if let Some(slot) = writable.known.get_mut(index) {
            *slot = entry;
        } else {
            writable.known.resize(
                index,
                crate::run::types::KnownStop {
                    epoch: crate::run::types::StopEpoch(0),
                    seen_empty_mask: crate::run::types::EmptyRelationMask(0),
                    seen_overflow: crate::run::types::OverflowEpoch(0),
                    answer: StopAnswer::Proceed,
                },
            );
            writable.known.push(entry);
        }
    }

    /// Check whether required upstream producers are already known empty in this file.
    fn needs_known<S>(
        &self,
        program: &PreparedProgram,
        bound: &crate::prepare::types::BoundNode,
        file: CellWord,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> StopAnswer
    where
        S: Tables,
    {
        let empty = match &bound.stop_deps {
            StopDeps::None => false,
            StopDeps::One(id) => {
                self.known(program, *id, file, buffers, inputs, resources) == StopAnswer::Empty
            }
            StopDeps::AnyTwo(first, second) => {
                self.known(program, *first, file, buffers, inputs, resources) == StopAnswer::Empty
                    || self.known(program, *second, file, buffers, inputs, resources)
                        == StopAnswer::Empty
            }
            StopDeps::AnyMany(ids) => {
                let mut any_empty = false;
                for &id in ids {
                    if self.known(program, id, file, buffers, inputs, resources)
                        == StopAnswer::Empty
                    {
                        any_empty = true;
                        break;
                    }
                }
                any_empty
            }
            StopDeps::AllOf(ids) => {
                let mut all_empty = !ids.is_empty();
                for &id in ids {
                    if self.known(program, id, file, buffers, inputs, resources)
                        != StopAnswer::Empty
                    {
                        all_empty = false;
                        break;
                    }
                }
                all_empty
            }
        };
        if empty {
            StopAnswer::Empty
        } else {
            StopAnswer::Proceed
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
        empty_word: Option<CellWord>,
    ) -> StopAnswer
    where
        S: Tables,
    {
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
            if empty_word == Some(probe.word) {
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
            Ok(Some(reader))
                if reader.find(probe.column, probe.word, |_| ryo_table::RowHit::Hit)
                    != ryo_table::RowHit::Hit =>
            {
                StopAnswer::Empty
            }
            Ok(Some(_) | None) | Err(_) => StopAnswer::Proceed,
        }
    }

    /// Check whether every literal symbol word in `set` is absent from `(source, column)` in one pass.
    fn all_fact_words_missing<S>(
        probe: FactProbe<'_>,
        set: &crate::compare::types::SymbolSet,
        buffers: &FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        empty_word: Option<CellWord>,
    ) -> StopAnswer
    where
        S: Tables,
    {
        use ryo_table::TableRead as _;
        if set.words.is_empty() {
            return StopAnswer::Empty;
        }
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
            if empty_word.is_some_and(|empty| symbol_set_contains(set, empty) == Presence::Present)
            {
                return StopAnswer::Proceed;
            }
            return absent_field_set(inputs, set);
        }
        let Some(Producer::Relation(id)) = probe.bound.producers.get(usize::from(probe.source))
        else {
            return StopAnswer::Proceed;
        };
        let Some(shape) = probe.bound.source_shapes.get(usize::from(probe.source)) else {
            return StopAnswer::Proceed;
        };
        let slot = std::cell::OnceCell::new();
        let Ok(Some(reader)) = Self::read_already_filled_fact(
            buffers,
            inputs,
            crate::run::schema::FactSource {
                program: probe.program,
                relation: *id,
                shape,
            },
            &slot,
        ) else {
            return StopAnswer::Proceed;
        };
        for &word in set.words.iter() {
            if reader.find(probe.column, word.0.into(), |_| ryo_table::RowHit::Hit)
                == ryo_table::RowHit::Hit
            {
                return StopAnswer::Proceed;
            }
        }
        StopAnswer::Empty
    }

    /// Check whether every literal symbol item in `items` is absent from `(source, column)` in one pass.
    fn all_fact_items_missing<S>(
        probe: FactProbe<'_>,
        items: &[crate::compare::types::Scalar],
        buffers: &FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        empty_word: Option<CellWord>,
    ) -> StopAnswer
    where
        S: Tables,
    {
        use crate::compare::types::Scalar;
        use ryo_table::CellKind::Symbol;
        use ryo_table::TableRead as _;
        if items.is_empty() {
            return StopAnswer::Empty;
        }
        if !items
            .iter()
            .all(|item| matches!(item, Scalar::Value(Symbol, _)))
        {
            return StopAnswer::Proceed;
        }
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
            if empty_word.is_some_and(|empty| {
                items
                    .iter()
                    .any(|item| matches!(item, Scalar::Value(Symbol, word) if *word == empty))
            }) {
                return StopAnswer::Proceed;
            }
            return absent_field_items(inputs, items);
        }
        let Some(Producer::Relation(id)) = probe.bound.producers.get(usize::from(probe.source))
        else {
            return StopAnswer::Proceed;
        };
        let Some(shape) = probe.bound.source_shapes.get(usize::from(probe.source)) else {
            return StopAnswer::Proceed;
        };
        let slot = std::cell::OnceCell::new();
        let Ok(Some(reader)) = Self::read_already_filled_fact(
            buffers,
            inputs,
            crate::run::schema::FactSource {
                program: probe.program,
                relation: *id,
                shape,
            },
            &slot,
        ) else {
            return StopAnswer::Proceed;
        };
        for item in items {
            if let Scalar::Value(Symbol, word) = item
                && reader.find(probe.column, *word, |_| ryo_table::RowHit::Hit)
                    == ryo_table::RowHit::Hit
            {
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
        empty_word: Option<CellWord>,
    ) -> StopAnswer
    where
        S: Tables,
    {
        use crate::compare::types::Scalar;
        use ryo_table::CellKind::Symbol;
        match test {
            Scalar::And(left, right) => {
                match Self::excludes_from_facts(left, program, bound, buffers, inputs, empty_word) {
                    StopAnswer::Empty => StopAnswer::Empty,
                    StopAnswer::Proceed => Self::excludes_from_facts(
                        right, program, bound, buffers, inputs, empty_word,
                    ),
                }
            }
            Scalar::Or(left, right) => {
                match Self::excludes_from_facts(left, program, bound, buffers, inputs, empty_word) {
                    StopAnswer::Proceed => StopAnswer::Proceed,
                    StopAnswer::Empty => Self::excludes_from_facts(
                        right, program, bound, buffers, inputs, empty_word,
                    ),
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
                            empty_word,
                        )
                    }
                    _ => StopAnswer::Proceed,
                }
            }
            Scalar::Member(left, items, crate::compare::types::Membership::Inside)
                if let Scalar::Column(source, column, Symbol) = left.as_ref() =>
            {
                Self::all_fact_items_missing(
                    FactProbe {
                        program,
                        bound,
                        source: *source,
                        column: *column,
                        word: 0.into(),
                    },
                    items,
                    buffers,
                    inputs,
                    empty_word,
                )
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
                    set,
                    buffers,
                    inputs,
                    empty_word,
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
        use ryo_symbols::Lookup as _;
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
                    let empty_word = match resources.symbols().find([].as_slice().into()) {
                        ryo_symbols::TextLookup::Found(id) => {
                            Some(CellWord::from(u64::from(u32::from(id))))
                        }
                        ryo_symbols::TextLookup::Missing => None,
                    };
                    Self::excludes_from_facts(test, program, bound, buffers, inputs, empty_word)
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
        let start = self
            .functions
            .instruments()
            .enter(crate::stops::constants::STOP.into());
        let decision = match inputs.phase() {
            RunPhase::AfterLastFile(_) => StopAnswer::Proceed,
            RunPhase::File(file) => {
                let bound = crate::prepare::service::bound_node(program, node);
                match crate::run::concepts::inputs::service::stored(buffers, node) {
                    NodeTable::Empty => StopAnswer::Empty,
                    NodeTable::Materialized(table) => {
                        if usize::from(ryo_table::StoredRead::rows(
                            &buffers.as_ref().store.read(table.as_ref()),
                        )) == 0
                        {
                            StopAnswer::Empty
                        } else {
                            StopAnswer::Proceed
                        }
                    }
                    NodeTable::Absent => {
                        if bound.lifetime == StepScope::PerFile && bound.fault.is_none() {
                            if needs_stored(bound, buffers) == StopAnswer::Empty {
                                StopAnswer::Empty
                            } else {
                                self.known(program, node, file, buffers, inputs, resources)
                            }
                        } else {
                            match self.known(program, node, file, buffers, inputs, resources) {
                                StopAnswer::Empty => StopAnswer::Empty,
                                StopAnswer::Proceed => needs_stored(bound, buffers),
                            }
                        }
                    }
                }
            }
        };
        self.functions.instruments().outcome(
            crate::stops::constants::STOP.into(),
            match decision {
                StopAnswer::Empty => crate::stops::constants::EMPTY.into(),
                StopAnswer::Proceed => crate::stops::constants::PROCEED.into(),
            },
        );
        self.functions.instruments().leave(start, &[]);
        decision
    }
}

/// Build 139's frame input. A select, a union and a worklist each decide which
/// sources are needed inside the kernel. A nondistinct count of a counted select
/// reads the select's source instead of first materializing the select.
pub(crate) fn frame_gate(program: &PreparedProgram, node: PlanNodeId) -> Option<PlanNodeId> {
    let bound = crate::prepare::service::bound_node(program, node);
    match frame_gate_producer(program, bound) {
        Some(Producer::Node(producer)) => Some(*producer),
        _ => None,
    }
}

/// Check precomputed upstream stop dependencies against already-stored per-file tables.
fn needs_stored<S>(bound: &crate::prepare::types::BoundNode, buffers: &FileBuffers<S>) -> StopAnswer
where
    S: Tables,
{
    use crate::run::concepts::inputs::service::stored_stop;
    let empty = match &bound.stop_deps {
        StopDeps::None => false,
        StopDeps::One(id) => stored_stop(buffers, *id) == StopAnswer::Empty,
        StopDeps::AnyTwo(first, second) => {
            stored_stop(buffers, *first) == StopAnswer::Empty
                || stored_stop(buffers, *second) == StopAnswer::Empty
        }
        StopDeps::AnyMany(ids) => ids
            .iter()
            .any(|&id| stored_stop(buffers, id) == StopAnswer::Empty),
        StopDeps::AllOf(ids) => {
            !ids.is_empty()
                && ids
                    .iter()
                    .all(|&id| stored_stop(buffers, id) == StopAnswer::Empty)
        }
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

/// Evaluate positive kind equality, disjunction, or set membership leaves against `kinds_present()`.
fn excludes_kinds<S>(
    program: &PreparedProgram,
    buffers: &FileBuffers<S>,
    bound: &crate::prepare::types::BoundNode,
    inputs: &impl PlanInputs<S>,
    test: &crate::compare::types::Scalar,
) -> StopAnswer
where
    S: Tables,
{
    use crate::compare::types::Scalar;
    use ryo_table::CellKind::Symbol;
    match test {
        Scalar::And(left, right) => match excludes_kinds(program, buffers, bound, inputs, left) {
            StopAnswer::Empty => StopAnswer::Empty,
            StopAnswer::Proceed => excludes_kinds(program, buffers, bound, inputs, right),
        },
        Scalar::Or(left, right) => match excludes_kinds(program, buffers, bound, inputs, left) {
            StopAnswer::Proceed => StopAnswer::Proceed,
            StopAnswer::Empty => excludes_kinds(program, buffers, bound, inputs, right),
        },
        Scalar::Compare(Comparator::Equal, left, right) => match (left.as_ref(), right.as_ref()) {
            (Scalar::Column(source, column, Symbol), Scalar::Value(Symbol, word))
            | (Scalar::Value(Symbol, word), Scalar::Column(source, column, Symbol)) => {
                absent_kind(program, buffers, bound, inputs, *source, *column, *word)
            }
            _ => StopAnswer::Proceed,
        },
        Scalar::Member(left, items, crate::compare::types::Membership::Inside)
            if let Scalar::Column(source, column, Symbol) = left.as_ref() =>
        {
            absent_kind_items(program, buffers, bound, inputs, *source, *column, items)
        }
        Scalar::MemberSet(left, Symbol, set, crate::compare::types::Membership::Inside)
            if let Scalar::Column(source, column, Symbol) = left.as_ref() =>
        {
            absent_kind_set(program, buffers, bound, inputs, *source, *column, set)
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
