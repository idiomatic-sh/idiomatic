//! Macros expanding per-relation `Fillers` methods, `fills!` items, and `FactSource` fill arms.

use crate::connection::concepts::filler_writer::interface::{
    FillDispatch, FillItem, FillRows, KeyedFillItem,
};
use crate::connection::types::{Fill, FillExtent};
use instrumentation::Instruments;
use ryo_operators::Demand;
use ryo_relations::{Catalog, CatalogMembership, RelationsItem, Rows};
use ryo_symbols::Dictionary;

impl super::interface::WalkScratch for () {
    #[inline]
    fn reset_after_file(&mut self) {}
}

/// Dispatch catalog relations and select keyed arms on the registered worker.
#[derive(Clone, Copy, Debug)]
pub struct FillService<I, C, P = ()> {
    /// Selected relation readers for this provider.
    readers: P,
    /// Resolves catalog ordinals in the same schema as this worker.
    catalog: C,
    /// Recorder chosen for the registered walk and its relation readers.
    instruments: I,
}

impl<I: Instruments, C: Catalog> FillService<I, C> {
    /// Bind the worker for all dispatches.
    #[must_use = "use the bound service to select a keyed fill"]
    pub const fn new(catalog: C, instruments: I) -> Self {
        Self::with_readers(catalog, instruments, ())
    }
}

impl<I: Instruments, C: Catalog, P> FillService<I, C, P> {
    /// Bind the provider's readers once, alongside its catalog and recorder.
    #[must_use = "use the bound worker for whole and keyed fills"]
    pub const fn with_readers(catalog: C, instruments: I, readers: P) -> Self {
        Self {
            readers,
            catalog,
            instruments,
        }
    }
}

impl<Worker: Instruments, C: Catalog, P> FillDispatch for FillService<Worker, C, P> {
    fn filled<I>(
        &self,
        file: &mut I::File<'_>,
        words: &mut Dictionary<I::Instruments>,
        demand: &Demand,
        rows: &mut impl Rows<<I::Relation as RelationsItem>::Row>,
    ) -> Fill
    where
        I: FillItem,
        Self: FillRows<I>,
        CatalogMembership: From<[I::Relation; 0]>,
    {
        self.fill(file, words, rows);
        Fill::Written(match demand {
            Demand::Columns(_) | Demand::Exists => FillExtent::Asked,
            Demand::Key { .. } => FillExtent::Whole,
        })
    }

    fn filled_keyed<I>(
        &self,
        file: &mut I::File<'_>,
        words: &mut Dictionary<I::Instruments>,
        demand: &Demand,
        rows: &mut impl Rows<<I::Relation as RelationsItem>::Row>,
    ) -> Fill
    where
        I: FillItem,
        Self: KeyedFillItem<I>,
        CatalogMembership: From<[I::Relation; 0]>,
    {
        match demand {
            Demand::Key { column, key } => {
                let relation_columns = self.catalog.columns(I::Relation::relation());
                let matched = match usize::try_from(u32::from(*column)) {
                    Ok(ordinal) => relation_columns
                        .get(ordinal)
                        .copied()
                        .filter(|col| <Self as KeyedFillItem<I>>::KEYS.contains(col)),
                    Err(_) => None,
                };
                if let Some(col) = matched {
                    self.fill_key(file, words, col, *key, rows);
                    Fill::Written(FillExtent::Asked)
                } else {
                    self.fill(file, words, rows);
                    Fill::Written(FillExtent::Whole)
                }
            }
            Demand::Columns(_) | Demand::Exists => {
                self.fill(file, words, rows);
                Fill::Written(FillExtent::Asked)
            }
        }
    }

    type Recorder = Worker;
    type Readers = P;

    fn readers(&self) -> &P {
        &self.readers
    }

    fn instruments(&self) -> &Worker {
        &self.instruments
    }

    // Keep the original keyed-selector point stable across worker migration.
    #[inline]
    fn key_ordinal(
        &self,
        declared: &[ryo_relations::Column],
        requested: ryo_relations::Column,
    ) -> ryo_table::Count {
        self.instruments.measure_leaf(
            instrumentation::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FillKeyService.key_ordinal)
            )),
            || {
                ryo_table::Count::from(
                    declared
                        .iter()
                        .position(|column| *column == requested)
                        .map_or(0_usize, |index| index + 1_usize),
                )
            },
        )
    }
}

/// Derive the worker contract from the same relation list that emits the provider methods.
/// A provider that declares a keyed item must supply its keyed implementation as well.
#[macro_export]
macro_rules! require_fill_rows {
    ($( $reader:ident, $operation:path { $( $module:ident: $relation:ident => $item:path; )* } )*) => {
        /// All typed readers needed by this language's walk.
        trait ProviderRelations<I: $crate::Instruments>: $crate::FillDispatch<Recorder = I>
            $($(+ $crate::$reader<$item>)*)* {}

        impl<I: $crate::Instruments, D> ProviderRelations<I> for D
        where
            D: $crate::FillDispatch<Recorder = I> $($(+ $crate::$reader<$item>)*)* {}
    };
}

