//! Collect project entries and provide manifest support constructors and the `reads!` macros.
use super::interface::{CollectServicePort, ProjectEntryServicePort, ProjectEntrySource};
use crate::author::types::ProjectEntries;
use crate::connection::concepts::manifest::types::ProjectRequest;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};

/// Collects paths for one selected project before shared sorting and deduplication.
#[derive(Debug)]
pub(super) struct ProjectEntryService<I> {
    /// Recorder shared by this worker.
    instruments: I,
}
impl<I: Instruments> ProjectEntryService<I> {
    /// Select the recorder for provider appends.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
/// Only a completed append can supply a start token and actual delta.
pub(super) struct AppendReceipt<I: Instruments> {
    /// Token captured before the provider runs.
    start: I::Start,
    /// Paths appended by this provider.
    added: CountAmount,
}
impl<I: Instruments> ProjectEntryServicePort for ProjectEntryService<I> {
    type Receipt = AppendReceipt<I>;
    fn finish(&self, receipt: Self::Receipt) {
        let AppendReceipt { start, added } = receipt;
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Entries),
                value: added,
            }],
        );
    }
    type Collector<'a, P>
        = ProjectEntryReader<'a, Self, P>
    where
        Self: 'a,
        P: ?Sized + 'a;
}
/// Collector for a single registered provider.
pub(super) struct ProjectEntryReader<'a, S, P: ?Sized> {
    /// Policy that owns the current session.
    owner: &'a S,
    /// Provider and optional writer for this request.
    source: ProjectEntrySource<'a, P>,
}
impl<'a, S, P: ?Sized> ProjectEntryReader<'a, S, P> {
    /// Bind the provider to this collector.
    pub(super) fn with(owner: &'a S, source: ProjectEntrySource<'a, P>) -> Self {
        Self { owner, source }
    }
}
impl<'a, S, P: ?Sized> From<(&'a S, ProjectEntrySource<'a, P>)> for ProjectEntryReader<'a, S, P> {
    fn from((owner, source): (&'a S, ProjectEntrySource<'a, P>)) -> Self {
        Self::with(owner, source)
    }
}
impl<I: Instruments, P: ?Sized> CollectServicePort
    for ProjectEntryReader<'_, ProjectEntryService<I>, P>
{
    fn collect(&self, request: &ProjectRequest<'_>, entries: &mut ProjectEntries) {
        if let ProjectEntrySource::Provider(project, append) = &self.source {
            let start = self
                .owner
                .instruments
                .enter(PointName::from(LanguagePoint::ProjectAppend));
            let before = entries.0.len();
            append(*project, request, entries);
            let added = entries.0.len().saturating_sub(before);
            self.owner.finish(AppendReceipt::<I> {
                start,
                added: CountAmount::from(u64::try_from(added).unwrap_or(u64::MAX)),
            });
        }
    }
}

