//! Refusals from table operations.

use super::schema::Shape;
use super::types::{CellKind, CellWord, ColumnName, Count, ShapeColumn};
use core::fmt::{self, Debug, Formatter, Result as FmtResult};

/// Refusals shared by table operations and worker handover. `Display` prints build 139's text, named per variant; the
/// execute attaches the relation to fill faults before discarding the fill (packet.rs:236,239).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TableError {
    /// The shape has no column of that name ([`crate::table::interface::TableServicePort::column_number`]): `no column {name} in {names:?}`.
    #[error(fmt = TableError::format_no_such_column)]
    NoSuchColumn {
        /// The name asked.
        name: ColumnName,
        /// The ordered names needed to display the refusal.
        shape: Shape,
    },
    /// A fill with rows wrote a different number of columns than its shape has (`filled`): `invalid column count`.
    #[error("invalid column count")]
    WrongColumnCount {
        /// The columns filled.
        filled: Count,
        /// The shape's columns.
        shape: Count,
    },
    /// A fill's columns differ in length (`filled`): `unequal column lengths`.
    #[error("unequal column lengths")]
    UnequalColumnLengths,
    /// Providers disagree before the prepared-step check; format both ordered name and kind lists.
    #[error(fmt = TableError::format_differing_schemas)]
    ProviderShapesDiffer {
        /// The first provider declaration, including an empty piece.
        existing: Shape,
        /// The conflicting declaration.
        incoming: Shape,
    },
    /// A source absent symbol requires the destination reserved absent id: `missing public null symbol`.
    #[error("missing public null symbol")]
    MissingPublicNull,
    /// The accumulated shape differs from the step's (`population`): `frontier schema differs from its prepared step`.
    #[error("frontier schema differs from its prepared step")]
    ShapesDiffer,
    /// A population overflows checked usize addition (`population`): `closed population exceeds address
    /// space`.
    #[error("closed population exceeds address space")]
    TooManyRows,
    /// A carried File cell names no file in the worker transfer's source: `unbound file on handoff`.
    #[error("unbound file on handoff")]
    UnboundFile {
        /// The cell.
        file: CellWord,
    },
    /// A carried Node cell does not fit a source position during worker transfer: `unbound node origin on file handoff`.
    #[error("unbound node origin on file handoff")]
    UnboundNode {
        /// The cell.
        node: CellWord,
    },
    /// A carried Symbol cell names no word in the worker transfer's source: `unbound symbol on handoff`.
    #[error("unbound symbol on handoff")]
    UnboundWord {
        /// The cell.
        word: CellWord,
    },
}

impl TableError {
    /// Format absent columns using the caller's formatting flags.
    fn format_no_such_column(
        name: &ColumnName,
        shape: &Shape,
        output: &mut Formatter<'_>,
    ) -> FmtResult {
        write!(output, "no column {} in ", name.as_ref())?;
        Self::format_names(shape, output)
    }

    /// Retain each provider's schema and the caller's formatting flags.
    fn format_differing_schemas(
        existing: &Shape,
        incoming: &Shape,
        output: &mut Formatter<'_>,
    ) -> FmtResult {
        write!(
            output,
            "file frontier schema differs between providers: existing "
        )?;
        Self::format_schema(existing, output)?;
        write!(output, ", incoming ")?;
        Self::format_schema(incoming, output)
    }

    /// Write the ordered column names using the caller's debug-list formatting.
    fn format_names(shape: &Shape, output: &mut Formatter<'_>) -> FmtResult {
        let columns: &[ShapeColumn] = shape.as_ref();
        output
            .debug_list()
            .entries(columns.iter().map(|column| column.name.as_ref()))
            .finish()
    }

    /// Writes the spellings used by the provider schema diagnostic.
    fn format_schema(shape: &Shape, output: &mut Formatter<'_>) -> FmtResult {
        let columns: &[ShapeColumn] = shape.as_ref();
        Self::format_names(shape, output)?;
        write!(output, " ")?;
        output
            .debug_list()
            .entries(columns.iter().map(|column| {
                fmt::from_fn(move |formatter| match column.kind {
                    CellKind::Symbol => write!(formatter, "Sym"),
                    CellKind::Number => write!(formatter, "Num"),
                    CellKind::Node | CellKind::File | CellKind::Span | CellKind::Flag => {
                        Debug::fmt(&column.kind, formatter)
                    }
                })
            }))
            .finish()
    }
}
