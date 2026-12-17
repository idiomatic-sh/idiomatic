//! Macros expanding per-relation `Fillers` methods, `fills!` items, and `FactSource` fill arms.
use super::interface::WalkServicePort;
use crate::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use crate::walk::concepts::walk_provider::types::EmptyScratchReader;
use instrumentation::{Instruments, PointName};
use ryo_relations::catalog::types::Column;
use ryo_table::table::types::Count;

impl WalkScratchServicePort for EmptyScratchReader {
    #[inline]
    fn reset_after_file(&mut self) {}
}

/// Select the declared fill arm for a key supplied by the reader.
#[derive(Debug)]
pub(super) struct WalkService<'i, I: Instruments> {
    /// Worker that requested the keyed relation.
    instruments: &'i I,
}

impl<'i, I: Instruments> WalkService<'i, I> {
    /// Borrow the worker for this dispatch.
    #[must_use = "use the bound service to select a keyed fill"]
    pub(super) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> WalkServicePort for WalkService<'_, I> {
    /// Return the one-based arm ordinal for this column, or zero for an undeclared column.
    #[inline]
    fn key_ordinal(&self, declared: &[Column], requested: Column) -> Count {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkService.key_ordinal)
            )),
            || {
                Count::from(
                    declared
                        .iter()
                        .position(|column| *column == requested)
                        .map_or(0_usize, |index| index + 1_usize),
                )
            },
        )
    }
}

