//! The types of the `signature_lookup` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use ryo_language::Integer;
use ryo_language::ParameterKind;
use ryo_language::Position;
use ryo_language::Symbol;
/// The parts of a function, each the element that holds it. The trees are those of `go/ast` nested by the bytes they span, so the
/// name, the receiver and the lists of a declaration are all under its `FuncType`, which starts at `func`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Signature {
    /// The `FieldList` of the receiver.
    pub receiver: Option<Position>,
    /// The `Ident` of the name; a function literal and a function type have none.
    pub name: Option<Position>,
    /// The `FieldList` of the type parameters.
    pub type_parameters: Option<Position>,
    /// The `FieldList` of the parameters.
    pub parameters: Option<Position>,
    /// The `FieldList` of the results.
    pub results: Option<Position>,
    /// The `BlockStmt` of the body.
    pub body: Option<Position>,
}

/// What a list of fields is, by what it belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Listing {
    /// The fields of a struct.
    Members,
    /// The methods and the type elements of an interface.
    Methods,
    /// The receiver of a method.
    Receiver,
    /// The type parameters of a function or a type.
    TypeParameters,
    /// The parameters of a function.
    Parameters,
    /// The results of a function.
    Results,
}

/// Where a list of parameters belongs: the function, or the method of an interface, that is called with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Callable {
    /// The declaration, the literal or the interface method.
    pub callable: Position,
}

/// Classification of a `FieldList` node, or absent when its parent does not list fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldListing {
    /// Field list plays this role in its parent.
    Present(Listing),
    /// Field list has no recognized parent role.
    Absent,
}

impl From<Option<Listing>> for FieldListing {
    fn from(value: Option<Listing>) -> Self {
        match value {
            Some(listing) => Self::Present(listing),
            None => Self::Absent,
        }
    }
}

impl From<FieldListing> for Option<Listing> {
    fn from(value: FieldListing) -> Self {
        match value {
            FieldListing::Present(listing) => Some(listing),
            FieldListing::Absent => None,
        }
    }
}

/// Callable node owning a receiver, parameter, or result `FieldList`, or absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OwningCallable {
    /// Owning callable node.
    Present(Callable),
    /// The field list does not belong to a callable.
    Absent,
}

impl From<Option<Callable>> for OwningCallable {
    fn from(value: Option<Callable>) -> Self {
        match value {
            Some(callable) => Self::Present(callable),
            None => Self::Absent,
        }
    }
}

impl From<OwningCallable> for Option<Callable> {
    fn from(value: OwningCallable) -> Self {
        match value {
            OwningCallable::Present(callable) => Some(callable),
            OwningCallable::Absent => None,
        }
    }
}

/// What a parameter is in Go's own words, the `refinement` of its row: `variadic`, `result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SignatureRefinement(pub &'static str);

/// A parameter, a receiver or a named result, as the `parameter` relation says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SignatureParam {
    /// How it takes its argument.
    pub kind: ParameterKind,
    /// The same in Go's own words, the `refinement` of its row.
    pub word: SignatureRefinement,
    /// The element whose span is the parameter's: its name, or its type when it has none.
    pub named: Position,
    /// The name, or the unknown value of a parameter with none.
    pub name: Symbol,
    /// Its place in its list, from zero.
    pub ordinal: Integer,
    /// The function or function literal whose parameter it is.
    pub callable: Position,
}
