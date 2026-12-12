//! Bound input names inhabit the same explicit source namespace as catalog and hosted inputs.
use super::errors::ObservationInputsError;
use crate::check::types::{BoundObservationInput, ObservationBindingName};
use instrumentation::Instruments;
use ryo_relations::HostedRelation;
use std::collections::BTreeSet;

/// Validates one bound observation input's column list for blank or duplicate column names.
pub(crate) fn validate_input_columns(
    input: &BoundObservationInput,
) -> Result<(), ObservationInputsError> {
    let mut columns = BTreeSet::new();
    for column in &input.columns {
        if column.name.as_ref().trim().is_empty() || !columns.insert(&column.name) {
            return Err(ObservationInputsError::Column {
                input: input.name.clone(),
                column: column.name.clone(),
            });
        }
    }
    Ok(())
}

/// Check bound names and column uniqueness within the request.
#[derive(Debug)]
pub(crate) struct LocalInputs<'i, I> {
    /// Instruments supplied by the checker.
    instruments: &'i I,
}
impl<'i, I: Instruments> LocalInputs<'i, I> {
    /// Bind the checker instrumentation before any query is admitted.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
    /// Validates non-catalog collisions and column uniqueness for one observation input.
    pub(crate) fn validate_local_input<'a>(
        &self,
        seen_bindings: &mut BTreeSet<&'a ObservationBindingName>,
        named: &[crate::check::types::NamedRelationSchema],
        hosted: &[HostedRelation],
        input: &'a BoundObservationInput,
    ) -> Result<(), ObservationInputsError> {
        let point = concat!(module_path!(), stringify!(::validate_local_input)).into();
        self.instruments.measure(point, || {
            let name = crate::program::service::spelling(&input.name);
            if name.trim().is_empty() {
                return Err(ObservationInputsError::BlankName);
            }
            if !seen_bindings.insert(&input.name)
                || named.iter().any(|schema| schema.name.as_ref() == name)
                || hosted.iter().any(|host| host.name.as_ref() == name)
            {
                return Err(ObservationInputsError::SourceCollision {
                    name: input.name.clone(),
                });
            }
            validate_input_columns(input)
        })
    }
}
