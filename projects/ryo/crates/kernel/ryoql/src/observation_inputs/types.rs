//! Plain data types for observation input admission.
use crate::check::types::ObservationBindingName;
use std::collections::BTreeSet;

/// Bound observation names already admitted in the current request.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeenObservationBindings<'a>(pub BTreeSet<&'a ObservationBindingName>);
