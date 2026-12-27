//! Builds each admitted relation schema from its declaration.
use super::interface::FormServicePort;
use super::schema::{EncodedEntry, TypedEntry};
use super::types::ProjectionPoint;
use crate::catalog::collections::relations::interface::ErasedColumns;
use crate::catalog::types::Column;
use crate::cells::interface::CellsServicePort;
use crate::cells::interface::RelationsItem;
use crate::cells::types::Flag;
use crate::row_writer::interface::RowWriterServicePort;
use crate::terms::types::Optionality;
use instrumentation::{Instruments, PointName};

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
            nodes [ $( $crate::catalog::types::TreeColumn { column: $crate::catalog::schema::$column::$node_column, node: ryo_tree::tree_read::types::NodeColumn::$node_source } ),* ],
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
            keys [ $( $crate::catalog::types::Column::$item($crate::catalog::schema::$column::$key_column) ),* ],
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
        impl ErasedColumns for $crate::catalog::schema::$item {
            const ID: $crate::catalog::types::Relation = $crate::catalog::types::Relation::$item;
            const UNIQUE_ORDINAL: $crate::catalog::collections::relations::interface::UniqueColumnOrdinal =
                match relation_row!(@unique $module $item $column, $( $unique )*) {
                    Some(column) => match core::num::NonZeroU32::new(relation_row!(@ordinal column, $module $column; 1; []; $( $variant, )*)) {
                        Some(ordinal) => $crate::catalog::collections::relations::interface::UniqueColumnOrdinal::Ordinal(ordinal),
                        None => $crate::catalog::collections::relations::interface::UniqueColumnOrdinal::None,
                    },
                    None => $crate::catalog::collections::relations::interface::UniqueColumnOrdinal::None,
                };
        }
        impl RelationsItem for $crate::catalog::schema::$item {
            type Row = $crate::catalog::schema::$row;
            type Column = $crate::catalog::schema::$column;
            type Words = [ryo_table::table::types::CellWord; [$( ryo_table::table::types::CellKind::$kind ),*].len()];
            const CLASS: $crate::catalog::types::Class = $crate::catalog::types::Class::$class;
            const SCOPE: $crate::catalog::types::RowScope = $crate::catalog::types::RowScope::$scope;
            const NOTES: $crate::catalog::types::RelationNotes = $crate::catalog::types::RelationNotes::$notes;
            const FORM: $crate::catalog::types::FactForm = $( $form )*;
            const NODE_COLUMNS: &'static [$crate::catalog::types::TreeColumn<Self::Column>] = &[ $( $nodes )* ];
            const TYPED_COLUMNS: &'static [Self::Column] = &[ $( Self::Column::$variant ),* ];
            const COLUMNS: &'static [Column] = &[$(Column::$item($crate::catalog::schema::$column::$variant)),*];
            const KEYS: &'static [$crate::catalog::types::Column] = &[ $( $keys )* ];

            const RELATION: $crate::catalog::types::Relation = Self::ID;
            const KINDS: &'static [ryo_table::table::types::CellKind] = &[ $( ryo_table::table::types::CellKind::$kind ),* ];
        }

        impl From<$crate::catalog::schema::$column> for ryo_table::table::schema::ColumnNumber {
            fn from(column: $crate::catalog::schema::$column) -> Self {
                Self::from(relation_row!(@ordinal column, $module $column; 0; []; $( $variant, )*))
            }
        }

        impl From<$crate::catalog::schema::$column> for ryo_table::table::types::CellKind {
            fn from(column: $crate::catalog::schema::$column) -> Self {
                match column {
                    $( $crate::catalog::schema::$column::$variant => Self::$kind, )*
                }
            }
        }

        impl From<$crate::catalog::types::CatalogMembership<$crate::catalog::schema::$row>> for [ryo_table::table::types::CellWord; [$( ryo_table::table::types::CellKind::$kind ),*].len()] {
            fn from(admitted: $crate::catalog::types::CatalogMembership<$crate::catalog::schema::$row>) -> Self {
                let row = admitted.0;
                [ $( relation_row!(@word (row.$field) $kind $( $convert )?) ),* ]
            }
        }
    };
    (@ordinal $column:ident, $module:ident $ty:ident; $index:expr; [$($arms:tt)*]; $field:ident, $($rest:tt)*) => {
        relation_row!(@ordinal $column, $module $ty; $index + 1; [$($arms)* $crate::catalog::schema::$ty::$field => $index,]; $($rest)*)
    };
    (@ordinal $column:ident, $module:ident $ty:ident; $index:expr; [$($arms:tt)*];) => {
        match $column { $($arms)* }
    };
    (@unique $module:ident $item:ident $ty:ident, Filled(Unique($key:ident))) => {
        Some($crate::catalog::schema::$ty::$key)
    };
    (@unique $module:ident $item:ident $ty:ident, Own [$($field:ident => $node:ident),*]) => {
        $( if matches!(ryo_tree::tree_read::types::NodeColumn::$node, ryo_tree::tree_read::types::NodeColumn::Id) {
            Some($crate::catalog::schema::$ty::$field)
        } else )* { None }
    };
    (@unique $module:ident $item:ident $ty:ident, $($other:tt)*) => { None };
    (@form $module:ident $item:ident $column:ident Filled (Whole)) => {
        $crate::catalog::types::FilledKey::Whole
    };
    (@form $module:ident $item:ident $column:ident Filled ($shape:ident ($key:ident))) => {
        $crate::catalog::types::FilledKey::$shape(
            $crate::catalog::types::Column::$item($crate::catalog::schema::$column::$key),
        )
    };
    (@word ($value:expr) $kind:ident) => {
        ryo_table::table::types::CellWord::from($crate::cells::types::Value::$kind($value))
    };
    (@word ($value:expr) $kind:ident $convert:path) => {
        ryo_table::table::types::CellWord::from($crate::cells::types::Value::$kind($convert($value)))
    };
}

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

