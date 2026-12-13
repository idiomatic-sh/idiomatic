//! Project support constructors (`absent`, `reads_manifests`) and `reads!` macros.

use super::interface::{NoPerFileProject, PerFileProject};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{Bytes, ObservedEntries, ProjectEntries};
use crate::connection::concepts::manifest::types::{
    ManifestItem, ManifestReader, PerFileSupport, ProjectRequest, Resolved, Support,
};
use crate::connection::errors::ProjectError;
use ryo_relations::{AbsenceCause, CatalogMembership, FileId, Relation, RowWriter};

use super::interface::ProjectEntrySource;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};

/// Collects paths for one selected project before shared sorting and deduplication.
#[derive(Debug)]
pub struct ProjectEntryService<'i, I> {
    /// Instruments borrowed from the linked project's dispatcher.
    instruments: &'i I,
}

impl<'i, I: Instruments> ProjectEntryService<'i, I> {
    /// Borrow the linked language's instrument kit.
    #[must_use = "the service must be used to collect project entries"]
    pub const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }

    /// Append one provider's paths in their original order, including duplicates.
    pub fn collect<P>(
        &self,
        source: &ProjectEntrySource<'_, P>,
        request: &ProjectRequest<'_>,
        entries: &mut ProjectEntries,
    ) where
        P: ?Sized,
    {
        if let ProjectEntrySource::Provider(project, append) = source {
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
{
    Support::reads(I::READER)
}

/// Declares how a language reads a manifest relation from its derived project model.
/// The optional third binding in `|input, symbols, worker|` borrows the linked
/// instruments for plain declarations. A generic declaration such as
/// `Members<R: MemberReaders>` borrows the selected worker of type `R` instead.
/// Both forms expose the binding while evaluating the model expression.
#[macro_export]
macro_rules! reads {
    (
        $item:ident $(<$reader:ident: $contract:path>)? => $relation:ty, manifests ($derived:ty)
        |$input:ident, $symbols:ident| $($tail:tt)*
    ) => {
        $crate::reads! {
            $item $(<$reader: $contract>)? => $relation, manifests ($derived)
            |$input, $symbols, _| $($tail)*
        }
    };
    ($item:ident => $($tail:tt)*) => {
        $crate::reads!(@item $item [] [] [Kit] [Kit] [Kit] => $($tail)*);
    };
    ($item:ident <$reader:ident: $contract:path> => $($tail:tt)*) => {
        $crate::reads!(@item $item [<$reader>] [<$reader: $contract>] [] [$reader] [Kit, $reader: $contract] => $($tail)*);
    };
    (
        @item $item:ident [$($args:tt)*] [$($bounds:tt)*] [$($method:ident)?]
        [$worker_type:ident] [$kit:ident $(, $reader:ident: $contract:path)?] =>
        $relation:ty, manifests ($derived:ty)
        |$input:ident, $symbols:ident, $worker:tt|
        model $model:ident : $model_type:ty = ($source:expr)
        { $($body:tt)* }
    ) => {
        impl $($bounds)* $item $($args)* {
            /// Invokes the declared manifest reader body when `$source` yields a derived model.
            fn __read $(<$method>)? (
                $worker: &$worker_type,
                $input: &$crate::ManifestInput<'_, $derived>,
                $symbols: &mut $crate::Symbols,
                out: &mut dyn $crate::Rows<<$relation as $crate::RelationsItem>::Row>,
            ) $(where $method: $crate::Instruments)? {
                if let ::core::option::Option::Some(model) = $source {
                    let $model: &$model_type = &model;
                    let mut scope = || -> ::core::option::Option<()> {
                        $crate::__reads_statements!([$model $symbols out $relation] $($body)*);
                        ::core::option::Option::Some(())
                    };
                    let _done: ::core::option::Option<()> = scope();
                }
            }
        }

        impl<$kit: $crate::Instruments $(, $reader: $contract)?> $crate::ManifestRoute<$item $($args)*, $relation, $derived, $worker_type>
            for $crate::ManifestDispatcher<$kit>
        {
            #[inline]
            fn emit<Emit>(
                &self,
                _registered: &$crate::ManifestReader<$relation, $derived, $worker_type>,
                emit: Emit,
            ) where Emit: FnOnce(&$crate::ManifestReader<$relation, $derived, $worker_type>),
            {
                self.measure($crate::PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($item.read)
                )), || emit(&<$item $($args)* as $crate::ManifestItem<$worker_type>>::READER));
            }
        }

        impl $($bounds)* $crate::declared::Manifest for $item $($args)* {}

        impl $(<$method: $crate::Instruments>)? $($bounds)* $crate::ManifestItem<$worker_type> for $item $($args)* {
            type Relation = $relation;
            type Derived = $derived;

            const READER: $crate::ManifestReader<$relation, $derived, $worker_type> =
                $crate::ManifestReader {
                    read: Self::__read,
                    relation: ::core::marker::PhantomData,
                };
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
            type Row = <$relation as $crate::RelationsItem>::Row;
            $out.write(Row {
                $( $column: $crate::__reads_value!($tree $form $( ( $($argument)* ) )?), )+
            });
        }
        $crate::__reads_statements!([$tree $symbols $out $relation] $($rest)*);
    };
    (
        [$tree:ident $symbols:ident $out:ident $relation:ty]
        partial $cause:expr => $missing:expr;
        $($rest:tt)*
    ) => {
        $out.partial(
            $crate::ReportText::from(::core::convert::AsRef::<str>::as_ref(&$cause)),
            $missing,
        );
        $crate::__reads_statements!([$tree $symbols $out $relation] $($rest)*);
    };
    (
        [$tree:ident $symbols:ident $out:ident $relation:ty]
        partial_at $file:expr, $cause:expr => $missing:expr;
        $($rest:tt)*
    ) => {
        $out.partial_at(
            $file,
            $crate::ReportText::from(::core::convert::AsRef::<str>::as_ref(&$cause)),
            $missing,
        );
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
            let $ordinal = $crate::ChildOrdinal::from(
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
        $crate::Cells::node_id(&$crate::CellsService, $tree.file, $at)
    };
    ($tree:ident file) => {
        $tree.file
    };
    ($tree:ident span($at:expr)) => {
        $crate::ByteSpan {
            start: $crate::ElementReads::start_at(
                &$crate::ElementReadsService,
                $tree.elements,
                $at,
            ),
            end: $crate::ElementReads::end_at(&$crate::ElementReadsService, $tree.elements, $at),
        }
    };
    ($tree:ident text($at:expr)) => {
        $crate::ElementReads::text_at(&$crate::ElementReadsService, $tree.elements, $at)
    };
    ($tree:ident value($value:expr)) => {
        $value
    };
}
