//! Single-pass membership tests against sparse `SymbolSet` bitmaps and open-file tree vocabularies.
use super::interface::SetsServicePort;
use crate::compare::service::MembershipHit;
use crate::compare::types::{Comparator, Membership, Scalar, SymbolSet};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, PreparedProgram, TreeForm};
use crate::run::types::{FieldWords, FileBuffers, NativeExtent};
use crate::steps::types::SourceOrdinal;
use crate::stops::types::StopAnswer;
use instrumentation::Instruments as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind::Symbol;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::types::{FieldCode, Presence};

/// Fast O(1)/O(log B) membership test against a sparse 64-bit `SymbolSet`, delegating to `compare`.
#[must_use = "Inspect symbol membership before proving a predicate leaf empty."]
pub(crate) fn symbol_set_contains(set: &SymbolSet, word: CellWord) -> Presence {
    match crate::compare::service::symbol_set_contains(set, word) {
        MembershipHit::Present => Presence::Present,
        MembershipHit::Absent => Presence::Absent,
    }
}

/// Restore the physical native column underlying a projected or complete view.
pub(crate) fn physical_column(
    columns: &[ColumnNumber],
    column: ColumnNumber,
) -> Option<ColumnNumber> {
    if columns.is_empty() {
        return Some(column);
    }
    let Ok(index) = usize::try_from(u32::from(column)) else {
        return None;
    };
    columns.get(index).copied()
}

/// Check whether a single `TreeForm::Elements` kind word is absent from the open file's tree.
fn absent_kind<S>(
    program: &PreparedProgram,
    buffers: &FileBuffers<S>,
    bound: &BoundNode,
    inputs: &impl PlanInputsServicePort<S>,
    source: SourceOrdinal,
    column: ColumnNumber,
    word: CellWord,
) -> StopAnswer
where
    S: Tables,
{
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
    if inputs.tree_reader().kinds(inputs.tree()).any(|code| {
        let idx = usize::from(u16::from(code));
        idx >= kind_words.len() || kind_words.get(idx) == Some(&word)
    }) {
        StopAnswer::Proceed
    } else {
        StopAnswer::Empty
    }
}

/// Check in a single `kinds_present()` pass whether every word in `set` is absent from the tree.
fn absent_kind_set<S>(
    program: &PreparedProgram,
    buffers: &FileBuffers<S>,
    bound: &BoundNode,
    inputs: &impl PlanInputsServicePort<S>,
    source: SourceOrdinal,
    column: ColumnNumber,
    set: &SymbolSet,
) -> StopAnswer
where
    S: Tables,
{
    if set.words.is_empty() {
        return StopAnswer::Empty;
    }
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
    if inputs.tree_reader().kinds(inputs.tree()).any(|code| {
        let idx = usize::from(u16::from(code));
        kind_words
            .get(idx)
            .is_none_or(|&present| symbol_set_contains(set, present) == Presence::Present)
    }) {
        StopAnswer::Proceed
    } else {
        StopAnswer::Empty
    }
}

/// Check in a single `kinds_present()` pass whether every literal symbol in `items` is absent.
fn absent_kind_items<S>(
    program: &PreparedProgram,
    buffers: &FileBuffers<S>,
    bound: &BoundNode,
    inputs: &impl PlanInputsServicePort<S>,
    source: SourceOrdinal,
    column: ColumnNumber,
    items: &[Scalar],
) -> StopAnswer
where
    S: Tables,
{
    if items.is_empty() {
        return StopAnswer::Empty;
    }
    if !items
        .iter()
        .all(|item| matches!(item, Scalar::Value(Symbol, _)))
    {
        return StopAnswer::Proceed;
    }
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
    if inputs.tree_reader().kinds(inputs.tree()).any(|code| {
        let idx = usize::from(u16::from(code));
        kind_words.get(idx).is_none_or(|present| {
            items
                .iter()
                .any(|item| matches!(item, Scalar::Value(Symbol, word) if word == present))
        })
    }) {
        StopAnswer::Proceed
    } else {
        StopAnswer::Empty
    }
}

