//! Bound input names inhabit the same explicit source namespace as catalog and hosted inputs.
use super::errors::ObservationInputsError;
use super::interface::ObservationInputsServicePort;
use crate::check::types::BoundObservationInput;
use crate::check::types::NamedRelationSchema;
use crate::check::types::ObservationBindingName;
use instrumentation::Instruments;
use ryo_relations::description::types::HostedRelation;
use std::collections::BTreeSet;

/// Validates one bound observation input's column list for blank or duplicate column names.
fn validate_input_columns(input: &BoundObservationInput) -> Result<(), ObservationInputsError> {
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

/// CheckServicePort bound names and column uniqueness within the request.
#[derive(Debug)]
pub(super) struct ObservationInputsService<I> {
    /// Instruments supplied by the checker.
    instruments: I,
}
impl<I: Instruments> ObservationInputsService<I> {
    /// Bind the checker instrumentation before any query is admitted.
    #[must_use = "use the admission service to check observation bindings"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> ObservationInputsServicePort for ObservationInputsService<I> {
    fn validate_local_input<'a>(
        &self,
        seen_bindings: &mut BTreeSet<&'a ObservationBindingName>,
        named: &[NamedRelationSchema],
        hosted: &[HostedRelation],
        input: &'a BoundObservationInput,
    ) -> Result<(), ObservationInputsError> {
        let point = concat!(module_path!(), stringify!(::validate_local_input)).into();
        self.instruments.measure(point, || {
            let name = input.name.as_ref();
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
