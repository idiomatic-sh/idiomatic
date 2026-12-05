//! Refusals from table operations.

use super::shape::value::Shape;
use super::types::{CellWord, ColumnName, Count};
use core::fmt;

/// Why a table call refuses; every other call never fails. `Display` prints build 139's text, named per variant; the
/// execute attaches the relation to fill faults before discarding the fill (packet.rs:236,239).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TableError {
    /// The shape has no column of that name (`Shape::column_number`): `no column {name} in {names:?}`.
    NoSuchColumn {
        /// The name asked.
        name: ColumnName,
        /// The ordered names needed to display the refusal.
        shape: Shape,
    },
    /// A fill with rows wrote a different number of columns than its shape has (`filled`): `invalid column count`.
    WrongColumnCount {
        /// The columns filled.
        filled: Count,
        /// The shape's columns.
        shape: Count,
    },
    /// A fill's columns differ in length (`filled`): `unequal column lengths`.
    UnequalColumnLengths,
    /// Providers disagree before the prepared-step check; format both ordered name and kind lists.
    ProviderShapesDiffer {
        /// The first provider declaration, including an empty piece.
        existing: Shape,
        /// The conflicting declaration.
        incoming: Shape,
    },
    /// A source absent symbol requires the destination reserved absent id: `missing public null symbol`.
    MissingPublicNull,
    /// The accumulated shape differs from the step's (`population`): `frontier schema differs from its prepared step`.
    ShapesDiffer,
    /// A population overflows checked usize addition (`population`): `closed population exceeds address
    /// space`.
    TooManyRows,
    /// A carried File cell names no file of the run (`CarryNumbers::file`): `unbound file on handoff`.
    UnboundFile {
        /// The cell.
        file: CellWord,
    },
    /// A carried Node cell does not fit a position (`pack`): `unbound node origin on file handoff`.
    UnboundNode {
        /// The cell.
        node: CellWord,
    },
    /// A carried Symbol cell names no word of the run (`pack`, `CarryNumbers::word`): `unbound symbol on handoff`.
    UnboundWord {
        /// The cell.
        word: CellWord,
    },
}

impl TableError {
    /// Formats a shape's column names as the engine's ordered string list.
    fn names(shape: &Shape, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_list()
            .entries(shape.columns().iter().map(|column| column.name.as_ref()))
            .finish()
    }

    /// Writes the spellings used by the provider schema diagnostic.
    fn schema(shape: &Shape, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        use super::types::CellKind;
        Self::names(shape, output)?;
        output.write_str(" [")?;
        for (ordinal, column) in shape.columns().iter().enumerate() {
            if ordinal != 0 {
                output.write_str(", ")?;
            }
            output.write_str(match column.kind {
                CellKind::Node => "Node",
                CellKind::Symbol => "Sym",
                CellKind::File => "File",
                CellKind::Span => "Span",
                CellKind::Number => "Num",
                CellKind::Flag => "Flag",
            })?;
        }
        output.write_str("]")
    }
}

impl fmt::Display for TableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuchColumn { name, shape } => {
                write!(f, "no column {} in ", name.as_ref())?;
                Self::names(shape, f)
            }
            Self::WrongColumnCount { .. } => f.write_str("invalid column count"),
            Self::UnequalColumnLengths => f.write_str("unequal column lengths"),
            Self::MissingPublicNull => f.write_str("missing public null symbol"),
            Self::ProviderShapesDiffer { existing, incoming } => {
                f.write_str("file frontier schema differs between providers: existing ")?;
                Self::schema(existing, f)?;
                f.write_str(", incoming ")?;
                Self::schema(incoming, f)
            }
            Self::ShapesDiffer => f.write_str("frontier schema differs from its prepared step"),
            Self::TooManyRows => f.write_str("closed population exceeds address space"),
            Self::UnboundFile { .. } => f.write_str("unbound file on handoff"),
            Self::UnboundNode { .. } => f.write_str("unbound node origin on file handoff"),
            Self::UnboundWord { .. } => f.write_str("unbound symbol on handoff"),
        }
    }
}

impl core::error::Error for TableError {}
