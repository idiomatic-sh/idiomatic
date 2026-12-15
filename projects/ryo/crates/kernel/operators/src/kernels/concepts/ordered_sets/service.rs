//! Execute ordered-pair and set-algebra kernels over already-opened input readers.
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use crate::kernels::concepts::recipe::types::{BoundOperation, StepRecipe};
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::interface::AntijoinKernelServicePort as _;
use crate::operator_catalog::collections::operators::interface::UnionKernelServicePort as _;
use crate::operator_catalog::concepts::columns::schema::ShapedInput;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::operator_catalog::types::AsOfArguments;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::operator_catalog::types::OrderedMatchArguments;
use crate::prepare::types::BoundNode;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::writers::interface::WritersServicePort as _;
use crate::run::concepts::writers::service::{lazy_writer, writer};
use crate::run::service::{publish, publish_optional};
use instrumentation::Instruments as _;
use operators::interface::{
    AsOfKernelServicePort as _, DifferenceKernelServicePort as _,
    IntersectionKernelServicePort as _, OrderedMatchKernelServicePort as _,
    RowsKernelServicePort as _,
};
use ryo_table::{
    table_read::interface::TableReadServicePort as TableRead,
    table_write::interface::TableWriteServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};

impl<Owner: ObservationServicePort> OrderedSetsServicePort for Owner {
    /// Execute `AsOf` or `OrderedMatch` over paired frame-slot readers sharing lifetime `'a`.
    fn run_paired<'a, D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        R: Resources,
    {
        match &node.call {
            Call::AsOf(args) => self.as_of(run, node, args, left, right),
            Call::OrderedMatch(args) => self.ordered_match(run, node, args, left, right),
            Call::Base(_)
            | Call::Rows(_)
            | Call::Select(_)
            | Call::Antijoin(_)
            | Call::Union(_)
            | Call::Intersection(_)
            | Call::Difference(_)
            | Call::SubtreeClass(_)
            | Call::OrderedDfs(_)
            | Call::Worklist(_)
            | Call::Axis(_)
            | Call::Capture(_)
            | Call::Closure(_)
            | Call::Cycles(_)
            | Call::Extend(_)
            | Call::FitsRendered(_)
            | Call::Follow(_)
            | Call::GroupCount(_)
            | Call::GroupDigest(_)
            | Call::GroupMax(_)
            | Call::GroupMin(_)
            | Call::GroupOrdinal(_)
            | Call::Order(_)
            | Call::Prefixes(_)
            | Call::Project(_)
            | Call::Rank(_)
            | Call::RenderSyntax(_)
            | Call::Replace(_)
            | Call::SourceMatches(_)
            | Call::SpanBetween(_)
            | Call::SpanBounds(_)
            | Call::Words(_) => Err(OperatorFault::WrongOperation),
        }
    }

