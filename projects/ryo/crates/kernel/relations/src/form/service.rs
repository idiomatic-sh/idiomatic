//! Builds each admitted relation schema from its declaration.

/// Implement typed row access using the admitted item’s schema.
macro_rules! relation_row {
    (
        $module:ident item $item:ident, row $row:tt, column { $( #[$column_doc:meta] )* $column:ident }, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident,
        form NodeTable { extent $extent:ident ; $( $node_column:ident => $node_source:ident ),* $(,)? },
        columns $columns:tt
    ) => {
        relation_row! {
            @declared $module
            item $item, row $row, column { $( #[$column_doc] )* $column }, class $class, scope $scope, notes $notes,
            form { $crate::catalog::types::FactForm::NodeTable($crate::catalog::types::NodeExtent::$extent) },
            nodes [ $( $crate::catalog::types::TreeColumn { column: $crate::catalog::types::$column::$node_column, node: ryo_tree::tree_read::types::NodeColumn::$node_source } ),* ],
            unique($extent [$( $node_column => $node_source ),*]),
            keys [],
            columns $columns
        }
    };
    (
        $module:ident item $item:ident, row $row:tt, column { $( #[$column_doc:meta] )* $column:ident }, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident,
        form Filled ( $( $key:tt )* ), size $size:ident, keys [ $( $key_column:ident ),* $(,)? ],
        columns $columns:tt
    ) => {
        relation_row! {
            @declared $module
            item $item, row $row, column { $( #[$column_doc] )* $column }, class $class, scope $scope, notes $notes,
            form { $crate::catalog::types::FactForm::Filled {key: relation_row!(@form $module $item $column Filled ( $( $key )* )), size: $crate::catalog::types::RelationSize::$size} },
            nodes [],
            unique(Filled($( $key )*)),
            keys [ $( $crate::catalog::types::Column::$item($crate::catalog::types::$column::$key_column) ),* ],
            columns $columns
        }
    };
    (
        @declared $module:ident
        item $item:ident, row { $( #[$row_doc:meta] )* $row:ident }, column { $( #[$column_doc:meta] )* $column:ident },
        class $class:ident, scope $scope:ident, notes $notes:ident,
        form { $( $form:tt )* }, nodes [ $( $nodes:tt )* ],
        unique($( $unique:tt )*), keys [ $( $keys:tt )* ],
        columns { $( $( #[$doc:meta] )* $field:ident $variant:ident : $ty:ty => $kind:ident $( ( $convert:path ) )? ; )* }
    ) => {
        impl ErasedColumns for $crate::catalog::types::$item {
            const ID: $crate::catalog::types::Relation = $crate::catalog::types::Relation::$item;
            const UNIQUE_ORDINAL: Option<core::num::NonZeroU32> = match relation_row!(@unique $module $item $column, $( $unique )*) {
                Some(column) => core::num::NonZeroU32::new(relation_row!(@ordinal column, $module $column; 1; []; $( $variant, )*)),
                None => None,
            };
        }
        impl $crate::catalog::interface::ColumnOrdinal for $crate::catalog::types::$column {
            fn ordinal(self) -> ryo_table::table::schema::ColumnNumber {
                let column = self;
                ryo_table::table::schema::ColumnNumber::from(relation_row!(@ordinal column, $module $column; 0; []; $( $variant, )*))
            }
        }
        impl RelationsItem for $crate::catalog::types::$item {
            type Row = $crate::catalog::types::$row;
            type Column = $crate::catalog::types::$column;
            type Words = [ryo_table::table::types::CellWord; [$( ryo_table::table::types::CellKind::$kind ),*].len()];
            const CLASS: $crate::catalog::types::Class = $crate::catalog::types::Class::$class;
            const SCOPE: $crate::catalog::types::RowScope = $crate::catalog::types::RowScope::$scope;
            const NOTES: $crate::catalog::types::RelationNotes = $crate::catalog::types::RelationNotes::$notes;
            const FORM: $crate::catalog::types::FactForm = $( $form )*;
            const NODE_COLUMNS: &'static [$crate::catalog::types::TreeColumn<Self::Column>] = &[ $( $nodes )* ];
            const COLUMNS: &'static [Column] = &[$(Column::$item($crate::catalog::types::$column::$variant)),*];
            const KEYS: &'static [$crate::catalog::types::Column] = &[ $( $keys )* ];

            fn relation() -> $crate::catalog::types::Relation {
                Self::ID
            }

            fn kinds() -> &'static [ryo_table::table::types::CellKind] {
                &[ $( ryo_table::table::types::CellKind::$kind ),* ]
            }

            fn columns() -> &'static [Self::Column] {
                &[ $( Self::Column::$variant ),* ]
            }

            fn kind(column: Self::Column) -> ryo_table::table::types::CellKind {
                match column {
                    $( Self::Column::$variant => ryo_table::table::types::CellKind::$kind, )*
                }
            }

            fn words(row: Self::Row) -> [ryo_table::table::types::CellWord; [$( ryo_table::table::types::CellKind::$kind ),*].len()] {
                [ $( relation_row!(@word (row.$field) $kind $( $convert )?) ),* ]
            }
        }
    };
    (@ordinal $column:ident, $module:ident $ty:ident; $index:expr; [$($arms:tt)*]; $field:ident, $($rest:tt)*) => {
        relation_row!(@ordinal $column, $module $ty; $index + 1; [$($arms)* $crate::catalog::types::$ty::$field => $index,]; $($rest)*)
    };
    (@ordinal $column:ident, $module:ident $ty:ident; $index:expr; [$($arms:tt)*];) => {
        match $column { $($arms)* }
    };
    (@unique $module:ident $item:ident $ty:ident, Filled(Unique($key:ident))) => {
        Some($crate::catalog::types::$ty::$key)
    };
    (@unique $module:ident $item:ident $ty:ident, Own [$($field:ident => $node:ident),*]) => {
        $( if matches!(ryo_tree::tree_read::types::NodeColumn::$node, ryo_tree::tree_read::types::NodeColumn::Id) {
            Some($crate::catalog::types::$ty::$field)
        } else )* { None }
    };
    (@unique $module:ident $item:ident $ty:ident, $($other:tt)*) => { None };
    (@form $module:ident $item:ident $column:ident Filled (Whole)) => {
        $crate::catalog::types::FilledKey::Whole
    };
    (@form $module:ident $item:ident $column:ident Filled ($shape:ident ($key:ident))) => {
        $crate::catalog::types::FilledKey::$shape(
            $crate::catalog::types::Column::$item($crate::catalog::types::$column::$key),
        )
    };
    (@word ($value:expr) $kind:ident) => {
        $crate::cells::service::encode($crate::cells::types::Value::$kind($value))
    };
    (@word ($value:expr) $kind:ident $convert:path) => {
        $crate::cells::service::encode($crate::cells::types::Value::$kind($convert($value)))
    };
}

use crate::catalog::types::{Column, Relation};

use crate::catalog::collections::relations::interface::ErasedColumns;
use crate::catalog::interface::RelationsItem;
use crate::cells::types::Flag;
use crate::terms::service::term_symbol;
use crate::terms::types::Optionality;

/// Convert the declared dependency optionality to its stored flag.
fn optionality_flag(optionality: Optionality) -> Flag {
    match optionality {
        Optionality::Optional => Flag::Raised,
        Optionality::Required => Flag::Lowered,
    }
}

/// Generate implementations at their operation owner, leaving entry data independent of the catalog.
macro_rules! implement_rows {
    ($( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )*) => {
        $($( $crate::$module!(relation_row, $module); )*)*
    };
}
each_relation!(implement_rows);
use super::interface::{EncodedRows, ProjectRows, TypedBatch};
use super::types::ProjectionPoint;
use crate::cells::interface::EncodeRow;
use crate::cells::types::FileId;
use crate::row_writer::interface::{ReportDelivery, Rows};
use crate::row_writer::types::ReportScope;
use crate::row_writer::types::{Missing, ReportText};

impl From<ProjectionPoint> for instrumentation::PointName {
    fn from(point: ProjectionPoint) -> Self {
        Self::from(<&'static str>::from(point))
    }
}

/// Project typed rows into a worker's existing staging buffers.
#[derive(Clone, Copy, Debug)]
pub struct FormService<E, D, I> {
    /// Typed row encoder for the admitted catalog.
    encoder: E,
    /// Delivery of partial reports to this batch's destination.
    reports: D,
    /// Worker measurement capability.
    instruments: I,
}
impl<E: EncodeRow, D: ReportDelivery, I: instrumentation::Instruments> FormService<E, D, I> {
    /// Bind the worker's encoder, report delivery and instruments.
    pub const fn new(encoder: E, reports: D, instruments: I) -> Self {
        Self {
            encoder,
            reports,
            instruments,
        }
    }
}

impl<E: EncodeRow, D: ReportDelivery, I: instrumentation::Instruments> ProjectRows
    for FormService<E, D, I>
{
    #[inline]
    fn project_rows(&self, batch: &mut impl TypedBatch, out: &mut impl EncodedRows) {
        self.instruments.measure(ProjectionPoint::Batch.into(), || {
            let sink = Projection {
                encoder: &self.encoder,
                out,
            };
            batch.drain(&mut Reporting::with(&self.reports, sink));
        });
    }
}

/// Borrow the worker's encoder and the destination for a single batch.
struct Projection<'a, E, W> {
    /// The selected encoder.
    encoder: &'a E,
    /// The existing staging buffers.
    out: &'a mut W,
}

/// Route rows and partial reports without a dynamic dispatch per field.
macro_rules! project_items {
    ( $( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl<E: EncodeRow, W: EncodedRows> Rows<crate::catalog::types::$row> for Projection<'_, E, W> {
                #[inline]
                fn write(&mut self, row: crate::catalog::types::$row) {
                    let words = self.encoder.encode_row::<crate::catalog::types::$item>(row);
                    self.out.words(Relation::$item, words.as_ref());
                }
                fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
                    self.out.report(Relation::$item, ReportScope::Project, report, missing);
                }
                fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
                    self.out.report(Relation::$item, ReportScope::File(file), report, missing);
                }
            }
        )* )*
    };
}
each_relation!(project_items);

/// Couple the partial-report service to this batch's typed sink.
struct Reporting<'a, D, W> {
    /// The worker's selected delivery service.
    reports: &'a D,
    /// The row encoder and destination for this drain.
    sink: W,
}

impl<'a, D, W> Reporting<'a, D, W> {
    /// Borrow the configured report service for the lifetime of this drain.
    pub(crate) const fn with(reports: &'a D, sink: W) -> Self {
        Self { reports, sink }
    }
}

impl<R, D: ReportDelivery, W: Rows<R>> Rows<R> for Reporting<'_, D, W> {
    #[inline]
    fn write(&mut self, row: R) {
        self.sink.write(row);
    }

    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        self.reports
            .deliver::<R>(&mut self.sink, ReportScope::Project, report, missing);
    }

    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        self.reports
            .deliver::<R>(&mut self.sink, ReportScope::File(file), report, missing);
    }
}
