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

    /// Preceding producers form a DAG. Cache only file facts; live made/seeded tables are checked separately.
    fn known<S>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        file: ryo_table::CellWord,
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> StopAnswer
    where
        S: Tables,
    {
        let index = crate::prepare::concepts::demands::service::plan_index(node).0;
        let bound = crate::prepare::service::bound_node(program, node);
        match buffers.as_ref().constants.get(index) {
            Some(NodeTable::Empty) => return StopAnswer::Empty,
            Some(NodeTable::Materialized(table)) => {
                return if usize::from(ryo_table::StoredRead::rows(
                    &buffers.as_ref().store.read(table.as_ref()),
                )) == 0
                {
                    StopAnswer::Empty
                } else {
                    StopAnswer::Proceed
                };
            }
            _ => {}
        }
        if bound.lifetime == StepScope::CrossFile || bound.fault.is_some() {
            return StopAnswer::Proceed;
        }
        if let Some(answer) = buffers.as_ref().known.get(index).copied().flatten() {
            return answer;
        }
        let select = condition(bound);
        let known_empty = select.is_some_and(|test| {
            excludes(test, &mut |source, column, word| {
                absent_kind(bound, inputs, source, column, word)
            }) == StopAnswer::Empty
        }) || select.is_some_and(|test| {
            crate::compare::service::file_rejection(test, file, resources).is_some()
        }) || needs(program, bound, |producer| {
            self.known(program, producer, file, buffers, inputs, resources)
        }) == StopAnswer::Empty
            || self.empty_from_facts(program, bound, select, buffers, inputs, resources)
                == StopAnswer::Empty;
        let decision = if known_empty {
            StopAnswer::Empty
        } else {
            StopAnswer::Proceed
        };
        let known = &mut buffers.as_mut().known;
        if let Some(slot) = known.get_mut(index) {
            *slot = Some(decision);
        } else {
            known.resize(index, None);
            known.push(Some(decision));
        }
        decision
    }

    /// Check whether filling a base relation or probing its indexed literal leaves proves emptiness.
    fn empty_from_facts<S>(
        &self,
        program: &PreparedProgram,
        bound: &crate::prepare::types::BoundNode,
        select: Option<&crate::compare::types::Scalar>,
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputs<S>,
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
                crate::run::service::fact(
                    buffers,
                    inputs,
                    resources,
                    crate::run::schema::FactSource {
                        program,
                        relation: *id,
                        shape,
                    },
                    |point| self.instruments.enter(point.into()),
                    |start, counts| self.instruments.leave(start, counts),
                    &std::cell::OnceCell::new(),
                )
                .is_ok_and(|reader| usize::from(ryo_table::StoredRead::rows(&reader)) == 0)
            }
            _ => select.is_some_and(|test| {
                let mut check_fact = |source, column, word| {
                    use ryo_table::TableRead as _;
                    if let Some(BoundSource::Tree { form, columns, .. }) =
                        bound.sources.get(usize::from(source))
                        && matches!(bound.producers.get(usize::from(source)), Some(Producer::Relation(id)) if !matches!(inputs.native_extent(*id), NativeExtent::Filled))
                    {
                        let physical = physical_column(columns, column);
                        if *form != TreeForm::Edges || physical != Some(3.into()) {
                            return StopAnswer::Proceed;
                        }
                        return absent_field(inputs, word);
                    }
                    let Some(Producer::Relation(id)) = bound.producers.get(usize::from(source))
                    else {
                        return StopAnswer::Proceed;
                    };
                    let Some(shape) = bound.source_shapes.get(usize::from(source)) else {
                        return StopAnswer::Proceed;
                    };
                    if crate::run::service::fact(
                        buffers,
                        inputs,
                        resources,
                        crate::run::schema::FactSource {
                            program,
                            relation: *id,
                            shape,
                        },
                        |point| self.instruments.enter(point.into()),
                        |start, counts| self.instruments.leave(start, counts),
                        &std::cell::OnceCell::new(),
                    )
                    .is_ok_and(|reader| reader.rows_of(column, word).0.is_empty())
                    {
                        StopAnswer::Empty
                    } else {
                        StopAnswer::Proceed
                    }
                };
                excludes(test, &mut check_fact) == StopAnswer::Empty
            }),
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
                match self.known(program, node, file, buffers, inputs, resources) {
                    StopAnswer::Empty => StopAnswer::Empty,
                    StopAnswer::Proceed => needs(
                        program,
                        crate::prepare::service::bound_node(program, node),
                        |producer| crate::run::service::stored_stop(buffers, producer),
                    ),
                }
            }
        };
        self.instruments.outcome(
            crate::stops::constants::STOP.into(),
            match decision {
                StopAnswer::Empty => crate::stops::constants::EMPTY,
                StopAnswer::Proceed => crate::stops::constants::PROCEED,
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
/// A semijoin needs every source, while a difference or antijoin needs its left input.
fn needs(
    program: &PreparedProgram,
    bound: &crate::prepare::types::BoundNode,
    mut decide: impl FnMut(PlanNodeId) -> StopAnswer,
) -> StopAnswer {
    let node_empty = |source: &Producer| matches!(source, Producer::Node(id) if decide(*id) == StopAnswer::Empty);
    let empty = if matches!(bound.call, OperatorCall::Select(_)) {
        bound.producers.iter().any(node_empty)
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
    let Some(BoundSource::Tree {
        form: TreeForm::Elements,
        columns,
        ..
    }) = bound.sources.get(usize::from(source))
    else {
        return StopAnswer::Proceed;
    };
    if physical_column(columns, column) != Some(1.into())
        || matches!(bound.producers.get(usize::from(source)), Some(Producer::Relation(id)) if matches!(inputs.native_extent(*id), NativeExtent::Filled))
    {
        return StopAnswer::Proceed;
    }
    if ryo_tree::tree_read::service::kinds(inputs.tree().kinds_present())
        .any(|code| inputs.kind_words().get(usize::from(u16::from(code))) == Some(&word))
    {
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
        Scalar::Column(..)
        | Scalar::Value(..)
        | Scalar::Compare(..)
        | Scalar::Not(_)
        | Scalar::Member(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..) | Scalar::Call(..) => StopAnswer::Proceed,
    }
}
