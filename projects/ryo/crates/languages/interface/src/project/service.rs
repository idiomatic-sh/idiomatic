//! Collect project entries and provide manifest support constructors and the `reads!` macros.
use super::interface::{
    NoPerFileProject, PerFileProject, ProjectEntryServicePort, ProjectEntrySource,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{Bytes, ObservedEntries, ProjectEntries};
use crate::connection::concepts::manifest::types::{
    ManifestItem, ManifestReader, PerFileSupport, ProjectRequest, Resolved, Support,
};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::errors::ProjectError;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::catalog::types::{CatalogMembership, Relation};
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::cells::types::FileId;
use ryo_relations::rows::interface::{RowWriter, RowsServicePort as Rows};
use ryo_relations::terms::types::AbsenceCause;

/// Collects paths for one selected project before shared sorting and deduplication.
#[derive(Debug)]
pub(super) struct ProjectEntryService<'i, I, P: ?Sized> {
    /// Instruments borrowed from the linked project's dispatcher.
    instruments: &'i I,
    /// Provider and writer selected for this project.
    source: ProjectEntrySource<'i, P>,
}

impl<'i, I: Instruments, P: ?Sized> ProjectEntryService<'i, I, P> {
    /// Borrow the linked project's instruments and provider together.
    pub(super) const fn new(instruments: &'i I, source: ProjectEntrySource<'i, P>) -> Self {
        Self {
            instruments,
            source,
        }
    }
}

impl<I: Instruments, P: ?Sized> ProjectEntryServicePort for ProjectEntryService<'_, I, P> {
    fn collect(&self, request: &ProjectRequest<'_>, entries: &mut ProjectEntries) {
        if let ProjectEntrySource::Provider(project, append) = &self.source {
            let start = self
                .instruments
                .enter(PointName::from(LanguagePoint::ProjectAppend));
            let before = entries.0.len();
            append(*project, request, entries);
            let added = entries.0.len().saturating_sub(before);
            self.instruments.leave(
                start,
                &[MeasurementCount {
                    name: CountName::from(LanguageCount::Entries),
                    value: CountAmount::from(u64::try_from(added).unwrap_or(u64::MAX)),
                }],
            );
        }
    }
}

impl PerFileProject for NoPerFileProject {
    const SUPPORT: PerFileSupport = PerFileSupport::Unsupported;
    const RELATIONS: &'static [Relation] = &[];

    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _out: &mut ProjectEntries,
    ) {
        match *self {}
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut impl RowWriter,
    ) -> Result<Resolved, ProjectError> {
        match *self {}
    }
}

/// Constructs an absent verdict explaining why a language does not read a manifest relation.
#[must_use = "discarding the support value drops the absence verdict"]
pub const fn absent<T>(cause: AbsenceCause) -> Support<T> {
    Support::absent(cause)
}

/// Constructs a supported manifest reader verdict from a `reads!` item `I`.
#[must_use = "discarding the support value drops the manifest reader"]
pub const fn reads_manifests<I, Worker>() -> Support<ManifestReader<I::Relation, I::Derived, Worker>>
where
    I: ManifestItem<Worker>,
    CatalogMembership: From<[I::Relation; 0]>,
    ProjectFileRows: Rows<<I::Relation as RelationsItem>::Row>,
{
    Support::reads(I::READER)
}

/// Declares how a language reads a manifest relation from its derived project model.
/// An optional third binding in `|input, symbols, worker|` borrows the instruments
/// supplied by the linked project, including while evaluating the model expression.
#[macro_export]
macro_rules! reads {
    (
        $item:ident => $relation:ty, manifests ($derived:ty)
        |$input:ident, $symbols:ident| $($tail:tt)*
    ) => {
        $crate::reads! {
            $item => $relation, manifests ($derived)
            |$input, $symbols, _| $($tail)*
        }
    };
    (
        $item:ident => $relation:ty, manifests ($derived:ty)
        |$input:ident, $symbols:ident, $worker:tt|
        model $model:ident : $model_type:ty = ($source:expr)
        { $($body:tt)* }
    ) => {
        impl $crate::connection::concepts::declared::types::Manifest for $item {
            type Relation = $relation;
            type Derived = $derived;
        }

        impl<Worker, Out> $crate::connection::concepts::manifest::types::ManifestItem<Worker, Out> for $item
        where
            Worker: ::instrumentation::Instruments,
            Out: ::ryo_relations::rows::interface::RowsServicePort<<$relation as ::ryo_relations::cells::interface::RelationsItem>::Row>,
        {
            const READER: $crate::connection::concepts::manifest::types::ManifestReader<$relation, $derived, Worker, Out> =
                $crate::connection::concepts::manifest::types::ManifestReader {
                    read: |$worker, $input, $symbols, mut out| {
                        if let ::core::option::Option::Some(model) = $source {
                            let $model: &$model_type = &model;
                            let mut scope = || -> ::core::option::Option<()> {
                                $crate::__reads_statements!([$model $symbols out $relation] $($body)*);
                                ::core::option::Option::Some(())
                            };
                            let _done: ::core::option::Option<()> = scope();
                        }
                    },
                    relation: ::core::marker::PhantomData,
                };
        }

        impl<Kit: ::instrumentation::Instruments> $crate::project::concepts::linked::interface::ManifestRoute<$item, $relation, $derived, Kit>
            for $crate::project::concepts::linked::types::ManifestDispatcher<Kit>
        {
            #[inline]
            fn emit<Out, Emit>(
                &self,
                _registered: &$crate::connection::concepts::manifest::types::ManifestReader<$relation, $derived, Kit, Out>,
                emit: Emit,
            ) where Out: ::ryo_relations::rows::interface::RowsServicePort<<$relation as ::ryo_relations::cells::interface::RelationsItem>::Row>,
                Emit: FnOnce(&$crate::connection::concepts::manifest::types::ManifestReader<$relation, $derived, Kit, Out>),
            {
                self.measure(::instrumentation::PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($item.read)
                )), || emit(&<$item as $crate::connection::concepts::manifest::types::ManifestItem<Kit, Out>>::READER));
            }
        }
    };
}

