//! Macros expanding per-relation `Fillers` methods, `fills!` items, and `FactSource` fill arms.
use super::interface::WalkServicePort;
use crate::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use crate::walk::concepts::walk_provider::types::EmptyScratchReader;
use instrumentation::{Instruments, PointName};
use ryo_relations::catalog::types::Column;
use ryo_table::table::types::Count;

impl<S: WalkServicePort + ?Sized> WalkServicePort for &S {
    fn key_ordinal(&self, declared: &[Column], requested: Column) -> Count {
        (**self).key_ordinal(declared, requested)
    }
}

impl WalkScratchServicePort for EmptyScratchReader {
    #[inline]
    fn reset_after_file(&mut self) {}
}

/// Select the declared fill arm for a key supplied by the reader.
#[derive(Clone, Debug)]
pub(super) struct WalkService<I: Instruments> {
    /// Recorder of the worker that requested the keyed relation.
    instruments: I,
}

impl<I: Instruments> WalkService<I> {
    /// Bind the worker's recorder once for all dispatches.
    #[must_use = "use the bound service to select a keyed fill"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> WalkServicePort for WalkService<I> {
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
        method $item:ident, $self:ident, $worker:ident = $selected:expr;
        fn $method:ident($( $arg:ident: $ty:ty ),* $(,)?) $body:block
    ) => {
        fn $method(&$self, $( $arg: $ty ),*) {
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
        $item:ident<$($borrow:lifetime,)? $kit:ident $(, $port:ident : $bound:path)*> => $relation:ty, file<$lt:lifetime>($view:ty)
        |$file:ident, $words:ident, $rows:ident $(, $worker:ident $(, $owner:ident)?)?|
        { $($body:tt)* }
        $(
            key ($column:expr)
            |$key_file:ident, $key_words:ident, $key:ident, $key_rows:ident $(, $key_owner:ident)?|
            { $($key_body:tt)* }
        )*
    ) => {
        const _: () = {
        /// One monomorphized reader borrowing the item and its selected sink.
        pub(crate) struct BoundReader<'a,Provider,Out,Selector> { binding:(&'a Provider,Selector), output:&'a mut Out }
        impl<'a,Provider,Out,Selector> ::core::convert::From<(&'a Provider,&'a mut Out,Selector)> for BoundReader<'a,Provider,Out,Selector> {
            fn from((provider,output,selector):(&'a Provider,&'a mut Out,Selector))->Self { Self { binding:(provider,selector),output } }
        }
        impl<$($borrow,)? $kit: $crate::Instruments $(, $port: $bound)*> $crate::connection::concepts::fill_binding::interface::FillBindingServicePort for $item<$($borrow,)? $kit $(, $port)*> {
            type Relation = $relation;
            type Instruments = $kit;
            type File<$lt> = $view;
            fn instruments(&self) -> &Self::Instruments { &self.instruments }
            type Reader<'a,Out,Selector> = BoundReader<'a,Self,Out,Selector>
            where Self:'a, Out:$crate::RowsServicePort<<$relation as $crate::RelationsItem>::Row>+'a;
        }
        impl<$($borrow,)? $kit: $crate::Instruments $(, $port: $bound)*,Selector, Out: $crate::RowsServicePort<<$relation as $crate::RelationsItem>::Row>> $crate::connection::concepts::fill_item::interface::FillItemServicePort for BoundReader<'_,$item<$($borrow,)? $kit $(, $port)*>,Out,Selector> {
            type Instruments = $kit;
            type File<$lt> = $view;
            type Provider = $item<$($borrow,)? $kit $(, $port)*>;
            type Relation = $relation;

            fn fill(
                &mut self,
                context: $crate::connection::types::FillContext<'_, Self::File<'_>>,
            ) {
                let $file = context.file;
                let $words = context.words;
                let instruments: &$kit = $crate::connection::concepts::fill_binding::interface::FillBindingServicePort::instruments(self.binding.0);
                let $rows=&mut *self.output;
                $crate::fills!(@measure instruments, $item.fill, {
                    $(let $worker = instruments; $(let $owner = self.binding.0;)?)?
                    $($body)*
                })
            }
        }

        $crate::fills! {
            @keyed $item<$($borrow,)? $kit $(, $port: $bound)*>, $relation;
            $( ($column) |$key_file, $key_words, $key, $key_rows $(, $key_owner)?| { $($key_body)* } )*
        }
        };
    };
    (@bind_keyed $provider:expr, $out:expr, $selector:expr) => {{
        fn bind<'a,B,T,S>(provider:&'a B,out:&'a mut T,selector:&'a S)-><B as $crate::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort>::KeyedReader<'a,T,S>
        where B:$crate::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort,
              S:$crate::walk::interface::WalkServicePort,
              $crate::CatalogMembership: ::core::convert::From<[<B as $crate::connection::concepts::fill_binding::interface::FillBindingServicePort>::Relation; 0]>,
              T:$crate::RowsServicePort<<<B as $crate::connection::concepts::fill_binding::interface::FillBindingServicePort>::Relation as $crate::RelationsItem>::Row> {
            ::core::convert::From::from((provider,out,selector))
        }
        bind($provider,$out,$selector)
    }};
    (@bind $provider:expr, $out:expr) => { $crate::fills!(@bind $provider,$out,()) };
    (@bind $provider:expr, $out:expr, $selector:expr) => {{
        fn bind<'a,B,T,S>(provider:&'a B,out:&'a mut T,selector:S)-><B as $crate::connection::concepts::fill_binding::interface::FillBindingServicePort>::Reader<'a,T,S>
        where B:$crate::connection::concepts::fill_binding::interface::FillBindingServicePort,
              $crate::CatalogMembership: ::core::convert::From<[<B as $crate::connection::concepts::fill_binding::interface::FillBindingServicePort>::Relation; 0]>,
              T:$crate::RowsServicePort<<<B as $crate::connection::concepts::fill_binding::interface::FillBindingServicePort>::Relation as $crate::RelationsItem>::Row> {
            ::core::convert::From::from((provider,out,selector))
        }
        bind($provider,$out,$selector)
    }};
    (@keyed $item:ident<$($borrow:lifetime,)? $kit:ident $(, $port:ident : $bound:path)*>, $relation:ty;) => {};
    (
        @keyed $item:ident<$($borrow:lifetime,)? $kit:ident $(, $port:ident : $bound:path)*>, $relation:ty;
        $( ($column:expr) |$file:ident, $words:ident, $key:ident, $rows:ident $(, $key_owner:ident)?| { $($body:tt)* } )+
    ) => {
        impl<$($borrow,)? $kit: $crate::Instruments $(, $port: $bound)*> $crate::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort for $item<$($borrow,)? $kit $(, $port)*> {
            fn key_columns(&self) -> &'static [$crate::Column] { &[ $( $column ),+ ] }
            type KeyedReader<'a,Out,Selector> = BoundReader<'a,Self,Out,&'a Selector>
            where Self:'a, Out:$crate::RowsServicePort<<$relation as $crate::RelationsItem>::Row>+'a,
                  Selector:$crate::walk::interface::WalkServicePort+'a;
        }
        impl<$($borrow,)? $kit: $crate::Instruments $(, $port: $bound)*,Selector: $crate::walk::interface::WalkServicePort,Out: $crate::RowsServicePort<<$relation as $crate::RelationsItem>::Row>> $crate::connection::concepts::keyed_fill_item::interface::KeyedFillItemServicePort for BoundReader<'_,$item<$($borrow,)? $kit $(, $port)*>,Out,Selector> {
            $crate::fills! {
                method $item, self, kit = $crate::connection::concepts::fill_binding::interface::FillBindingServicePort::instruments(self.binding.0);
                keys($relation);
                $( key($column) |$file, $words, $key, $rows $(, $key_owner)?| { $($body)* } )+
            }
        }
    };
    (
        method $item:ident, $this:ident, $worker:ident = $selected:expr;
        keys($relation:ty);
        $( key($column:expr) |$file:ident, $words:ident, $key:ident, $rows:ident $(, $key_owner:ident)?| { $($body:tt)* } )+
    ) => {
        const KEYS: &'static [$crate::Column] = {
            $crate::fills!(@no_duplicate_keys $( $column ),+);

            $(
                const _: () = {
                    const DECLARED_COLUMN: $crate::Column = $column;
                    let mut remaining = <$relation as $crate::RelationsItem>::KEYS;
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
            context: $crate::connection::types::FillContext<'_, Self::File<'_>>,
            column: $crate::Column,
            key: $crate::CellWord,
        ) {
            let file = context.file;
            let words = context.words;
            let $worker: &Self::Instruments = $selected;
            let rows=&mut *$this.output;
            let selected = $crate::walk::interface::WalkServicePort::key_ordinal(&$this.binding.1,<Self as $crate::connection::concepts::keyed_fill_item::interface::KeyedFillItemServicePort>::KEYS, column);
            $(
                // Resolve the selector slot and provider metrics at compile time.
                let inventory = const {
                    const ACTIVE: $crate::Column = $column;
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
                    $(let $key_owner = $this.binding.0;)?
                    return $worker.measure_component(
                        ::core::concat!(::core::module_path!(), ::core::stringify!(::), ::core::stringify!($item.fill_key)).into(),
                        &[
                            $crate::MeasurementCount {
                                name: ::core::stringify!(key_count).into(),
                                value: inventory.0.into(),
                            },
                            $crate::MeasurementCount {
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
                const FIRST: $crate::Column = $head;
                let second: $crate::Column = $tail;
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
            words: &mut $crate::Dictionary,
            demand: &$crate::Demand,
            rows: &mut impl $crate::RowsServicePort<$crate::$row>,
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
            _words: &mut $crate::Dictionary,
            _demand: &$crate::Demand,
            _rows: &mut impl $crate::RowsServicePort<$crate::$row>,
        ) -> $crate::connection::types::Fill {
            $crate::connection::types::Fill::Absent($crate::AbsenceCause::NoSuchConstruct)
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
            _words: &mut $crate::Dictionary,
            _demand: &$crate::Demand,
            _rows: &mut impl $crate::RowsServicePort<$crate::$row>,
        ) -> $crate::connection::types::Fill {
            $crate::connection::types::Fill::Absent($crate::AbsenceCause::NoSuchConstruct)
        }
    };
}