/// Declares how a language fills one catalog relation from its per-file state.
///
/// The item retains its worker kit in `instruments`. For example, write
/// `Item<I> => Relation, file<'f>(Model<'f, I>)` and supply a row-writing body.
/// A fourth body binding borrows that kit for nested measurements. The measured
/// point is independent of generic types. Key clauses are checked against the catalog.
/// Declare extra ports as bounded parameters, for example `Item<I, D: Dictionaries>`.
/// A fifth binding borrows the constructed item to use its injected ports.
/// Bind a keyed item with `fills!(@bind &item, rows, selector)`, where the caller
/// supplies a `WalkServicePort` for that worker. Unkeyed readers omit the selector.
/// Use the `method` arm inside an explicit implementation.
/// Inside `KeyedFillItem`, follow the receiver with `keys(Relation);` and the key
/// clauses. This retains the catalog and duplicate-key checks of the whole-item form.
#[macro_export]
macro_rules! fills {
    (
        method $item:ident, $this:ident, $worker:ident = $selected:expr;
        fn $method:ident($( $arg:ident: $ty:ty ),* $(,)?) $body:block
    ) => {
        fn $method(&self, $( $arg: $ty ),*) {
            let $this=self;
            let $worker = $selected;
            $crate::fills!(@measure $worker, $item.$method, $body)
        }
    };
    (@measure $kit:ident, $item:ident.$method:ident, $body:block) => {
        $kit.measure_component(
            ::core::concat!(::core::module_path!(), ::core::stringify!(::), ::core::stringify!($item.$method)).into(),
            &[],
            || $body,
        )
    };
    (
        $visibility:vis $item:ident<$($borrow:lifetime,)? $kit:ident $(, $port:ident : $bound:path)*> => $relation:ty, file<$lt:lifetime>($view:ty)
        |$file:ident, $words:ident, $rows:ident $(, $worker:ident $(, $owner:ident)?)?|
        { $($body:tt)* }
        $(
            key ($column:expr)
            |$key_file:ident, $key_words:ident, $key:ident, $key_rows:ident|
            { $($key_body:tt)* }
        )*
    ) => {
        const _: () = {
        /// One monomorphized reader borrowing the item and its selected sink.
        $visibility struct BoundReader<'a,Provider,Out,Selector> { binding:(&'a Provider,Selector), output:&'a mut Out }
        impl<'a,Provider,Out,Selector> ::core::convert::From<(&'a Provider,&'a mut Out,Selector)> for BoundReader<'a,Provider,Out,Selector> {
            fn from((provider,output,selector):(&'a Provider,&'a mut Out,Selector))->Self { Self { binding:(provider,selector),output } }
        }
        impl<$($borrow,)? $kit: ::instrumentation::Instruments $(, $port: $bound)*> $crate::connection::concepts::fill_item::interface::FillBindingFactory for $item<$($borrow,)? $kit $(, $port)*> {
            type Reader<'a,Out,Selector> = BoundReader<'a,Self,Out,Selector> where Self:'a,Out:'a;
        }
        impl<$($borrow,)? $kit: ::instrumentation::Instruments $(, $port: $bound)*,Selector, Out: ::ryo_relations::rows::interface::RowsServicePort<<$relation as ::ryo_relations::cells::interface::RelationsItem>::Row>> $crate::connection::concepts::fill_item::interface::FillItemServicePort for BoundReader<'_,$item<$($borrow,)? $kit $(, $port)*>,Out,Selector> {
            type Instruments = $kit;
            type File<$lt> = $view;
            type Provider = $item<$($borrow,)? $kit $(, $port)*>;
            type Relation = $relation;

            fn fill(
                &mut self,
                $file: &mut Self::File<'_>,
                $words: &mut ::ryo_symbols::intern::types::Dictionary,
            ) {
                let instruments: &$kit = &self.binding.0.instruments;
                let $rows=&mut *self.output;
                $crate::fills!(@measure instruments, $item.fill, {
                    $(let $worker = instruments; $(let $owner = self.binding.0;)?)?
                    $($body)*
                })
            }
        }

        $crate::fills! {
            @keyed $item<$($borrow,)? $kit $(, $port: $bound)*>, $relation;
            $( ($column) |$key_file, $key_words, $key, $key_rows| { $($key_body)* } )*
        }
        };
    };
    (@bind $provider:expr, $out:expr) => { $crate::fills!(@bind $provider,$out,()) };
    (@bind $provider:expr, $out:expr, $selector:expr) => {{
        fn bind<'a,B,T,S>(provider:&'a B,out:&'a mut T,selector:S)-><B as $crate::connection::concepts::fill_item::interface::FillBindingFactory>::Reader<'a,T,S>
        where B:$crate::connection::concepts::fill_item::interface::FillBindingFactory {
            ::core::convert::From::from((provider,out,selector))
        }
        bind($provider,$out,$selector)
    }};
    (@keyed $item:ident<$($borrow:lifetime,)? $kit:ident $(, $port:ident : $bound:path)*>, $relation:ty;) => {};
    (
        @keyed $item:ident<$($borrow:lifetime,)? $kit:ident $(, $port:ident : $bound:path)*>, $relation:ty;
        $( ($column:expr) |$file:ident, $words:ident, $key:ident, $rows:ident| { $($body:tt)* } )+
    ) => {
        impl<$($borrow,)? $kit: ::instrumentation::Instruments $(, $port: $bound)*,Selector: $crate::walk::interface::WalkServicePort,Out: ::ryo_relations::rows::interface::RowsServicePort<<$relation as ::ryo_relations::cells::interface::RelationsItem>::Row>> $crate::connection::concepts::keyed_fill_item::interface::KeyedFillItemServicePort for BoundReader<'_,$item<$($borrow,)? $kit $(, $port)*>,Out,Selector> {
            $crate::fills! {
                method $item, self, kit = &self.binding.0.instruments;
                keys($relation);
                $( key($column) |$file, $words, $key, $rows| { $($body)* } )+
            }
        }
    };
    (
        method $item:ident, $this:ident, $worker:ident = $selected:expr;
        keys($relation:ty);
        $( key($column:expr) |$file:ident, $words:ident, $key:ident, $rows:ident| { $($body:tt)* } )+
    ) => {
        const KEYS: &'static [::ryo_relations::catalog::types::Column] = {
            $crate::fills!(@no_duplicate_keys $( $column ),+);

            $(
                const _: () = {
                    const DECLARED_COLUMN: ::ryo_relations::catalog::types::Column = $column;
                    let mut remaining = <$relation as ::ryo_relations::cells::interface::RelationsItem>::KEYS;
                    let mut found = false;
                    while let [first, tail @ ..] = remaining {
                        if let DECLARED_COLUMN = *first {
                            found = true;
                            break;
                        }
                        remaining = tail;
                    }
                    ::core::assert!(
                        found,
                        "fills! key clause names a column not declared in RelationsItem::KEYS",
                    );
                };
            )+

            &[ $( $column ),+ ]
        };

        fn fill_key(
            &mut $this,
            file: &mut Self::File<'_>,
            words: &mut ::ryo_symbols::intern::types::Dictionary,
            column: ::ryo_relations::catalog::types::Column,
            key: ::ryo_table::table::types::CellWord,
        ) {
            let $worker: &Self::Instruments = $selected;
            let rows=&mut *$this.output;
            let selected = $crate::walk::interface::WalkServicePort::key_ordinal(&$this.binding.1,<Self as $crate::connection::concepts::keyed_fill_item::interface::KeyedFillItemServicePort>::KEYS, column);
            $(
                // Resolve the selector slot and provider metrics at compile time.
                let inventory = const {
                    const ACTIVE: ::ryo_relations::catalog::types::Column = $column;
                    let declared = <Self as $crate::connection::concepts::keyed_fill_item::interface::KeyedFillItemServicePort>::KEYS;
                    let mut keys = declared;
                    let mut count = 0_u64;
                    let mut ordinal = 0_u64;
                    let mut slot = 0_usize;
                    while let [head, tail @ ..] = keys {
                        count += 1;
                        if let ACTIVE = *head {
                            ordinal = count;
                            slot = declared.len() - tail.len();
                        }
                        keys = tail;
                    }
                    (count, ordinal, slot)
                };
                if <usize as ::core::convert::From<_>>::from(selected) == inventory.2 {
                    let ($file, $words, $key, $rows) = (file, words, key, rows);
                    return $worker.measure_component(
                        ::core::concat!(::core::module_path!(), ::core::stringify!(::), ::core::stringify!($item.fill_key)).into(),
                        &[
                            ::instrumentation::MeasurementCount {
                                name: ::core::stringify!(key_count).into(),
                                value: inventory.0.into(),
                            },
                            ::instrumentation::MeasurementCount {
                                name: ::core::stringify!(key_ordinal).into(),
                                value: inventory.1.into(),
                            },
                        ],
                        || { $($body)* },
                    );
                }
            )+
        }
    };
    (@no_duplicate_keys) => {};
    (@no_duplicate_keys $head:expr $( , $tail:expr )*) => {
        $(
            const _: () = {
                const FIRST: ::ryo_relations::catalog::types::Column = $head;
                let second: ::ryo_relations::catalog::types::Column = $tail;
                if let FIRST = second {
                    ::core::panic!("fills! key clause names the same column more than once");
                }
            };
        )*
        $crate::fills!(@no_duplicate_keys $( $tail ),*);
    };
}