    /// Pair rows at their nearest eligible positions.
    fn as_of<'a, D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        arguments: &AsOfArguments,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
    {
        self.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::as_of)).into(),
            || {
                let [left_shape, right_shape] = node.source_shapes.as_slice() else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                let result = {
                    let mut out = lazy_writer(run.buffers, run.node, 0.into())?;
                    let outcome = self.write_as_of(
                        arguments,
                        ShapedInput {
                            rows: left,
                            shape: left_shape,
                        },
                        ShapedInput {
                            rows: right,
                            shape: right_shape,
                        },
                        run.excluded,
                        &mut out,
                    );
                    self.finish_lazy(out, outcome)?
                };
                publish_optional(run, result);
                Ok(())
            },
        )
    }

    /// Publish consumed pairs of ordered input rows.
    fn ordered_match<'a, D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        arguments: &OrderedMatchArguments,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        R: Resources,
    {
        let [left_shape, right_shape] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::ShapeMismatch);
        };
        let result = {
            let mut out = lazy_writer(run.buffers, run.node, 0.into())?;
            let outcome = self.write_ordered_match(
                arguments,
                ShapedInput {
                    rows: left,
                    shape: left_shape,
                },
                ShapedInput {
                    rows: right,
                    shape: right_shape,
                },
                run.resources.symbols(),
                &mut out,
            );
            self.finish_lazy(out, outcome)?
        };
        publish_optional(run, result);
        Ok(())
    }

    /// Write the rows encoded in the shared literal recipe.
    fn rows<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        step: &StepRecipe,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
    {
        let result = {
            let BoundOperation::Rows(rows) = &step.data else {
                return Err(OperatorFault::Unbound);
            };
            let mut out = writer(run.buffers, run.node, rows.len().into())?;
            self.write_rows(rows, &mut out);
            out.finish()
        };
        publish(run, result);
        Ok(())
    }

    /// Test left rows for whole-row membership on the right.
    fn membership<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        step: &StepRecipe,
        left: &S::Reader<'_>,
        right: &S::Reader<'_>,
        expected: ryo_table::table::types::RowHit,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
    {
        let BoundOperation::Columns(order) = &step.data else {
            return Err(OperatorFault::Unbound);
        };
        let result = {
            let mut out = lazy_writer(run.buffers, run.node, 0.into())?;
            let outcome = match expected {
                ryo_table::table::types::RowHit::Miss => {
                    self.difference(left, right, order, &mut out)
                }
                ryo_table::table::types::RowHit::Hit => {
                    self.intersection(left, right, order, &mut out)
                }
            };
            self.finish_lazy(out, outcome)?
        };
        publish_optional(run, result);
        Ok(())
    }

    /// Combine two or more non-empty inputs with aligned column names in a single deduplicating pass.
    fn union_many<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        step: &StepRecipe,
        sources: &[operators::union::types::UnionSource<S::Reader<'_>>],
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
    {
        let BoundOperation::Columns(columns) = &step.data else {
            return Err(OperatorFault::Unbound);
        };
        let width = ryo_table::table::types::Count::from(node.shape.as_ref().len());
        let borrowed: Vec<operators::union::types::UnionSource<&S::Reader<'_>>> = sources
            .iter()
            .map(|source| operators::union::types::UnionSource {
                input: source.input,
                reader: &source.reader,
            })
            .collect();
        let state = &mut run.buffers.scratch;
        let &slot = state.prepared.get(&run.node).ok_or(OperatorFault::NotRun)?;
        let Some(prepared) = state.prepared_shapes.get(slot.0) else {
            return Err(OperatorFault::NotRun);
        };
        let result = self.append_union(
            &mut run.buffers.store,
            prepared,
            width,
            &borrowed,
            columns,
            &mut state.numbers,
        )?;
        publish(run, result);
        Ok(())
    }
    /// Finish an antijoin once both left and right readers are available.
    fn finish_antijoin<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        arguments: &AntijoinArguments,
        left: &impl TableRead,
        right: &impl TableRead,
        right_table: Option<&S::Table>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        P: crate::run::interface::PlanInputs<S>,
    {
        use crate::kernels::concepts::band::schema::PairPhase;
        use crate::operands::types::FileDomain;
        use crate::operator_catalog::collections::operators::antijoin::types::AntijoinContext;
        let [left_shape, right_shape] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::MissingInput);
        };
        let (file_domain, phase) = match run.inputs.phase() {
            crate::run::types::RunPhase::File(_) => {
                if node.profile.file_domain == FileDomain::SingleFileClean {
                    (FileDomain::SingleFileClean, PairPhase::SingleFileClean)
                } else {
                    (FileDomain::General, PairPhase::SingleFile)
                }
            }
            crate::run::types::RunPhase::AfterLastFile(_) => {
                (FileDomain::General, PairPhase::CrossFile)
            }
        };
        if arguments.left_on.len() != arguments.right_on.len() {
            return Err(OperatorFault::ShapeMismatch);
        }
        let right_reaches: Vec<ryo_table::table::types::KeyReach> = if phase == PairPhase::CrossFile
            && let Some(tbl) = right_table
            && let Ok(ords) = crate::operator_catalog::concepts::columns::service::ordinals(
                right_shape,
                &arguments.right_on,
            ) {
            let store = &run.buffers.store;
            ords.into_iter().map(|col| store.reach(tbl, col)).collect()
        } else {
            Vec::new()
        };
        let mut out = lazy_writer(run.buffers, run.node, 0.into())?;
        let answer = self.antijoin_with_context(
            arguments,
            left,
            right,
            operators::antijoin::types::AntijoinShapes {
                left: left_shape,
                right: right_shape,
            },
            AntijoinContext {
                file_domain,
                phase,
                right_reaches: &right_reaches,
            },
            &mut out,
        );
        let result = self.finish_lazy(out, answer)?;
        publish_optional(run, result);
        Ok(())
    }
}
