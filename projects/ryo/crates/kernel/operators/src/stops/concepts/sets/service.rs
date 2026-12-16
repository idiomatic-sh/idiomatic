//! Single-pass membership tests against sparse `SymbolSet` bitmaps and open-file tree vocabularies.
use super::interface::SetsServicePort;
use super::schema::Projection;
use crate::compare::schema::MembershipHit;
use crate::compare::types::{Comparator, Membership, Scalar, SymbolSet};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, PreparedProgram, TreeForm};
use crate::prepare::types::{BoundSource, Producer};
use crate::run::concepts::input_store::interface::InputStoreServicePort as _;
use crate::run::concepts::inputs::types::FactSource;
use crate::run::concepts::native_keyed::schema::TreeSource;
use crate::run::types::{FieldWords, FileBuffers, NativeExtent};
use crate::steps::types::SourceOrdinal;
use crate::stops::concepts::sets_binding::interface::SetsBindingServicePort;
use crate::stops::types::{FactPredicate, StopAnswer};
use instrumentation::Instruments;
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind::Symbol;
use ryo_table::table::types::CellWord;
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::types::FieldCode;
use std::cell::OnceCell;

/// Parameters identifying one symbol column and literal word to probe for early emptiness.
#[derive(Clone, Copy)]
struct FactProbe<'a> {
    /// Prepared graph supplying relation demands.
    program: &'a PreparedProgram,
    /// Bound node whose source is being probed.
    bound: &'a BoundNode,
    /// Source ordinal on `bound`.
    source: SourceOrdinal,
    /// Column within the probed source.
    column: ColumnNumber,
    /// Literal symbol word that must appear in the column.
    word: CellWord,
}

