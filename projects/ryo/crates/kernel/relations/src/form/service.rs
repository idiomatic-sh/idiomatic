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
            form { $crate::FactForm::NodeTable($crate::NodeExtent::$extent) },
            nodes [ $( $crate::TreeColumn { column: $crate::$module::$column::$node_column, node: ryo_tree::NodeColumn::$node_source } ),* ],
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
            form { $crate::FactForm::Filled {key: relation_row!(@form $module $item $column Filled ( $( $key )* )), size: $crate::RelationSize::$size} },
            nodes [],
            unique(Filled($( $key )*)),
            keys [ $( $crate::Column::$item($crate::$module::$column::$key_column) ),* ],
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
        impl ErasedColumns for $crate::$module::$item {
            const UNIQUE_ORDINAL: Option<core::num::NonZeroU32> = match relation_row!(@unique $module $item $column, $( $unique )*) {
                Some(column) => core::num::NonZeroU32::new(relation_row!(@ordinal column, $module $column; 1; []; $( $variant, )*)),
                None => None,
            };
            fn ordinal(column: Self::Column) -> ryo_table::ColumnNumber {
                ryo_table::ColumnNumber::from(relation_row!(@ordinal column, $module $column; 0; []; $( $variant, )*))
            }
            const COLUMNS: &'static [Column] = &[$(Column::$item($crate::$module::$column::$variant)),*];
        }
        impl RelationsItem for $crate::$module::$item {
            type Row = $crate::$module::$row;
            type Column = $crate::$module::$column;
            type Words = [ryo_table::CellWord; [$( ryo_table::CellKind::$kind ),*].len()];
            const CLASS: $crate::Class = $crate::Class::$class;
            const SCOPE: $crate::RowScope = $crate::RowScope::$scope;
            const NOTES: $crate::RelationNotes = $crate::RelationNotes::$notes;
            const FORM: $crate::FactForm = $( $form )*;
            const NODE_COLUMNS: &'static [$crate::TreeColumn<Self::Column>] = &[ $( $nodes )* ];
            const KEYS: &'static [$crate::Column] = &[ $( $keys )* ];

            fn relation() -> $crate::Relation {
                $crate::Relation::$item
            }

            fn kinds() -> &'static [ryo_table::CellKind] {
                &[ $( ryo_table::CellKind::$kind ),* ]
            }

            fn columns() -> &'static [Self::Column] {
                &[ $( Self::Column::$variant ),* ]
            }

            fn kind(column: Self::Column) -> ryo_table::CellKind {
                match column {
                    $( Self::Column::$variant => ryo_table::CellKind::$kind, )*
                }
            }

            fn words(row: Self::Row) -> [ryo_table::CellWord; [$( ryo_table::CellKind::$kind ),*].len()] {
                [ $( relation_row!(@word (row.$field) $kind $( $convert )?) ),* ]
            }
        }
    };
    (@ordinal $column:ident, $module:ident $ty:ident; $index:expr; [$($arms:tt)*]; $field:ident, $($rest:tt)*) => {
        relation_row!(@ordinal $column, $module $ty; $index + 1; [$($arms)* $crate::$module::$ty::$field => $index,]; $($rest)*)
    };
    (@ordinal $column:ident, $module:ident $ty:ident; $index:expr; [$($arms:tt)*];) => {
        match $column { $($arms)* }
    };
    (@unique $module:ident $item:ident $ty:ident, Filled(Unique($key:ident))) => {
        Some($crate::$module::$ty::$key)
    };
    (@unique $module:ident $item:ident $ty:ident, Own [$($field:ident => $node:ident),*]) => {
        $( if matches!(ryo_tree::NodeColumn::$node, ryo_tree::NodeColumn::Id) {
            Some($crate::$module::$ty::$field)
        } else )* { None }
    };
    (@unique $module:ident $item:ident $ty:ident, $($other:tt)*) => { None };
    (@form $module:ident $item:ident $column:ident Filled (Whole)) => {
        $crate::FilledKey::Whole
    };
    (@form $module:ident $item:ident $column:ident Filled ($shape:ident ($key:ident))) => {
        $crate::FilledKey::$shape(
            $crate::Column::$item($crate::$module::$column::$key),
        )
    };
    (@word ($value:expr) $kind:ident) => {
        $crate::cells::service::encode($crate::Value::$kind($value))
    };
    (@word ($value:expr) $kind:ident $convert:path) => {
        $crate::cells::service::encode($crate::Value::$kind($convert($value)))
    };
}

use crate::catalog::types::{
    Column, ColumnKeyness, Expansions, FactForm, NodeExtent, Relation, RowScope, TreeCoverage,
    TreeReading,
};

use super::interface::Form;
use crate::catalog::collections::relations::interface::{ErasedColumns, RelationsItem};
use crate::cells::types::Flag;
use crate::terms::service::term_symbol;
use crate::terms::types::Optionality;

