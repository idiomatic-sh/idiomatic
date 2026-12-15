//! Static catalog access.
use super::interface::{CatalogServicePort, RelationsItem};
use super::types::{CatalogField, LookupPoint, NameSpelling, RelationShape, SourceLookup};
use crate::catalog::collections::relations;
use crate::catalog::collections::relations::interface::ErasedColumns as _;
use crate::catalog::types::{
    CatalogMembership, Column, ColumnKeyness, ColumnLookup, Expansions, FactForm, Folder, NameRef,
    NodeExtent, Relation, RelationLookup, RowScope, TreeCoverage, TreeReading,
};
use crate::cells::interface::CellsServicePort;
use crate::description::interface::DescriptionServicePort;
use crate::description::types::HostKind;
use crate::form::interface::FormServicePort;
use crate::row_writer::interface::RowWriterServicePort;
use crate::terms::interface::TermsServicePort;
use core::fmt::{Display, Formatter, Result as FmtResult};
use instrumentation::{Instruments, PointName};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, Count};
use std::path::Path;

/// Give each catalog variant one static descriptor position shared by its ordinal and name.
macro_rules! ordinals {
    (($($entry:tt)*) $index:expr; $first:ident $module:ident, $($rest:tt)*) => {
        ordinals!(($($entry)* ($first $module $index)) ($index + 1); $($rest)*);
    };
    (($(($item:ident $module:ident $ordinal:expr))*) $length:expr;) => {
        fn number_of(&self, relation: Relation) -> Count {
            Count::from(match relation { $(Relation::$item => $ordinal,)* })
        }
        fn name(&self, relation: Relation) -> NameRef<'static> {
            let descriptor = match relation { $(Relation::$item => &RELATION_NAMES[$ordinal],)* };
            *descriptor
        }
    };
}

/// Generate catalog lookups from the sealed relation declarations.
macro_rules! catalog {
    ($( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )*) => {
        /// Public relation identities in declaration order.
        const ALL_RELATIONS: &[Relation] = &[$($(relations::$module::constants::ID,)*)*];
        /// Borrowed spellings at the corresponding catalog positions.
        const RELATION_NAMES: [NameRef<'static>; ALL_RELATIONS.len()] = [$($(relations::$module::constants::NAME,)*)*];
    };
}
each_relation!(catalog);

/// Derive static lookups from the same declarations as the measured resolver.
macro_rules! catalog_methods {
    ($( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )*) => {
        fn all(&self) -> &'static [Relation] {
            ALL_RELATIONS
        }
        ordinals!(() 0_usize; $($($item $module,)*)*);
        fn relation_named(&self, text: NameRef<'_>) -> RelationLookup {
            RELATION_NAMES.iter().position(|&name| name == text)
                .and_then(|index| self.all().get(index).copied())
                .map_or(RelationLookup::NotARelation, RelationLookup::Found)
        }
        fn columns(&self, relation: Relation) -> &'static [Column] {
            match relation { $($(Relation::$item => <crate::catalog::schema::$item as RelationsItem>::COLUMNS,)*)* }
        }
        fn column_name(&self, column: Column) -> NameRef<'static> {
            match column { $($(Column::$item(column) => relations::$module::constants::column_name(column),)*)* }
        }
        fn column_named(&self, relation: Relation, text: NameRef<'_>) -> ColumnLookup {
            self.columns(relation).iter().copied().find(|column| self.column_name(*column) == text)
                .map_or(ColumnLookup::NotAColumn, ColumnLookup::Found)
        }
        fn relation_of(&self, column: Column) -> Relation {
            match column { $($(Column::$item(_) => Relation::$item,)*)* }
        }
        fn kind(&self, column: Column) -> CellKind {
            match column { $($(Column::$item(column) => CellKind::from(column),)*)* }
        }
        fn kinds(&self, relation: Relation) -> &'static [CellKind] {
            match relation { $($(Relation::$item => crate::catalog::schema::$item::KINDS,)*)* }
        }
        fn host_cell_kind(&self, kind: HostKind) -> CellKind {
            match kind { HostKind::Text => CellKind::Symbol, HostKind::Number => CellKind::Number, HostKind::File => CellKind::File }
        }
        #[inline]
        fn fact_form(&self, relation: Relation) -> FactForm {
            match relation { $($(Relation::$item => crate::catalog::schema::$item::FORM,)*)* }
        }
        #[inline]
        fn scope_of(&self, relation: Relation) -> RowScope {
            match relation { $($(Relation::$item => crate::catalog::schema::$item::SCOPE,)*)* }
        }
        #[inline]
        fn key_columns(&self, relation: Relation) -> &'static [Column] {
            match relation { $($(Relation::$item => crate::catalog::schema::$item::KEYS,)*)* }
        }
        #[inline]
        fn is_key(&self, column: Column) -> ColumnKeyness {
            const UNIQUE: &[Option<core::num::NonZeroU32>] = &[$($(crate::catalog::schema::$item::UNIQUE_ORDINAL,)*)*];
            let relation = self.relation_of(column);
            let index = usize::from(self.number_of(relation));
            let Some(key) = UNIQUE.get(index).copied().flatten() else { return ColumnKeyness::Plain; };
            let ordinal = match column {
                $($( Column::$item(typed) => ColumnNumber::from(typed), )*)*
            };
            let unique = key.get() == u32::from(ordinal) + 1;
            if unique { ColumnKeyness::Key } else { ColumnKeyness::Plain }
        }
        #[inline]
        fn effective_extent(&self, extent: NodeExtent, expansions: Expansions) -> NodeExtent {
            match expansions { Expansions::Included => extent, Expansions::Excluded => NodeExtent::Own }
        }
        #[inline]
        fn covers_own_tree_for(&self,relation: Relation,expansions: Expansions) -> TreeCoverage {
            match relation {
                $($(Relation::$item => match crate::catalog::schema::$item::FORM {
                    FactForm::NodeTable(NodeExtent::Own) => TreeCoverage::OwnTree,
                    FactForm::NodeTable(NodeExtent::Embedded) if expansions == Expansions::Excluded => TreeCoverage::OwnTree,
                    FactForm::NodeTable(NodeExtent::Embedded) | FactForm::Filled { .. } => TreeCoverage::NotOwnTree,
                },)*)*
            }
        }
        #[inline]
        fn tree_reading(&self,relation: Relation) -> TreeReading {
            match relation {
                Relation::SyntaxTree | Relation::SemanticSyntax => TreeReading::Nodes,
                Relation::SyntaxChild | Relation::SemanticChild => TreeReading::Edges,
                Relation::SourceLocation => TreeReading::Places,
                Relation::TokenLink => TreeReading::TokenLinks,
                _ => TreeReading::Filled,
            }
        }
    };
}
impl Display for Folder {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Display::fmt(<&str>::from(*self), f)
    }
}