impl From<ProjectionPoint> for PointName {
    fn from(point: ProjectionPoint) -> Self {
        let name: &'static str = point.into();
        name.into()
    }
}

/// Project typed rows into a worker's existing staging buffers.
#[derive(Clone, Copy, Debug)]
pub(super) struct FormService<E, D, I> {
    /// Typed row encoder for the admitted catalog.
    encoder: E,
    /// Delivery of partial reports to this batch's destination.
    reports: D,
    /// Worker measurement capability.
    instruments: I,
}
impl<E: CellsServicePort, D: RowWriterServicePort, I: Instruments> FormService<E, D, I> {
    /// Bind the worker's encoder, report delivery and instruments.
    pub(super) const fn new(encoder: E, reports: D, instruments: I) -> Self {
        Self {
            encoder,
            reports,
            instruments,
        }
    }
}

/// Encode exactly one row, preserving the declared relation and fixed column count.
macro_rules! encode_entry {
    ( $( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        impl<E: CellsServicePort, D: RowWriterServicePort, I> FormService<E, D, I> {
            /// Dispatch an admitted relation without erasing its stack representation.
            fn encode<'a>(&self, entry: TypedEntry<'a>) -> EncodedEntry<'a> {
                match entry {
                    $( $(
                        TypedEntry::$item(row) => EncodedEntry::$item(self.encoder.encode_row::<crate::catalog::schema::$item>(row)),
                    )* )*
                    TypedEntry::Partial {relation, scope, report, missing} =>
                        EncodedEntry::Partial(relation, self.reports.deliver(scope, report, missing)),
                }
            }
        }
    };
}
each_relation!(encode_entry);

impl<E: CellsServicePort, D: RowWriterServicePort, I: Instruments> FormServicePort
    for FormService<E, D, I>
{
    fn project_rows<'a>(
        &self,
        batch: impl IntoIterator<Item = TypedEntry<'a>>,
    ) -> impl Iterator<Item = EncodedEntry<'a>> {
        batch.into_iter().map(move |entry| {
            self.instruments
                .measure(ProjectionPoint::Entry.into(), || self.encode(entry))
        })
    }
}