/// Convert the declared dependency optionality to its stored flag.
pub(super) fn optionality_flag(optionality: Optionality) -> Flag {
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
/// Implement form lookup through the relation declarations.
macro_rules! form_service {
    ($( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )*) => {
        impl Form for crate::catalog::service::CatalogService {
            fn fact_form(&self, relation: Relation) -> FactForm {
                match relation { $($(Relation::$item => crate::$module::$item::FORM,)*)* }
            }
            fn scope_of(&self, relation: Relation) -> RowScope {
                match relation { $($(Relation::$item => crate::$module::$item::SCOPE,)*)* }
            }
            fn key_columns(&self, relation: Relation) -> &'static [Column] {
                match relation { $($(Relation::$item => crate::$module::$item::KEYS,)*)* }
            }
            fn is_key(&self, column: Column) -> ColumnKeyness {
                const UNIQUE: &[Option<core::num::NonZeroU32>] = &[$($(crate::$module::$item::UNIQUE_ORDINAL,)*)*];
                let relation = crate::Catalog::relation_of(self, column);
                let index = usize::from(crate::Catalog::number_of(self, relation));
                let Some(key) = UNIQUE.get(index).copied().flatten() else { return ColumnKeyness::Plain; };
                let ordinal = match column {
                    $($( Column::$item(typed) => crate::$module::$item::ordinal(typed), )*)*
                };
                let unique = key.get() == u32::from(ordinal) + 1;
                if unique { ColumnKeyness::Key } else { ColumnKeyness::Plain }
            }
            fn effective_extent(&self, extent: NodeExtent, expansions: Expansions) -> NodeExtent {
                match expansions { Expansions::Included => extent, Expansions::Excluded => NodeExtent::Own }
            }
            fn covers_own_tree_for(&self,relation: Relation,expansions: Expansions) -> TreeCoverage {
                match relation {
                    $($(Relation::$item => match crate::$module::$item::FORM {
                        FactForm::NodeTable(NodeExtent::Own) => TreeCoverage::OwnTree,
                        FactForm::NodeTable(NodeExtent::Embedded) if expansions == Expansions::Excluded => TreeCoverage::OwnTree,
                        FactForm::NodeTable(NodeExtent::Embedded) | FactForm::Filled { .. } => TreeCoverage::NotOwnTree,
                    },)*)*
                }
            }
            fn tree_reading(&self,relation: Relation) -> TreeReading {
                match relation {
                    Relation::SyntaxTree | Relation::SemanticSyntax => TreeReading::Nodes,
                    Relation::SyntaxChild | Relation::SemanticChild => TreeReading::Edges,
                    Relation::SourceLocation => TreeReading::Places,
                    Relation::TokenLink => TreeReading::TokenLinks,
                    _ => TreeReading::Filled,
                }
            }
        }
    };
}
each_relation!(form_service);

use super::types::ProjectionPoint;
use crate::cells::interface::EncodeRow;
use crate::cells::interface::{EncodedRows, ProjectRows, TypedBatch};
use crate::cells::types::FileId;
use crate::row_writer::interface::Rows;
use crate::row_writer::service::ReportWriter;
use crate::row_writer::types::ReportScope;
use crate::row_writer::types::{Missing, ReportText};

impl From<ProjectionPoint> for instrumentation::PointName {
    fn from(point: ProjectionPoint) -> Self {
        Self::from(<&'static str>::from(point))
    }
}

/// Project typed rows into a worker's existing staging buffers.
#[derive(Clone, Copy, Debug)]
pub struct TypedBatchProjector<E, I> {
    /// Typed row encoder for the admitted catalog.
    encoder: E,
    /// Worker measurement capability.
    instruments: I,
}
impl<E: EncodeRow, I: instrumentation::Instruments> TypedBatchProjector<E, I> {
    /// Bind a row encoder and the worker's instruments.
    pub const fn new(encoder: E, instruments: I) -> Self {
        Self {
            encoder,
            instruments,
        }
    }
}

impl<E: EncodeRow, I: instrumentation::Instruments> ProjectRows for TypedBatchProjector<E, I> {
    #[inline]
    fn project_rows(&self, batch: &mut impl TypedBatch, out: &mut impl EncodedRows) {
        self.instruments.measure(ProjectionPoint::Batch.into(), || {
            batch.drain(&mut Projection {
                encoder: &self.encoder,
                out: &mut ReportWriter::new(out, &self.instruments),
            });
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
            impl<E: EncodeRow, W: EncodedRows> Rows<crate::$module::$row> for Projection<'_, E, W> {
                #[inline]
                fn write(&mut self, row: crate::$module::$row) {
                    let words = self.encoder.encode_row::<crate::$module::$item>(row);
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

impl<C: crate::cells::interface::Cells> ProjectRows for C {
    fn project_rows(&self, batch: &mut impl TypedBatch, out: &mut impl EncodedRows) {
        batch.drain(&mut Projection { encoder: self, out });
    }
}