impl Display for NameRef<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Display::fmt(<&str>::from(*self), f)
    }
}

impl AsRef<Path> for Folder {
    fn as_ref(&self) -> &Path {
        Path::new(<&str>::from(*self))
    }
}

impl From<LookupPoint> for PointName {
    fn from(point: LookupPoint) -> Self {
        Self::from(<&'static str>::from(point))
    }
}

/// Resolve named relations on the query worker.
#[derive(Debug, Clone, Copy)]
pub(super) struct CatalogService<D, T, C, W, F, I> {
    /// Selected column metadata reader.
    description: D,
    /// Selected closed vocabulary reader.
    terms: T,
    /// Typed encoder selected by the worker.
    cells: C,
    /// Project and file report delivery.
    writer: W,
    /// Streamed projection using the worker's encoder and writer.
    form: F,
    /// Worker instrumentation selected at composition.
    instruments: I,
}

impl<D, T, C, W, F, I: Instruments> CatalogService<D, T, C, W, F, I> {
    /// Bind the typed catalog and its worker.
    pub(super) const fn new(
        description: D,
        terms: T,
        cells: C,
        writer: W,
        form: F,
        instruments: I,
    ) -> Self {
        Self {
            description,
            terms,
            cells,
            writer,
            form,
            instruments,
        }
    }
}

/// Issue the sealed witness only for the catalog's declared member types.
macro_rules! admissions {
    ($( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )*) => {
        $($( impl From<[crate::catalog::schema::$item; 0]> for crate::catalog::types::CatalogMembership {
            fn from(_: [crate::catalog::schema::$item; 0]) -> Self { Self(()) }
        } )*)*
    };
}
each_relation!(admissions);

impl<D, T, C, W, F, I> CatalogServicePort for CatalogService<D, T, C, W, F, I>
where
    D: DescriptionServicePort + Clone + Send + Sync,
    T: TermsServicePort + Clone + Send + Sync,
    C: CellsServicePort + Clone + Send + Sync,
    W: RowWriterServicePort + Clone + Send + Sync,
    F: FormServicePort + Clone + Send + Sync,
    I: Instruments,
{
    each_relation!(catalog_methods);
    fn cells(&self) -> impl CellsServicePort + Clone + Send + Sync + use<D, T, C, W, F, I> {
        self.cells.clone()
    }
    fn row_writer(
        &self,
    ) -> impl RowWriterServicePort + Clone + Send + Sync + use<D, T, C, W, F, I> {
        self.writer.clone()
    }
    fn form(&self) -> impl FormServicePort + Clone + Send + Sync + use<D, T, C, W, F, I> {
        self.form.clone()
    }

    fn typed_relation<R>(&self) -> Relation
    where
        R: RelationsItem,
        CatalogMembership: From<[R; 0]>,
    {
        R::RELATION
    }

    fn resolve(&self, name: NameRef<'_>) -> SourceLookup {
        self.instruments.measure(LookupPoint::Resolve.into(), || {
            let RelationLookup::Found(relation) = self.relation_named(name) else {
                return SourceLookup::Missing;
            };
            SourceLookup::Found(RelationShape {
                relation,
                scope: self.scope_of(relation),
                reading: self.tree_reading(relation),
            })
        })
    }
    fn declared_fields(&self, relation: Relation) -> &'static [Column] {
        self.columns(relation)
    }
    fn field(&self, column: Column) -> CatalogField {
        CatalogField {
            column,
            name: self.column_name(column),
            kind: self.kind(column),
        }
    }
    fn host_kind(&self, kind: HostKind) -> CellKind {
        self.host_cell_kind(kind)
    }

    fn description(&self) -> impl DescriptionServicePort + Send + Sync + use<D, T, C, W, F, I> {
        self.description.clone()
    }
    fn terms(&self) -> impl TermsServicePort + Send + Sync + use<D, T, C, W, F, I> {
        self.terms.clone()
    }
}

impl NameRef<'static> {
    /// Shared catalog spelling `context`.
    pub const CONTEXT: Self = Self::literal(super::constants::CONTEXT);
    /// Shared catalog spelling `number`.
    pub const NUMBER: Self = Self::literal(super::constants::NUMBER);
    /// Shared catalog spelling `parent`.
    pub const PARENT: Self = Self::literal(super::constants::PARENT);
    /// Shared catalog spelling `source`.
    pub const SOURCE: Self = Self::literal(super::constants::SOURCE);
}

impl<'a> NameRef<'a> {
    /// Borrow a spelling without allocating or checking catalog membership.
    #[must_use = "the name is returned by value"]
    pub const fn literal(value: NameSpelling<'a>) -> Self {
        super::types::wrap_name_ref(value)
    }
}