/// Expands declarative statements inside `reads!`.
#[doc(hidden)]
#[macro_export]
macro_rules! __reads_statements {
    ($context:tt) => {};
    ($context:tt require $condition:expr; $($rest:tt)*) => {
        if !($condition) {
            return ::core::option::Option::None;
        }
        $crate::__reads_statements!($context $($rest)*);
    };
    ($context:tt given $name:ident = $value:expr; $($rest:tt)*) => {
        let $name = $value;
        $crate::__reads_statements!($context $($rest)*);
    };
    (
        [$tree:ident $symbols:ident $out:ident $relation:ty]
        row { $( $column:ident : $form:tt $( ( $($argument:tt)* ) )? ),+ $(,)? }
        $($rest:tt)*
    ) => {
        {
            type Row = <$relation as ::ryo_relations::cells::interface::RelationsItem>::Row;
            $out.extend([$crate::connection::concepts::manifest::types::ManifestEmission::<$relation>::Write(Row {
                $( $column: $crate::__reads_value!($tree $form $( ( $($argument)* ) )?), )+
            })]);
        }
        $crate::__reads_statements!([$tree $symbols $out $relation] $($rest)*);
    };
    (
        [$tree:ident $symbols:ident $out:ident $relation:ty]
        partial $cause:expr => $missing:expr;
        $($rest:tt)*
    ) => {
        $out.extend([$crate::connection::concepts::manifest::types::ManifestEmission::<$relation>::Partial(
            ::ryo_relations::row_writer::types::ReportText::from(::core::convert::AsRef::<str>::as_ref(&$cause)),
            $missing,
        )]);
        $crate::__reads_statements!([$tree $symbols $out $relation] $($rest)*);
    };
    (
        [$tree:ident $symbols:ident $out:ident $relation:ty]
        partial_at $file:expr, $cause:expr => $missing:expr;
        $($rest:tt)*
    ) => {
        $out.extend([$crate::connection::concepts::manifest::types::ManifestEmission::<$relation>::PartialAt(
            $file,
            ::ryo_relations::row_writer::types::ReportText::from(::core::convert::AsRef::<str>::as_ref(&$cause)),
            $missing,
        )]);
        $crate::__reads_statements!([$tree $symbols $out $relation] $($rest)*);
    };
    (
        $context:tt
        when $model:ident ( $($argument:tt)* ) { $( $pattern:pat => { $($branch:tt)* } )+ }
        $($rest:tt)*
    ) => {
        match $model($($argument)*) {
            $( $pattern => {
                $crate::__reads_statements!($context $($branch)*);
            } )+
        }
        $crate::__reads_statements!($context $($rest)*);
    };
    (
        $context:tt
        each ($list:expr) as ($ordinal:ident, $item:ident) { $($body:tt)* }
        $($rest:tt)*
    ) => {
        for ($ordinal, $item) in ::core::iter::IntoIterator::into_iter($list).enumerate() {
            let $ordinal = ::ryo_tree::tree_read::types::ChildOrdinal::from(
                ::core::convert::TryFrom::try_from($ordinal).unwrap_or(u32::MAX),
            );
            let mut step = || -> ::core::option::Option<()> {
                $crate::__reads_statements!($context $($body)*);
                ::core::option::Option::Some(())
            };
            let _done: ::core::option::Option<()> = step();
        }
        $crate::__reads_statements!($context $($rest)*);
    };
    (
        $context:tt
        each ($list:expr) as $item:ident { $($body:tt)* }
        $($rest:tt)*
    ) => {
        for $item in ::core::iter::IntoIterator::into_iter($list) {
            let mut step = || -> ::core::option::Option<()> {
                $crate::__reads_statements!($context $($body)*);
                ::core::option::Option::Some(())
            };
            let _done: ::core::option::Option<()> = step();
        }
        $crate::__reads_statements!($context $($rest)*);
    };
}

/// Evaluates one column value form inside a `reads!` `row { ... }` statement.
#[doc(hidden)]
#[macro_export]
macro_rules! __reads_value {
    ($tree:ident node($at:expr)) => {
        ::ryo_relations::cells::interface::CellsServicePort::node_id(&$crate::CellsService, $tree.file, $at)
    };
    ($tree:ident file) => {
        $tree.file
    };
    ($tree:ident span($at:expr)) => {
        ::ryo_table::table::types::ByteSpan {
            start: $crate::author::concepts::element_reads::interface::ElementReadsServicePort::start_at(
                &$crate::ElementReadsService,
                $tree.elements,
                $at,
            ),
            end: $crate::author::concepts::element_reads::interface::ElementReadsServicePort::end_at(&$crate::ElementReadsService, $tree.elements, $at),
        }
    };
    ($tree:ident text($at:expr)) => {
        $crate::author::concepts::element_reads::interface::ElementReadsServicePort::text_at(&$crate::ElementReadsService, $tree.elements, $at)
    };
    ($tree:ident value($value:expr)) => {
        $value
    };
}
