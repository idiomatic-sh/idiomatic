//! Scope helpers, view extractors, and hash-consed step appending for pack expansion.

use crate::expansion::concepts::state::types::{
    ArgKeyRef, FragmentAlias, ModuleRef, OperatorSpelling, PackExpander, ProgramScope,
    RelationKeyRef, ShapeSlot, StepBinding,
};
use crate::expansion::interface::ExpansionContext;
use crate::expansion::types::{ExpandedFailure, InternedStep, StepHash};
use crate::lower::types::{PlanLoweringError, WrittenText};
use crate::partition::types::BaseUse;
use ryo_operators::{OperatorCall, ParameterName, StepNumber};
use ryo_ryoql::syntax::service::{written_literal_text, written_name_text};
use ryo_ryoql::{Attribution, ImportDeclaration, QuerySpan, QueryView};
use ryo_table::{ColumnNumber, Shape};
use ryo_tree::Presence;
use std::hash::{BuildHasher as _, Hash as _};

/// Hash one [`OperatorCall`] with `hasher`.
pub(crate) fn hash_call(hasher: &hashbrown::DefaultHashBuilder, call: &OperatorCall) -> StepHash {
    let mut state = hasher.build_hasher();
    call.hash(&mut state);
    StepHash(std::hash::Hasher::finish(&state))
}

/// Build an import alias -> module id map from a document's imports.
pub(crate) fn collect_imports(
    imports: &[ImportDeclaration],
) -> hashbrown::HashMap<FragmentAlias<'_>, ModuleRef<'_>> {
    imports
        .iter()
        .map(|import| {
            (
                FragmentAlias(written_name_text(&import.alias).into()),
                ModuleRef(written_literal_text(&import.module).into()),
            )
        })
        .collect()
}

/// Look up a local step name in `scope`.
pub(crate) fn lookup_step(
    scope: &ProgramScope<'_>,
    name: StepBinding<'_>,
) -> Result<StepNumber, PlanLoweringError> {
    scope
        .steps
        .get(&name)
        .copied()
        .ok_or_else(|| PlanLoweringError::UnknownStep(WrittenText::from(name.0.to_owned())))
}

/// Convert a zero-based [`ShapeSlot`] into a [`ColumnNumber`].
pub(crate) fn col_num(slot: ShapeSlot) -> ColumnNumber {
    ColumnNumber::from(u32::try_from(slot.0).unwrap_or(u32::MAX))
}

/// Convert a [`QueryView`] into an owned [`ParameterName`].
pub(crate) fn parameter_name(view: QueryView<'_>) -> ParameterName {
    let text: &str = view.into();
    ParameterName::from(text.to_owned())
}

/// Convert a [`QueryView`] into a borrowed [`StepBinding`].
pub(crate) fn step_binding(view: QueryView<'_>) -> StepBinding<'_> {
    StepBinding(view.into())
}

/// Convert a [`QueryView`] into a borrowed [`ArgKeyRef`].
pub(crate) fn arg_key_ref(view: QueryView<'_>) -> ArgKeyRef<'_> {
    ArgKeyRef(view.into())
}

/// Convert a [`QueryView`] into a borrowed [`OperatorSpelling`].
pub(crate) fn operator_spelling(view: QueryView<'_>) -> OperatorSpelling<'_> {
    OperatorSpelling(view.into())
}

/// Convert a [`QueryView`] into a borrowed [`RelationKeyRef`].
pub(crate) fn relation_key_ref(view: QueryView<'_>) -> RelationKeyRef<'_> {
    RelationKeyRef(view.into())
}

/// Append (or hash-cons) a step, admitting its output shape via `ExpansionContext::operator_shape`.
pub(crate) fn push_step<E>(
    expander: &mut PackExpander<'_, E>,
    call: OperatorCall,
    base_use: Option<BaseUse>,
    base_shape: Option<Shape>,
    origin: &Attribution,
    span: QuerySpan,
) -> Result<StepNumber, ExpandedFailure>
where
    E: ExpansionContext,
{
    let hash = hash_call(&expander.hasher, &call);
    if let Some(entry) = expander.numbers.find(hash.0, |candidate| {
        expander
            .steps
            .as_ref()
            .calls
            .get(usize::from(candidate.step))
            .is_some_and(|existing| *existing == call)
    }) {
        return Ok(entry.step);
    }
    let step_inputs = expander.context.operator_inputs(&call);
    let step_num = StepNumber::from(expander.steps.as_ref().calls.len());
    let admitted_shape = if let Some(explicit) = base_shape {
        explicit
    } else {
        let inner = expander.steps.as_ref();
        let input_shapes: Vec<&Shape> = step_inputs
            .0
            .iter()
            .map(|&src| {
                inner
                    .shapes
                    .get(usize::from(src))
                    .unwrap_or(&inner.empty_shape)
            })
            .collect();
        expander
            .context
            .operator_shape(&call, &input_shapes)
            .map_err(|fault| ExpandedFailure::Admission {
                step: step_num,
                origin: origin.clone(),
                span,
                fault,
            })?
    };
    let inner = expander.steps.as_mut();
    inner.calls.push(call);
    inner.shapes.push(admitted_shape);
    inner.emitted.push(Presence::Absent);
    inner.bases.push(base_use.into_iter().collect());
    inner.readers.push(Vec::new());
    for &src in &step_inputs.0 {
        if let Some(consumers) = inner.readers.get_mut(usize::from(src))
            && !consumers.contains(&step_num)
        {
            consumers.push(step_num);
        }
    }
    inner.inputs.push(step_inputs.0);
    let _entry = expander.numbers.insert_unique(
        hash.0,
        InternedStep {
            hash,
            step: step_num,
        },
        |entry| entry.hash.0,
    );
    Ok(step_num)
}
