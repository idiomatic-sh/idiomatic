//! Bound input names inhabit the same explicit source namespace as catalog and hosted inputs.
use super::errors::ObservationInputsError;
use crate::check::types::{BoundObservationInput, NamedRelationSchema};
use ryo_relations::{Catalog, HostedRelation, RelationLookup};
use std::collections::BTreeSet;

/// No external declaration can silently replace a catalog/host source during resolution.
pub(crate) fn validate_inputs(
    catalog: &impl Catalog,
    named: &[NamedRelationSchema],
    hosted: &[HostedRelation],
    inputs: &[BoundObservationInput],
) -> Result<(), ObservationInputsError> {
    let mut seen_bindings = BTreeSet::new();
    for input in inputs {
        let name = crate::program::service::spelling(&input.name);
        if name.trim().is_empty() {
            return Err(ObservationInputsError::BlankName);
        }
        if !seen_bindings.insert(name)
            || matches!(
                catalog.relation_named(name.into()),
                RelationLookup::Found(_)
            )
            || named.iter().any(|schema| schema.name.as_ref() == name)
            || hosted.iter().any(|host| host.name.as_ref() == name)
        {
            return Err(ObservationInputsError::SourceCollision {
                name: input.name.clone(),
            });
        }
        let mut columns = BTreeSet::new();
        for column in &input.columns {
            if column.name.as_ref().trim().is_empty() || !columns.insert(&column.name) {
                return Err(ObservationInputsError::Column {
                    input: input.name.clone(),
                    column: column.name.clone(),
                });
            }
        }
    }
    Ok(())
}