/// Declares how a language fills one catalog relation from its per-file state.
///
/// For an item generic over its worker, declare a view with `Item<I> => Relation, file('f, View<'f, I>)`.
/// The `walk(Walk<I>)` shorthand projects the registered walk's file type.
/// Add `readers(name: Port)` before the body parameters to borrow the selected
/// readers through a provider-owned interface in both whole and keyed bodies.
/// An optional instrument parameter on the item
/// lets the walk lend a typed, construction-bound reader to its fillers through the file view.
/// This parameter is omitted from the measured item name. An optional fourth binding after
/// `rows` lends the same worker kit to services called by this filler.
///
/// Expands to an implementation of `FillItem`, and when one or more `key(...)` clauses are
/// present, an implementation of `KeyedFillItem` whose key columns are verified at compile time
/// against `<Relation as RelationsItem>::KEYS`. The `method` form instruments a provider-local
/// fill trait over its own borrowed file view using the same composition-root kit and point identity.
/// Use `method Item, kit;` to borrow that kit inside the method body.
#[macro_export]
macro_rules! fills {
    (
        method $item:ident $(, $worker:ident)? $(=> $view:ident)?;
        fn $method:ident($( $arg:ident: $ty:ty ),* $(,)?) $body:block
    ) => {
        fn $method(&self, $( $arg: $ty ),*) {
            let instruments = &self.instruments;
            $(let $worker = instruments;)?
            $(let $view = self;)?
            $crate::fills!(@measure instruments, $item.$method, $body)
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
        $item:ident $(<$kit:ident>)? => $relation:ty, walk ($walk:ty) $($body:tt)*
    ) => {
        $crate::fills!(@item $item $(<$kit>)? => $relation,
            <$walk as $crate::Fillers>::Instruments,
            file('f, <$walk as $crate::Fillers>::File<'f>) $($body)*);
    };
    (
        $item:ident<$kit:ident> => $relation:ty, file($life:lifetime, $view:ty) $($body:tt)*
    ) => {
        $crate::fills!(@item $item<$kit> => $relation, $kit, file($life, $view) $($body)*);
    };
    (
        @item $item:ident $(<$kit:ident>)? => $relation:ty, $dictionary:ty, file($life:lifetime, $view:ty)
        $(readers($readers:ident: $port:path))?
        |$file:ident, $words:ident, $rows:ident $(, $worker:ident)?|
        { $($body:tt)* }
        $(
            key ($column:expr)
            |$key_file:ident, $key_words:ident, $key:ident, $key_rows:ident|
            { $($key_body:tt)* }
        )*
    ) => {
        impl $(<$kit: $crate::Instruments>)? $crate::FillItem for $item $(<$kit>)? {
            type File<$life> = $view;
            type Instruments = $dictionary;
            type Relation = $relation;
        }

        impl<Recorder: $crate::Instruments, Registry: $crate::Catalog, SelectedReaders $(: $port)? $(, $kit: $crate::Instruments)?>
            $crate::FillRows<$item $(<$kit>)?> for $crate::FillService<Recorder, Registry, SelectedReaders>
        {
            fn fill(
                &self,
                $file: &mut <$item $(<$kit>)? as $crate::FillItem>::File<'_>,
                $words: &mut $crate::Dictionary<$dictionary>,
                $rows: &mut impl $crate::Rows<<$relation as $crate::RelationsItem>::Row>,
            ) {
                let instruments = $crate::FillDispatch::instruments(self);
                $(let $readers = $crate::FillDispatch::readers(self);)?
                $crate::fills!(@measure instruments, $item.fill, {
                    $(let $worker = instruments;)?
                    $($body)*
                })
            }
        }

        $crate::fills! {
            @keyed $item $(<$kit>)?, $relation, $dictionary; $(readers($readers: $port))?;
            $( ($column) |$key_file, $key_words, $key, $key_rows| { $($key_body)* } )*
        }
    };
    (@keyed $item:ident $(<$kit:ident>)?, $relation:ty, $dictionary:ty; $(readers($readers:ident: $port:path))?;) => {};
    (
        @keyed $item:ident $(<$kit:ident>)?, $relation:ty, $dictionary:ty; $(readers($readers:ident: $port:path))?;
        $( ($column:expr) |$file:ident, $words:ident, $key:ident, $rows:ident| { $($body:tt)* } )+
    ) => {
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

        impl<Recorder: $crate::Instruments, Registry: $crate::Catalog, SelectedReaders $(: $port)? $(, $kit: $crate::Instruments)?>
            $crate::KeyedFillItem<$item $(<$kit>)?> for $crate::FillService<Recorder, Registry, SelectedReaders>
        {
            const KEYS: &'static [$crate::Column] = &[ $( $column ),+ ];

            fn fill_key(
                &self,
                file: &mut <$item $(<$kit>)? as $crate::FillItem>::File<'_>,
                words: &mut $crate::Dictionary<$dictionary>,
                column: $crate::Column,
                key: $crate::CellWord,
                rows: &mut impl $crate::Rows<<$relation as $crate::RelationsItem>::Row>,
            ) {
                const DECLARED_KEYS: &[$crate::Column] = &[$( $column ),+];
                let instruments = $crate::FillDispatch::instruments(self);
                $(let $readers = $crate::FillDispatch::readers(self);)?
                let selected = $crate::FillDispatch::key_ordinal(self, DECLARED_KEYS, column);
                $(
                    // Resolve the selector slot and provider metrics at compile time.
                    let inventory = const {
                        const ACTIVE: $crate::Column = $column;
                        let declared = DECLARED_KEYS;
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
                        return instruments.measure_component(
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
            words: &mut $crate::Dictionary<Self::Instruments>,
            demand: &$crate::Demand,
            rows: &mut impl $crate::Rows<$crate::$row>,
        ) -> $crate::Fill;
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
            _words: &mut $crate::Dictionary<Self::Instruments>,
            _demand: &$crate::Demand,
            _rows: &mut impl $crate::Rows<$crate::$row>,
        ) -> $crate::Fill {
            $crate::Fill::Absent($crate::AbsenceCause::NoSuchConstruct)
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
            _words: &mut $crate::Dictionary<Self::Instruments>,
            _demand: &$crate::Demand,
            _rows: &mut impl $crate::Rows<$crate::$row>,
        ) -> $crate::Fill {
            $crate::Fill::Absent($crate::AbsenceCause::NoSuchConstruct)
        }
    };
}
