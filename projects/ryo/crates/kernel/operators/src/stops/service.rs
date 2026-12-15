//! Early emptiness uses already-established facts, without filling an unrequested relation.
use crate::compare::types::Comparator;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::types::OperatorCall;
use crate::prefix::interface::PrefixServicePort;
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
use crate::steps::types::PlanNodeId;
use crate::steps::types::SourceOrdinal;
use crate::stops::concepts::sets::interface::SetsServicePort as _;
use crate::stops::concepts::sets::service::{
    absent_field, absent_field_items, absent_field_set, physical_column, symbol_set_contains,
};
use crate::stops::interface::Stops;
use crate::stops::types::StopAnswer;

use crate::compare::collections::functions::interface::{FunctionKind, PredicateMode};
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort as _;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort as _;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::schema::ScalarCell;
use crate::compare::service::{spelling_id, verdict};
use crate::compare::types::{PredicateOutcome, Scalar};
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::table::{schema::ColumnNumber, types::CellKind};
use ryo_table::{
    table::types::CellWord, worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_tree::tree_read::types::Presence;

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
    column: ColumnNumber,
    /// Literal symbol word that must appear in the column.
    word: CellWord,
}

/// Static stop checks selected by the worker constructor.
#[derive(Clone, Debug)]
pub struct StopsService<I, Prefix, Fns = crate::compare::service::FunctionItems> {
    /// Observer supplied by the composition root.
    instruments: I,
    /// Scalar selection supplied by the caller for this worker.
    items: Fns,
    /// Shared matcher for this worker.
    prefix: Prefix,
}
impl<I: Instruments, Prefix: PrefixServicePort, Fns: ScalarSelectionServicePort>
    crate::operator_catalog::concepts::observation::interface::ObservationServicePort
    for StopsService<I, Prefix, Fns>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<I, Prefix, Fns> crate::compare::collections::functions::interface::ScalarFamily
    for StopsService<I, Prefix, Fns>
{
    type Selection = Fns;
}
impl<I: Instruments, Prefix: PrefixServicePort, Fns: ScalarSelectionServicePort>
    StopsService<I, Prefix, Fns>
{
    /// Evaluate one file-constant expression using `file` for every column and pure literal binding.
    fn evaluate_file(
        &self,
        term: &Scalar,
        file: CellWord,
        res: &mut impl ScalarWordsServicePort,
    ) -> Result<ScalarCell, OperatorFault> {
        Ok(match term {
            Scalar::Column(_, _, kind) => ScalarCell(*kind, file),
            Scalar::Value(kind, w) => ScalarCell(*kind, *w),
            Scalar::And(left, right) => ScalarCell::from(
                (verdict(self.evaluate_file(left, file, res)?) == PredicateOutcome::Holds)
                    && (verdict(self.evaluate_file(right, file, res)?) == PredicateOutcome::Holds),
            ),
            Scalar::Or(left, right) => ScalarCell::from(
                (verdict(self.evaluate_file(left, file, res)?) == PredicateOutcome::Holds)
                    || (verdict(self.evaluate_file(right, file, res)?) == PredicateOutcome::Holds),
            ),
            Scalar::Not(value) => ScalarCell::from(
                verdict(self.evaluate_file(value, file, res)?) == PredicateOutcome::Fails,
            ),
            Scalar::Compare(op, left, right) => {
                let left_value = self.evaluate_file(left, file, res)?;
                let right_value = self.evaluate_file(right, file, res)?;
                res.compare_cells(*op, left, right, left_value, right_value)
            }
            Scalar::Member(left, items, neg) => {
                let subject = self.evaluate_file(left, file, res)?;
                let mut hit = false;
                for entry in items {
                    let alternative = self.evaluate_file(entry, file, res)?;
                    if res.compare(subject, alternative) == Some(std::cmp::Ordering::Equal) {
                        hit = true;
                        break;
                    }
                }
                ScalarCell::from(hit == (*neg == crate::compare::types::Membership::Inside))
            }
            Scalar::MemberSet(left, kind, set, neg) => {
                let subject = self.evaluate_file(left, file, res)?;
                res.evaluate_member_set(subject, *kind, set, *neg)
            }
            Scalar::Test(test, left, scope) => {
                let value = self.evaluate_file(left, file, res)?;
                res.test_scalar(test, value, *scope, None)
            }
            Scalar::RejectedPattern(pattern, reason, arguments) => {
                for argument in arguments {
                    let _value = self.evaluate_file(argument, file, res)?;
                }
                return Err(OperatorFault::InvalidPattern(Box::new(
                    crate::operator_catalog::errors::InvalidPatternFault {
                        pattern: pattern.clone(),
                        reason: reason.as_ref().clone(),
                    },
                )));
            }
            Scalar::Call(function, arguments) => {
                let mut values = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    values.push(self.evaluate_file(argument, file, res)?);
                }
                let item = self.scalar_function(*function)?;
                match FunctionKind::from(item) {
                    FunctionKind::MakeText => self.make_text(item, &values, res)?,
                    FunctionKind::Predicate => {
                        let [left, right] = values[..] else {
                            return Err(OperatorFault::WrongBinding);
                        };
                        if PredicateMode::from(item) == PredicateMode::TextOnly
                            && spelling_id(right).is_none()
                        {
                            return Ok(ScalarCell::from(false));
                        }
                        let test =
                            self.bind_literal(*function, res.spelling(right).0.as_ref().into())?;
                        ScalarCell::from(res.matched(left, &test))
                    }
                }
            }
        })
    }
    /// File-constant conjuncts use the file's path word in every file column position when the
    /// step's `file_domain` guarantees every `CellKind::File` cell equals `file` (`SingleFileClean`).
    /// Under `General`, only column-free constant conjuncts may reject without reading rows.
    fn file_rejection<'a>(
        &self,
        predicate: &'a Scalar,
        file: CellWord,
        file_domain: crate::operands::types::FileDomain,
        words: &mut impl ScalarWordsServicePort,
    ) -> Option<&'a Scalar> {
        match predicate {
            Scalar::And(left, right) => self
                .file_rejection(left, file, file_domain, words)
                .or_else(|| self.file_rejection(right, file, file_domain, words)),
            Scalar::Value(..) => None,
            term if row_column(term, file_domain).is_none() => {
                let value = self.evaluate_file(term, file, words);
                match value {
                    Ok(value) if verdict(value) == PredicateOutcome::Fails => Some(term),
                    _ => None,
                }
            }
            Scalar::Column(..)
            | Scalar::Compare(..)
            | Scalar::Or(..)
            | Scalar::Not(..)
            | Scalar::Member(..)
            | Scalar::MemberSet(..)
            | Scalar::Test(..)
            | Scalar::RejectedPattern(..)
            | Scalar::Call(..) => None,
        }
    }
    /// Observe each stop decision through the same worker recorder.
    pub fn new(items: Fns, prefix: Prefix, instruments: I) -> Self {
        Self {
            instruments,
            items,
            prefix,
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
                return if usize::from(
                    ryo_table::stored_read::interface::StoredReadServicePort::rows(
                        &buffers.store.read(table.as_ref()),
                    ),
                ) == 0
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
            let state = &buffers.scratch;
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
            && self
                .prefix
                .is_known_empty(program, node, buffers, inputs, resources)
                == Presence::Present
        {
            return StopAnswer::Empty;
        }
        if let Some(entry) = cached {
            let after = &buffers.scratch;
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
                self.excludes_kinds(program, buffers, bound, inputs, test) == StopAnswer::Empty
            }))
            || (has_stop_flag(flags, STOP_FLAG_FILE) == Presence::Present
                && select.is_some_and(|test| {
                    self.file_rejection(test, file, bound.profile.file_domain, resources)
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
        let writable = &mut buffers.scratch;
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
    ) -> Result<Option<S::Reader<'t>>, OperatorFault>
    where
        S: Tables + 't,
    {
        if !buffers.scratch.fills.contains(&source.relation) {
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
        use ryo_table::table_read::interface::TableReadServicePort as _;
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
            Ok(Some(reader)) if reader.find(probe.column, probe.word).next().is_none() => {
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
        use ryo_table::table_read::interface::TableReadServicePort as _;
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
            if reader.find(probe.column, word.0.into()).next().is_some() {
                return StopAnswer::Proceed;
            }
        }
        StopAnswer::Empty
    }

    /// Check whether every literal symbol item in `items` is absent from `(source, column)` in one pass.
    fn all_fact_items_missing<S>(
        probe: FactProbe<'_>,
        items: &[Scalar],
        buffers: &FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        empty_word: Option<CellWord>,
    ) -> StopAnswer
    where
        S: Tables,
    {
        use ryo_table::table::types::CellKind::Symbol;
        use ryo_table::table_read::interface::TableReadServicePort as _;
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
                && reader.find(probe.column, *word).next().is_some()
            {
                return StopAnswer::Proceed;
            }
        }
        StopAnswer::Empty
    }

    /// Evaluate predicate leaves against provider facts without capturing `self` in a closure.
    fn excludes_from_facts<S>(
        test: &Scalar,
        program: &PreparedProgram,
        bound: &crate::prepare::types::BoundNode,
        buffers: &FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        empty_word: Option<CellWord>,
    ) -> StopAnswer
    where
        S: Tables,
    {
        use ryo_table::table::types::CellKind::Symbol;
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
        select: Option<&Scalar>,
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
                    Ok(Some(reader)) if usize::from(ryo_table::stored_read::interface::StoredReadServicePort::rows(&reader)) == 0
                )
            }
            _ => match select {
                Some(test) => {
                    let empty_word = match resources.find_word([].as_slice().into()) {
                        ryo_symbols::lookup::types::TextLookup::Found(id) => {
                            Some(CellWord::from(u64::from(u32::from(id))))
                        }
                        ryo_symbols::lookup::types::TextLookup::Missing => None,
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
impl<
    S: Tables,
    I: Instruments,
    Prefix: PrefixServicePort,
    Fns: ScalarSelectionServicePort + Send + Sync,
> Stops<S> for StopsService<I, Prefix, Fns>
{
    type Prefix = Prefix;
    fn prefix(&self) -> &Self::Prefix {
        &self.prefix
    }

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
            .operation_observer()
            .enter(crate::stops::constants::STOP.into());
        let decision = match inputs.phase() {
            RunPhase::AfterLastFile(_) => StopAnswer::Proceed,
            RunPhase::File(file) => {
                let bound = crate::prepare::service::bound_node(program, node);
                match crate::run::concepts::inputs::service::stored(buffers, node) {
                    NodeTable::Empty => StopAnswer::Empty,
                    NodeTable::Materialized(table) => {
                        if usize::from(
                            ryo_table::stored_read::interface::StoredReadServicePort::rows(
                                &buffers.store.read(table.as_ref()),
                            ),
                        ) == 0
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
        self.operation_observer().outcome(
            crate::stops::constants::STOP.into(),
            match decision {
                StopAnswer::Empty => crate::stops::constants::EMPTY.into(),
                StopAnswer::Proceed => crate::stops::constants::PROCEED.into(),
            },
        );
        self.operation_observer().leave(start, &[]);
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
fn condition(bound: &crate::prepare::types::BoundNode) -> Option<&Scalar> {
    let step = bound.binding.as_ref()?;
    match &step.as_ref().as_ref().data {
        crate::kernels::concepts::recipe::types::BoundOperation::Select(select) => {
            Some(crate::operator_catalog::concepts::select_execution::service::condition(select))
        }
        crate::kernels::concepts::recipe::types::BoundOperation::Read
        | crate::kernels::concepts::recipe::types::BoundOperation::Pattern(_)
        | crate::kernels::concepts::recipe::types::BoundOperation::Ranks(_)
        | crate::kernels::concepts::recipe::types::BoundOperation::Columns(_)
        | crate::kernels::concepts::recipe::types::BoundOperation::Rows(_) => None,
    }
}

impl<I, Prefix, Fns> crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort
    for StopsService<I, Prefix, Fns>
{
    fn selected_functions(&self) -> &Fns {
        &self.items
    }
}
/// Return the first column that needs an actual row instead of the open file's path.
fn row_column(
    term: &Scalar,
    file_domain: crate::operands::types::FileDomain,
) -> Option<ColumnNumber> {
    use crate::operands::types::FileDomain;
    match term {
        Scalar::Column(_, column, kind) => (file_domain != FileDomain::SingleFileClean
            || *kind != CellKind::File)
            .then_some(*column),
        Scalar::Value(..) => None,
        Scalar::Compare(_, left, right) | Scalar::And(left, right) | Scalar::Or(left, right) => {
            row_column(left, file_domain).or_else(|| row_column(right, file_domain))
        }
        Scalar::Not(inner) | Scalar::Test(_, inner, _) | Scalar::MemberSet(inner, ..) => {
            row_column(inner, file_domain)
        }
        Scalar::Member(inner, items, _) => row_column(inner, file_domain)
            .or_else(|| items.iter().find_map(|item| row_column(item, file_domain))),
        Scalar::Call(_, items) | Scalar::RejectedPattern(_, _, items) => {
            items.iter().find_map(|item| row_column(item, file_domain))
        }
    }
}