/// Emits one `Fillers` trait method for each `Filled` catalog relation.
#[doc(hidden)]
#[macro_export]
macro_rules! filler_method {
    (
        $module:ident item $item:ident, row $row:tt, column $column:tt, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident, form NodeTable $nodes:tt,
        columns $columns:tt
    ) => {};
    (
        $module:ident item $item:ident, row { $( #[$row_doc:meta] )* $row:ident }, column $column:tt,
        expected $expected:tt, class $class:ident, scope $scope:ident, notes $notes:ident,
        form Filled $key:tt, size $size:ident, keys $keys:tt, columns $columns:tt
    ) => {
        /// Writes every row (or one declared key's rows) of this relation for the open file.
        fn $module(
            &self,
            file: &mut Self::File<'_>,
            words: &mut ::ryo_symbols::intern::types::Dictionary,
            demand: &::ryo_operators::prepare::types::Demand,
            rows: &mut impl ::ryo_relations::rows::interface::RowsServicePort<
                ::ryo_relations::catalog::schema::$row,
            >,
        ) -> $crate::connection::types::Fill;
    };
}

/// Implements every `Fillers` relation method as `Fill::Absent(AbsenceCause::NoSuchConstruct)`.
#[doc(hidden)]
#[macro_export]
macro_rules! no_fillers {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( $crate::no_fillers!(@entry $module $row); )* )*
    };
    (@entry syntax_tree $row:ident) => {};
    (@entry syntax_child $row:ident) => {};
    (@entry semantic_syntax $row:ident) => {};
    (@entry semantic_child $row:ident) => {};
    (@entry $module:ident $row:ident) => {
        fn $module(
            &self,
            _file: &mut Self::File<'_>,
            _words: &mut ::ryo_symbols::intern::types::Dictionary,
            _demand: &::ryo_operators::prepare::types::Demand,
            _rows: &mut impl ::ryo_relations::rows::interface::RowsServicePort<::ryo_relations::catalog::schema::$row>,
        ) -> $crate::connection::types::Fill {
            $crate::connection::types::Fill::Absent(::ryo_relations::terms::types::AbsenceCause::NoSuchConstruct)
        }
    };
}

/// Emits one absent `Fillers` method body for a `Filled` catalog relation.
#[doc(hidden)]
#[macro_export]
macro_rules! no_filler {
    (
        $module:ident item $item:ident, row $row:tt, column $column:tt, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident, form NodeTable $nodes:tt,
        columns $columns:tt
    ) => {};
    (
        $module:ident item $item:ident, row { $( #[$row_doc:meta] )* $row:ident }, column $column:tt,
        expected $expected:tt, class $class:ident, scope $scope:ident, notes $notes:ident,
        form Filled $key:tt, size $size:ident, keys $keys:tt, columns $columns:tt
    ) => {
        fn $module(
            &self,
            _file: &mut Self::File<'_>,
            _words: &mut ::ryo_symbols::intern::types::Dictionary,
            _demand: &::ryo_operators::prepare::types::Demand,
            _rows: &mut impl ::ryo_relations::rows::interface::RowsServicePort<
                ::ryo_relations::catalog::schema::$row,
            >,
        ) -> $crate::connection::types::Fill {
            $crate::connection::types::Fill::Absent(
                ::ryo_relations::terms::types::AbsenceCause::NoSuchConstruct,
            )
        }
    };
}