/// A field name is present only when this file both names its code and has an edge using it.
pub(crate) fn absent_field<S>(inputs: &impl PlanInputsServicePort<S>, word: CellWord) -> StopAnswer
where
    S: Tables,
{
    let names = match inputs.field_words() {
        FieldWords::Fixed(words) | FieldWords::File(words) => words,
    };
    if names.iter().enumerate().any(|(code, name)| {
        *name == word
            && u16::try_from(code)
                .is_ok_and(|code| !inputs.tree()[FieldCode::from(code)].is_empty())
    }) {
        StopAnswer::Proceed
    } else {
        StopAnswer::Empty
    }
}

/// Check in a single `field_words()` scan whether every word in `set` is absent from the tree.
pub(crate) fn absent_field_set<S>(
    inputs: &impl PlanInputsServicePort<S>,
    set: &SymbolSet,
) -> StopAnswer
where
    S: Tables,
{
    let names = match inputs.field_words() {
        FieldWords::Fixed(words) | FieldWords::File(words) => words,
    };
    if names.iter().enumerate().any(|(code, name)| {
        symbol_set_contains(set, *name) == Presence::Present
            && u16::try_from(code)
                .is_ok_and(|code| !inputs.tree()[FieldCode::from(code)].is_empty())
    }) {
        StopAnswer::Proceed
    } else {
        StopAnswer::Empty
    }
}

/// Check in a single `field_words()` scan whether every literal symbol in `items` is absent.
pub(crate) fn absent_field_items<S>(
    inputs: &impl PlanInputsServicePort<S>,
    items: &[Scalar],
) -> StopAnswer
where
    S: Tables,
{
    let names = match inputs.field_words() {
        FieldWords::Fixed(words) | FieldWords::File(words) => words,
    };
    if names.iter().enumerate().any(|(code, name)| {
        items
            .iter()
            .any(|item| matches!(item, Scalar::Value(Symbol, word) if word == name))
            && u16::try_from(code)
                .is_ok_and(|code| !inputs.tree()[FieldCode::from(code)].is_empty())
    }) {
        StopAnswer::Proceed
    } else {
        StopAnswer::Empty
    }
}

impl<Owner: ObservationServicePort> SetsServicePort for Owner {
    fn excludes_kinds<S>(
        &self,
        program: &PreparedProgram,
        buffers: &FileBuffers<S>,
        bound: &BoundNode,
        inputs: &impl PlanInputsServicePort<S>,
        test: &Scalar,
    ) -> StopAnswer
    where
        S: Tables,
    {
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::excludes_kinds)).into();
        let start = kit.enter(point);
        let decision = kind_decision(program, buffers, bound, inputs, test);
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
}

/// Evaluate positive kind equality, disjunction, or set membership leaves against `kinds_present()`.
fn kind_decision<S>(
    program: &PreparedProgram,
    buffers: &FileBuffers<S>,
    bound: &BoundNode,
    inputs: &impl PlanInputsServicePort<S>,
    test: &Scalar,
) -> StopAnswer
where
    S: Tables,
{
    match test {
        Scalar::And(left, right) => match kind_decision(program, buffers, bound, inputs, left) {
            StopAnswer::Empty => StopAnswer::Empty,
            StopAnswer::Proceed => kind_decision(program, buffers, bound, inputs, right),
        },
        Scalar::Or(left, right) => match kind_decision(program, buffers, bound, inputs, left) {
            StopAnswer::Proceed => StopAnswer::Proceed,
            StopAnswer::Empty => kind_decision(program, buffers, bound, inputs, right),
        },
        Scalar::Compare(Comparator::Equal, left, right) => match (left.as_ref(), right.as_ref()) {
            (Scalar::Column(source, column, Symbol), Scalar::Value(Symbol, word))
            | (Scalar::Value(Symbol, word), Scalar::Column(source, column, Symbol)) => {
                absent_kind(program, buffers, bound, inputs, *source, *column, *word)
            }
            _ => StopAnswer::Proceed,
        },
        Scalar::Member(left, items, Membership::Inside)
            if let Scalar::Column(source, column, Symbol) = left.as_ref() =>
        {
            absent_kind_items(program, buffers, bound, inputs, *source, *column, items)
        }
        Scalar::MemberSet(left, Symbol, set, Membership::Inside)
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