/// Declares how a language reads a manifest relation from its derived project model.
/// The model supplies the cells encoder for node columns and the `element_reads`
/// service for text and span columns, together with its file and elements.
/// An optional third binding in `|input, symbols, kit|` borrows the instruments
/// supplied by the linked project, including while evaluating the model expression.
/// A fourth binding in `|input, symbols, kit, worker|` borrows the manifest worker.
/// Use `worker.intern(symbols, name)` to intern a derived project spelling.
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
        |$input:ident, $symbols:ident, $kit:tt| $($tail:tt)*
    ) => {
        $crate::reads! {
            $item => $relation, manifests ($derived)
            |$input, $symbols, $kit, _| $($tail)*
        }
    };
    (
        $item:ident => $relation:ty, manifests ($derived:ty)
        |$input:ident, $symbols:ident, $kit:tt, $worker:tt|
        model $model:ident : $model_type:ty = ($source:expr)
        { $($body:tt)* }
    ) => {
        impl $crate::connection::concepts::manifest_item::interface::Manifest for $item {
            type Relation = $relation;
            type Derived = $derived;
        }

        impl<Worker, Out> $crate::connection::concepts::manifest_item::interface::ManifestItemServicePort<Worker, Out> for $item
        where
            Worker: $crate::connection::concepts::manifest::interface::ManifestServicePort,
            Out: $crate::RowsServicePort<<$relation as $crate::RelationsItem>::Row>,
        {
            const READER: $crate::connection::concepts::manifest::interface::ManifestReader<$relation, $derived, Worker, Out> =
                $crate::connection::concepts::manifest::interface::ManifestReader::Declared {
                    read: |receiver, $input, $symbols, mut out| {
                        let instruments = $crate::connection::concepts::manifest::interface::ManifestServicePort::instruments(receiver);
                        let $kit: &<Worker as $crate::connection::concepts::manifest::interface::ManifestServicePort>::Kit = instruments;
                        let $worker: &Worker = receiver;
                        let point = $crate::PointName::from(concat!(module_path!(), stringify!(::), stringify!($item.read)));
                        $crate::Instruments::measure(instruments, point, || {
                            match $source {
                                $crate::project::concepts::project_entry::interface::ManifestModel::Present(model) => {
                                    let $model: &$model_type = &model;
                                    let mut scope = || -> $crate::project::concepts::project_entry::interface::ReadStep {
                                        $crate::__reads_statements!([$model $symbols out $relation] $($body)*);
                                        $crate::project::concepts::project_entry::interface::ReadStep::Completed
                                    };
                                    match scope() {
                                        $crate::project::concepts::project_entry::interface::ReadStep::Completed
                                        | $crate::project::concepts::project_entry::interface::ReadStep::Skipped => {}
                                    }
                                }
                                $crate::project::concepts::project_entry::interface::ManifestModel::Absent => {}
                            }
                        });
                    },
                    relation: ::core::marker::PhantomData,
                };
        }

        impl<Kit: $crate::connection::concepts::manifest::interface::ManifestServicePort> $crate::connection::concepts::manifest_item::interface::ManifestRoute<$relation, $derived, Kit> for $item {
            const ROUTE: $crate::connection::concepts::manifest::types::ManifestSelection<$crate::connection::concepts::manifest::interface::ManifestReader<$relation,$derived,Kit>> =
                $crate::connection::concepts::manifest::types::ManifestSelection::Declared(<$item as $crate::connection::concepts::manifest_item::interface::ManifestItemServicePort<Kit>>::READER);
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
            return $crate::project::concepts::project_entry::interface::ReadStep::Skipped;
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
            $crate::ReportText::from(::core::convert::AsRef::<str>::as_ref(&$cause)),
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
            $crate::ReportText::from(::core::convert::AsRef::<str>::as_ref(&$cause)),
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
            let $ordinal = $crate::ChildOrdinal::from(
                ::core::convert::TryFrom::try_from($ordinal).unwrap_or(u32::MAX),
            );
            let mut step = || -> $crate::project::concepts::project_entry::interface::ReadStep {
                $crate::__reads_statements!($context $($body)*);
                $crate::project::concepts::project_entry::interface::ReadStep::Completed
            };
            match step() {
                $crate::project::concepts::project_entry::interface::ReadStep::Completed
                | $crate::project::concepts::project_entry::interface::ReadStep::Skipped => {}
            }
        }
        $crate::__reads_statements!($context $($rest)*);
    };
    (
        $context:tt
        each ($list:expr) as $item:ident { $($body:tt)* }
        $($rest:tt)*
    ) => {
        for $item in ::core::iter::IntoIterator::into_iter($list) {
            let mut step = || -> $crate::project::concepts::project_entry::interface::ReadStep {
                $crate::__reads_statements!($context $($body)*);
                $crate::project::concepts::project_entry::interface::ReadStep::Completed
            };
            match step() {
                $crate::project::concepts::project_entry::interface::ReadStep::Completed
                | $crate::project::concepts::project_entry::interface::ReadStep::Skipped => {}
            }
        }
        $crate::__reads_statements!($context $($rest)*);
    };
}

/// Evaluates one column value form inside a `reads!` `row { ... }` statement.
#[doc(hidden)]
#[macro_export]
macro_rules! __reads_value {
    ($tree:ident node($at:expr)) => {
        $crate::CellsServicePort::node_id(&$tree.cells, $tree.file, $at)
    };
    ($tree:ident file) => {
        $tree.file
    };
    ($tree:ident span($at:expr)) => {
        $crate::ByteSpan {
            start: $crate::author::concepts::element_reads::interface::ElementReadsServicePort::start_at(
                &$tree.element_reads,
                $tree.elements,
                $at,
            ),
            end: $crate::author::concepts::element_reads::interface::ElementReadsServicePort::end_at(&$tree.element_reads, $tree.elements, $at),
        }
    };
    ($tree:ident text($at:expr)) => {
        $crate::author::concepts::element_reads::interface::ElementReadsServicePort::text_at(&$tree.element_reads, $tree.elements, $at)
    };
    ($tree:ident value($value:expr)) => {
        $value
    };
}
