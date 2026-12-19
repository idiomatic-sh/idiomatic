//! The types of the `binding` concept: plain data, public fields and derives.
use crate::query_syntax::types::ArgumentValue;
use crate::query_tokens::types::{QuerySourceId, QueryTraceSite};
use std::collections::BTreeMap;

/// The name a fragment input or parameter is bound under.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FragmentBindingKey(pub Box<str>);

/// Substitutions for a fragment's relation and scalar inputs.
#[derive(Clone, Debug, Default)]
pub struct Bindings(pub BTreeMap<FragmentBindingKey, ArgumentValue>);

/// The two binding sets of one call: the relation inputs and the scalar parameters.
#[derive(Clone, Debug, Default)]
pub struct BoundArguments {
    /// The relation inputs.
    pub inputs: Bindings,
    /// The scalar parameters.
    pub parameters: Bindings,
}

/// Whether an argument has the type its parameter declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScalarMatch {
    /// The argument is of the declared type.
    Matches,
    /// The argument is of another type, or the declared type is unknown.
    Differs,
}

/// Borrowed spelling while validating one call's supplied argument list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SuppliedName<'a>(pub &'a str);

/// Document and import chain at an invocation.
#[derive(Clone, Copy, Debug)]
pub struct CallSite<'a> {
    /// Module containing the declaration or expression.
    pub source: &'a QuerySourceId,
    /// Import and call sites leading to this source.
    pub trace: &'a [QueryTraceSite],
}
