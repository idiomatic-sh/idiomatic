//! Retained data for the lazy basic expression-type reader.
use std::ops::Deref;
use std::ops::DerefMut;
#[derive(Clone, Debug, PartialEq, Eq)]
/// One expression's basic inferred type, with union members in deterministic traversal order.
pub(crate) enum Resolution {
    /// A single known basic Python type.
    Atom(BasicType),
    /// More than one known type after simple subtype reduction.
    Union(Vec<BasicType>),
    /// The expression's type is not determined by its syntax alone.
    Unknown,
    /// The supported operation has incompatible known operand types.
    TypeError,
}

/// Closed basic types supplied by the Python expression classifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BasicType {
    /// The `boolean` classification.
    Boolean,
    /// The `integer` classification.
    Integer,
    /// The `float` classification.
    Float,
    /// The `complex` classification.
    Complex,
    /// The `string` classification.
    String,
    /// The `bytes` classification.
    Bytes,
    /// The `list` classification.
    List,
    /// The `tuple` classification.
    Tuple,
    /// The `set` classification.
    Set,
    /// The `dict` classification.
    Dict,
    /// The `generator` classification.
    Generator,
    /// The `null` classification.
    Null,
    /// The `ellipsis` classification.
    Ellipsis,
    /// The `unknown` classification.
    Unrecognized,
}

/// Whether one known type is included in another under Python numeric coercion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypeInclusion {
    /// The first type is included in the second under Python numeric coercion.
    Included,
    /// The first type is not included in the second.
    Separate,
}

/// Operations selected for one worker.
pub(super) struct ExpressionTypesInputs<N, Voc> {
    /// Selected spelling.
    pub(super) spelling: Voc,
    /// Selected nodes.
    pub(super) nodes: N,
}

/// Reusable per-node table of inferred basic expression types.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TypeResolutions(pub Vec<Resolution>);

impl Deref for TypeResolutions {
    type Target = Vec<Resolution>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for TypeResolutions {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
