//! The types of the `syntax` concept: plain data, public fields and derives, with no constructor
//! and no inherent impl. The operations of the language and the arguments they take are enums;
//! their outside text is in `constants.rs`.
use ryo_operators::operator_catalog::types::OperatorName;

/// What an argument of a call is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArgumentRole {
    /// It names a relation or a step the call reads.
    Input,
    /// It is anything else the call takes.
    Other,
}

/// The arguments a call can name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArgumentSlot {
    /// `Syntax` node whose text is requested.
    Node,
    /// Embedding role for rendered syntax.
    Context,
    /// Maximum physical display columns.
    MaxLine,
    /// Physical tab stop width.
    TabWidth,
    /// Ordered rendered text columns for a physical width check.
    Texts,
    /// Literal separators around and between the rendered columns.
    Literals,
    /// Root entity column.
    Root,
    /// Outgoing-edge order column.
    Order,
    /// Edge identity column.
    Edge,
    /// A root's starting state column.
    State,
    /// The state column an edge's source must hold.
    Before,
    /// The state column an edge joins into its destination.
    After,
    /// The lattice input.
    Lattice,
    /// The lower state column of a lattice row.
    Lower,
    /// The upper state column of a lattice row.
    Upper,
    /// Span supplying the start.
    Start,
    /// Span supplying the end.
    End,
    /// Physical source span to search.
    Span,
    /// Output name for the span's zero-based start byte.
    StartOutput,
    /// Output name for the span's exclusive end byte.
    EndOutput,
    /// Constant replacement text.
    Replacement,
    /// Left numeric ordering column.
    LeftOrder,
    /// Right numeric ordering column.
    RightOrder,
    /// Which right rows an `as-of` pairs: `before`, `at-or-before`, `after` or `at-or-after`.
    Bound,
    /// `from`.
    From,
    /// `columns`.
    Columns,
    /// `values`.
    Values,
    /// `left`.
    Left,
    /// `right`.
    Right,
    /// `left-on`.
    LeftOn,
    /// `right-on`.
    RightOn,
    /// `output`.
    Output,
    /// `keys`.
    Keys,
    /// `distinct`.
    Distinct,
    /// `count`.
    Count,
    /// `digest`.
    Digest,
    /// `path`.
    Path,
    /// `pattern`.
    Pattern,
    /// `captures`.
    Captures,
    /// `text`.
    Text,
    /// `word`.
    Word,
    /// `relation`.
    Relation,
    /// `direction`.
    Direction,
    /// `domain`.
    Domain,
    /// `edges`.
    Edges,
    /// `source`.
    Source,
    /// `destination`.
    Destination,
    /// `column`.
    Column,
    /// `sets`.
    Sets,
    /// The text a `prefixes` cuts at.
    Separator,
    /// The comparisons an `order` sorts by.
    By,
    /// The number column an `order` sorts the rows of a group on first.
    Position,
    /// The output column of an `order`'s rank.
    Rank,
    /// The node labels of a `subtree-class`.
    Labels,
    /// The leaf labels of a `subtree-class`.
    Leaves,
    /// The label columns of a node.
    Label,
    /// The label columns of a leaf.
    LeafLabel,
    /// The edge columns that tell a step from a node to a child.
    Step,
    /// The node column of the labels and the leaves.
    Id,
    /// The parent column of an edge.
    Parent,
    /// The child column of an edge.
    Child,
}

/// What the language says about one operation: the arguments that name an input, in the order
/// the engine reads its inputs, and the other arguments it cannot be written without.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OperationShape {
    /// The operation.
    pub operator: OperatorName,
    /// The arguments that name an input.
    pub inputs: &'static [ArgumentSlot],
    /// The other required arguments.
    pub required: &'static [ArgumentSlot],
}

/// Distinct operators used by a program in first-use order.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OperatorsUsed(pub Vec<OperatorName>);

impl core::ops::Deref for OperatorsUsed {
    type Target = Vec<OperatorName>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for OperatorsUsed {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<OperatorName>> for OperatorsUsed {
    fn from(value: Vec<OperatorName>) -> Self {
        Self(value)
    }
}

impl From<OperatorsUsed> for Vec<OperatorName> {
    fn from(value: OperatorsUsed) -> Self {
        value.0
    }
}

impl AsRef<[OperatorName]> for OperatorsUsed {
    fn as_ref(&self) -> &[OperatorName] {
        &self.0
    }
}

impl PartialEq<Vec<OperatorName>> for OperatorsUsed {
    fn eq(&self, other: &Vec<OperatorName>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[OperatorName; N]> for OperatorsUsed {
    fn eq(&self, other: &[OperatorName; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for OperatorsUsed {
    type Item = OperatorName;
    type IntoIter = std::vec::IntoIter<OperatorName>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a OperatorsUsed {
    type Item = &'a OperatorName;
    type IntoIter = std::slice::Iter<'a, OperatorName>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut OperatorsUsed {
    type Item = &'a mut OperatorName;
    type IntoIter = std::slice::IterMut<'a, OperatorName>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<OperatorName> for OperatorsUsed {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = OperatorName>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<OperatorName> for OperatorsUsed {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = OperatorName>,
    {
        self.0.extend(iter);
    }
}
