//! Project support constructors (`absent`, `reads_manifests`) and `reads!` macros.

use crate::connection::concepts::manifest::types::{ManifestItem, ManifestReader, Support};
use ryo_relations::{AbsenceCause, CatalogMembership};

/// Constructs an absent verdict explaining why a language does not read a manifest relation.
#[must_use = "discarding the support value drops the absence verdict"]
pub const fn absent<T>(cause: AbsenceCause) -> Support<T> {
    Support::absent(cause)
}

/// Constructs a supported manifest reader verdict from a `reads!` item `I`.
#[must_use = "discarding the support value drops the manifest reader"]
pub const fn reads_manifests<I>() -> Support<ManifestReader<I::Relation, I::Derived>>
where
    I: ManifestItem,
    CatalogMembership: From<[I::Relation; 0]>,
{
    Support::reads(I::READER)
}

/// Declares how a language reads a manifest relation from its derived project model.
#[macro_export]
macro_rules! reads {
    (
        $item:ident => $relation:ty, manifests ($derived:ty)
        |$input:ident, $symbols:ident|
        model $model:ident : $model_type:ty = ($source:expr)
        { $($body:tt)* }
    ) => {
        impl $item {
            /// Invokes `Self::rows` when `$source` yields a derived model.
            fn read(
                $input: &$crate::ManifestInput<'_, $derived>,
                symbols: &mut $crate::Symbols,
                out: &mut dyn $crate::Rows<<$relation as $crate::RelationsItem>::Row>,
            ) {
                if let ::core::option::Option::Some(model) = $source {
                    Self::rows(&model, symbols, out);
                }
            }

            /// Emits rows of `$relation` from the derived model.
            pub(crate) fn rows(
                $model: &$model_type,
                $symbols: &mut $crate::Symbols,
                out: &mut dyn $crate::Rows<<$relation as $crate::RelationsItem>::Row>,
            ) {
                let mut scope = || -> ::core::option::Option<()> {
                    $crate::__reads_statements!([$model $symbols out $relation] $($body)*);
                    ::core::option::Option::Some(())
                };
                let _done: ::core::option::Option<()> = scope();
            }
        }

        impl $crate::declared::Manifest for $item {}

        impl $crate::ManifestItem for $item {
            type Relation = $relation;
            type Derived = $derived;

            const READER: $crate::ManifestReader<$relation, $derived> =
                $crate::ManifestReader {
                    read: Self::read,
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