/// Select read-only probes for each active frame.
#[derive(Clone)]
pub(super) struct SetsFactory<I> {
    /// Observer shared across probes.
    instruments: I,
}
impl<I: Instruments> SetsFactory<I> {
    /// Retain the caller's observer.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> ObservationServicePort for SetsFactory<I> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<I: Instruments> SetsBindingServicePort for SetsFactory<I> {
    type Probe<'a, S, P>
        = SetsService<'a, Self, S, P>
    where
        Self: 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a;
}
impl<'a, W: ObservationServicePort, S: Tables, P: PlanInputsServicePort<S>>
    From<(&'a W, &'a FileBuffers<S>, &'a P)> for SetsService<'a, W, S, P>
{
    fn from((policy, buffers, inputs): (&'a W, &'a FileBuffers<S>, &'a P)) -> Self {
        Self::new(policy.operation_observer(), buffers, inputs)
    }
}
/// Read the worker's tree and already-filled relations without taking a mutable borrow.
pub(super) struct SetsService<'a, W: ObservationServicePort, S: Tables, P> {
    /// Recorder shared by all decisions for the worker.
    instruments: &'a W::Kit,
    /// Existing relation fills and tables.
    buffers: &'a FileBuffers<S>,
    /// Syntax and facts for the current file.
    inputs: &'a P,
}

impl<'a, I: Instruments, W: ObservationServicePort<Kit = I>, S: Tables, P: PlanInputsServicePort<S>>
    SetsService<'a, W, S, P>
{
    /// Borrow the worker state for a single read-only probe.
    pub(super) const fn new(
        instruments: &'a I,
        buffers: &'a FileBuffers<S>,
        inputs: &'a P,
    ) -> Self {
        Self {
            instruments,
            buffers,
            inputs,
        }
    }
    /// Check whether a single `TreeForm::Elements` kind word is absent from the open file's tree.
    fn absent_kind(
        &self,
        program: &PreparedProgram,
        bound: &BoundNode,
        source: SourceOrdinal,
        column: ColumnNumber,
        word: CellWord,
    ) -> StopAnswer {
        let TreeSource::Resolved(resolved) =
            TreeSource::from((program, &self.buffers.scratch, bound, source))
        else {
            return StopAnswer::Proceed;
        };
        if resolved.form != TreeForm::Elements
            || Option::<ColumnNumber>::from(Projection(resolved.columns, column)) != Some(1.into())
            || matches!(
                self.inputs.native_extent(resolved.relation),
                NativeExtent::Filled
            )
        {
            return StopAnswer::Proceed;
        }
        let kind_words = self.inputs.kind_words();
        if self
            .inputs
            .tree_reader()
            .kinds(self.inputs.tree())
            .any(|code| {
                let idx = usize::from(u16::from(code));
                idx >= kind_words.len() || kind_words.get(idx) == Some(&word)
            })
        {
            StopAnswer::Proceed
        } else {
            StopAnswer::Empty
        }
    }

    /// Check in a single `kinds_present()` pass whether every word in `set` is absent from the tree.
    fn absent_kind_set(
        &self,
        program: &PreparedProgram,
        bound: &BoundNode,
        source: SourceOrdinal,
        column: ColumnNumber,
        set: &SymbolSet,
    ) -> StopAnswer {
        if set.words.is_empty() {
            return StopAnswer::Empty;
        }
        let TreeSource::Resolved(resolved) =
            TreeSource::from((program, &self.buffers.scratch, bound, source))
        else {
            return StopAnswer::Proceed;
        };
        if resolved.form != TreeForm::Elements
            || Option::<ColumnNumber>::from(Projection(resolved.columns, column)) != Some(1.into())
            || matches!(
                self.inputs.native_extent(resolved.relation),
                NativeExtent::Filled
            )
        {
            return StopAnswer::Proceed;
        }
        let kind_words = self.inputs.kind_words();
        if self
            .inputs
            .tree_reader()
            .kinds(self.inputs.tree())
            .any(|code| {
                let idx = usize::from(u16::from(code));
                kind_words.get(idx).is_none_or(|&present| {
                    MembershipHit::from((set, present)) == MembershipHit::Present
                })
            })
        {
            StopAnswer::Proceed
        } else {
            StopAnswer::Empty
        }
    }

    /// Check in a single `kinds_present()` pass whether every literal symbol in `items` is absent.
    fn absent_kind_items(
        &self,
        program: &PreparedProgram,
        bound: &BoundNode,
        source: SourceOrdinal,
        column: ColumnNumber,
        items: &[Scalar],
    ) -> StopAnswer {
        if items.is_empty() {
            return StopAnswer::Empty;
        }
        if !items
            .iter()
            .all(|item| matches!(item, Scalar::Value(Symbol, _)))
        {
            return StopAnswer::Proceed;
        }
        let TreeSource::Resolved(resolved) =
            TreeSource::from((program, &self.buffers.scratch, bound, source))
        else {
            return StopAnswer::Proceed;
        };
        if resolved.form != TreeForm::Elements
            || Option::<ColumnNumber>::from(Projection(resolved.columns, column)) != Some(1.into())
            || matches!(
                self.inputs.native_extent(resolved.relation),
                NativeExtent::Filled
            )
        {
            return StopAnswer::Proceed;
        }
        let kind_words = self.inputs.kind_words();
        if self
            .inputs
            .tree_reader()
            .kinds(self.inputs.tree())
            .any(|code| {
                let idx = usize::from(u16::from(code));
                kind_words.get(idx).is_none_or(|present| {
                    items
                        .iter()
                        .any(|item| matches!(item, Scalar::Value(Symbol, word) if word == present))
                })
            })
        {
            StopAnswer::Proceed
        } else {
            StopAnswer::Empty
        }
    }

    /// A field name is present only when this file both names its code and has an edge using it.
    fn absent_field(&self, word: CellWord) -> StopAnswer {
        let names = match self.inputs.field_words() {
            FieldWords::Fixed(words) | FieldWords::File(words) => words,
        };
        if names.iter().enumerate().any(|(code, name)| {
            *name == word
                && u16::try_from(code)
                    .is_ok_and(|code| !self.inputs.tree()[FieldCode::from(code)].is_empty())
        }) {
            StopAnswer::Proceed
        } else {
            StopAnswer::Empty
        }
    }

    /// Check in a single `field_words()` scan whether every word in `set` is absent from the tree.
    fn absent_field_set(&self, set: &SymbolSet) -> StopAnswer {
        let names = match self.inputs.field_words() {
            FieldWords::Fixed(words) | FieldWords::File(words) => words,
        };
        if names.iter().enumerate().any(|(code, name)| {
            MembershipHit::from((set, *name)) == MembershipHit::Present
                && u16::try_from(code)
                    .is_ok_and(|code| !self.inputs.tree()[FieldCode::from(code)].is_empty())
        }) {
            StopAnswer::Proceed
        } else {
            StopAnswer::Empty
        }
    }

    /// Check in a single `field_words()` scan whether every literal symbol in `items` is absent.
    fn absent_field_items(&self, items: &[Scalar]) -> StopAnswer {
        let names = match self.inputs.field_words() {
            FieldWords::Fixed(words) | FieldWords::File(words) => words,
        };
        if names.iter().enumerate().any(|(code, name)| {
            items
                .iter()
                .any(|item| matches!(item, Scalar::Value(Symbol, word) if word == name))
                && u16::try_from(code)
                    .is_ok_and(|code| !self.inputs.tree()[FieldCode::from(code)].is_empty())
        }) {
            StopAnswer::Proceed
        } else {
            StopAnswer::Empty
        }
    }

    /// Evaluate positive kind equality, disjunction, or set membership leaves against `kinds_present()`.
    fn kind_decision(
        &self,
        program: &PreparedProgram,
        bound: &BoundNode,
        test: &Scalar,
    ) -> StopAnswer {
        match test {
            Scalar::And(left, right) => match self.kind_decision(program, bound, left) {
                StopAnswer::Empty => StopAnswer::Empty,
                StopAnswer::Proceed => self.kind_decision(program, bound, right),
            },
            Scalar::Or(left, right) => match self.kind_decision(program, bound, left) {
                StopAnswer::Proceed => StopAnswer::Proceed,
                StopAnswer::Empty => self.kind_decision(program, bound, right),
            },
            Scalar::Compare(Comparator::Equal, left, right) => {
                match (left.as_ref(), right.as_ref()) {
                    (Scalar::Column(source, column, Symbol), Scalar::Value(Symbol, word))
                    | (Scalar::Value(Symbol, word), Scalar::Column(source, column, Symbol)) => {
                        self.absent_kind(program, bound, *source, *column, *word)
                    }
                    _ => StopAnswer::Proceed,
                }
            }
            Scalar::Member(left, items, Membership::Inside)
                if let Scalar::Column(source, column, Symbol) = left.as_ref() =>
            {
                self.absent_kind_items(program, bound, *source, *column, items)
            }
            Scalar::MemberSet(left, Symbol, set, Membership::Inside)
                if let Scalar::Column(source, column, Symbol) = left.as_ref() =>
            {
                self.absent_kind_set(program, bound, *source, *column, set)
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
    /// Read an already-filled relation without ever triggering a new provider fill.
    fn read_already_filled_fact<'t>(
        &self,
        source: FactSource<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<Option<S::Reader<'t>>, OperatorFault>
    where
        S: 't,
    {
        if !self.buffers.scratch.fills.contains(&source.relation) {
            return Ok(None);
        }
        self.buffers
            .store
            .read_filled_fact(source, slot, self.inputs.facts(source.relation))
            .map(Some)
    }

    /// Probe one source column for a literal symbol against its native field or already-filled relation.
    fn missing_fact_word(&self, probe: FactProbe<'_>, empty_word: Option<CellWord>) -> StopAnswer {
        if let TreeSource::Resolved(resolved) = TreeSource::from((
            probe.program,
            &self.buffers.scratch,
            probe.bound,
            probe.source,
        )) && !matches!(
            self.inputs.native_extent(resolved.relation),
            NativeExtent::Filled
        ) {
            let physical = Option::<ColumnNumber>::from(Projection(resolved.columns, probe.column));
            if resolved.form != TreeForm::Edges || physical != Some(3.into()) {
                return StopAnswer::Proceed;
            }
            if empty_word == Some(probe.word) {
                return StopAnswer::Proceed;
            }
            return self.absent_field(probe.word);
        }
        let Some(Producer::Relation(id)) = probe.bound.producers.get(usize::from(probe.source))
        else {
            return StopAnswer::Proceed;
        };
        let Some(shape) = probe.bound.source_shapes.get(usize::from(probe.source)) else {
            return StopAnswer::Proceed;
        };
        let slot = OnceCell::new();
        match self.read_already_filled_fact(
            FactSource {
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
    fn all_fact_words_missing(
        &self,
        probe: FactProbe<'_>,
        set: &SymbolSet,
        empty_word: Option<CellWord>,
    ) -> StopAnswer {
        if set.words.is_empty() {
            return StopAnswer::Empty;
        }
        if let TreeSource::Resolved(resolved) = TreeSource::from((
            probe.program,
            &self.buffers.scratch,
            probe.bound,
            probe.source,
        )) && !matches!(
            self.inputs.native_extent(resolved.relation),
            NativeExtent::Filled
        ) {
            let physical = Option::<ColumnNumber>::from(Projection(resolved.columns, probe.column));
            if resolved.form != TreeForm::Edges || physical != Some(3.into()) {
                return StopAnswer::Proceed;
            }
            if empty_word
                .is_some_and(|empty| MembershipHit::from((set, empty)) == MembershipHit::Present)
            {
                return StopAnswer::Proceed;
            }
            return self.absent_field_set(set);
        }
        let Some(Producer::Relation(id)) = probe.bound.producers.get(usize::from(probe.source))
        else {
            return StopAnswer::Proceed;
        };
        let Some(shape) = probe.bound.source_shapes.get(usize::from(probe.source)) else {
            return StopAnswer::Proceed;
        };
        let slot = OnceCell::new();
        let Ok(Some(reader)) = self.read_already_filled_fact(
            FactSource {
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
    fn all_fact_items_missing(
        &self,
        probe: FactProbe<'_>,
        items: &[Scalar],
        empty_word: Option<CellWord>,
    ) -> StopAnswer {
        if items.is_empty() {
            return StopAnswer::Empty;
        }
        if !items
            .iter()
            .all(|item| matches!(item, Scalar::Value(Symbol, _)))
        {
            return StopAnswer::Proceed;
        }
        if let TreeSource::Resolved(resolved) = TreeSource::from((
            probe.program,
            &self.buffers.scratch,
            probe.bound,
            probe.source,
        )) && !matches!(
            self.inputs.native_extent(resolved.relation),
            NativeExtent::Filled
        ) {
            let physical = Option::<ColumnNumber>::from(Projection(resolved.columns, probe.column));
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
            return self.absent_field_items(items);
        }
        let Some(Producer::Relation(id)) = probe.bound.producers.get(usize::from(probe.source))
        else {
            return StopAnswer::Proceed;
        };
        let Some(shape) = probe.bound.source_shapes.get(usize::from(probe.source)) else {
            return StopAnswer::Proceed;
        };
        let slot = OnceCell::new();
        let Ok(Some(reader)) = self.read_already_filled_fact(
            FactSource {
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
    fn excludes_from_facts(
        &self,
        test: &Scalar,
        program: &PreparedProgram,
        bound: &BoundNode,
        empty_word: Option<CellWord>,
    ) -> StopAnswer {
        match test {
            Scalar::And(left, right) => {
                match self.excludes_from_facts(left, program, bound, empty_word) {
                    StopAnswer::Empty => StopAnswer::Empty,
                    StopAnswer::Proceed => {
                        self.excludes_from_facts(right, program, bound, empty_word)
                    }
                }
            }
            Scalar::Or(left, right) => {
                match self.excludes_from_facts(left, program, bound, empty_word) {
                    StopAnswer::Proceed => StopAnswer::Proceed,
                    StopAnswer::Empty => {
                        self.excludes_from_facts(right, program, bound, empty_word)
                    }
                }
            }
            Scalar::Compare(Comparator::Equal, left, right) => {
                match (left.as_ref(), right.as_ref()) {
                    (Scalar::Column(source, column, Symbol), Scalar::Value(Symbol, word))
                    | (Scalar::Value(Symbol, word), Scalar::Column(source, column, Symbol)) => self
                        .missing_fact_word(
                            FactProbe {
                                program,
                                bound,
                                source: *source,
                                column: *column,
                                word: *word,
                            },
                            empty_word,
                        ),
                    _ => StopAnswer::Proceed,
                }
            }
            Scalar::Member(left, items, Membership::Inside)
                if let Scalar::Column(source, column, Symbol) = left.as_ref() =>
            {
                self.all_fact_items_missing(
                    FactProbe {
                        program,
                        bound,
                        source: *source,
                        column: *column,
                        word: 0.into(),
                    },
                    items,
                    empty_word,
                )
            }
            Scalar::MemberSet(left, Symbol, set, Membership::Inside)
                if let Scalar::Column(source, column, Symbol) = left.as_ref() =>
            {
                self.all_fact_words_missing(
                    FactProbe {
                        program,
                        bound,
                        source: *source,
                        column: *column,
                        word: 0.into(),
                    },
                    set,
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
}
impl<I: Instruments, S: Tables, P: PlanInputsServicePort<S>> SetsServicePort
    for SetsService<'_, SetsFactory<I>, S, P>
{
    fn excludes_kinds(
        &self,
        program: &PreparedProgram,
        bound: &BoundNode,
        test: &Scalar,
    ) -> StopAnswer {
        let kit = self.instruments;
        let point = concat!(module_path!(), stringify!(::excludes_kinds)).into();
        let start = kit.enter(point);
        let decision = self.kind_decision(program, bound, test);
        kit.outcome(
            point,
            match decision {
                StopAnswer::Empty => crate::stops::constants::EMPTY.into(),
                StopAnswer::Proceed => crate::stops::constants::PROCEED.into(),
            },
        );
        kit.leave(start, &[]);
        decision
    }
    /// Check whether an already-filled base relation or its indexed literal leaves prove emptiness.
    fn excludes_facts(
        &self,
        program: &PreparedProgram,
        bound: &BoundNode,
        predicate: FactPredicate<'_>,
    ) -> StopAnswer {
        let empty = match (&bound.call, bound.producers.as_slice()) {
            (OperatorCall::Base(_), [Producer::Relation(id)])
                if !matches!(bound.sources.as_slice(), [BoundSource::Tree { .. }])
                    && let [shape] = bound.source_shapes.as_slice() =>
            {
                let slot = OnceCell::new();
                matches!(
                    self.read_already_filled_fact(
                        FactSource {
                            program,
                            relation: *id,
                            shape,
                        },
                        &slot,
                    ),
                    Ok(Some(reader)) if usize::from(StoredReadServicePort::rows(&reader)) == 0
                )
            }
            _ => match predicate {
                FactPredicate::Select(test, empty) => {
                    let empty_word = match empty {
                        TextLookup::Found(id) => Some(CellWord::from(u64::from(u32::from(id)))),
                        TextLookup::Missing => None,
                    };
                    self.excludes_from_facts(test, program, bound, empty_word) == StopAnswer::Empty
                }
                FactPredicate::Base => false,
            },
        };
        if empty {
            StopAnswer::Empty
        } else {
            StopAnswer::Proceed
        }
    }
}
