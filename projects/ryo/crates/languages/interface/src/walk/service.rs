//! Macros expanding per-relation `Fillers` methods, `fills!` items, and `FactSource` fill arms.

impl super::interface::WalkScratch for () {
    #[inline]
    fn reset_after_file(&mut self) {}
}

/// Select the declared fill arm for a key supplied by the reader.
#[derive(Debug)]
pub struct FillKeyService<'i, I: instrumentation::Instruments> {
    /// Worker that requested the keyed relation.
    instruments: &'i I,
}

impl<'i, I: instrumentation::Instruments> FillKeyService<'i, I> {
    /// Borrow the worker for this dispatch.
    #[must_use = "use the bound service to select a keyed fill"]
    pub const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }

    /// Return the one-based arm ordinal for this column, or zero for an undeclared column.
    #[inline]
    #[must_use = "the ordinal selects which provider arm can fill this request"]
    pub fn key_ordinal(
        &self,
        declared: &[crate::Column],
        requested: crate::Column,
    ) -> crate::Count {
        self.instruments.measure_leaf(
            instrumentation::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FillKeyService.key_ordinal)
            )),
            || {
                crate::Count::from(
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
/// Use the `method` arm inside an explicit implementation.
/// Inside `KeyedFillItem`, follow the receiver with `keys(Relation);` and the key
/// clauses. This retains the catalog and duplicate-key checks of the whole-item form.
#[macro_export]
macro_rules! fills {
    (
        method $item:ident, $this:ident, $worker:ident = $selected:expr;
        fn $method:ident($( $arg:ident: $ty:ty ),* $(,)?) $body:block
    ) => {
        fn $method(&$this, $( $arg: $ty ),*) {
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
            |$key_file:ident, $key_words:ident, $key:ident, $key_rows:ident|
            { $($key_body:tt)* }
        )*
    ) => {
        impl<$kit: $crate::Instruments $(, $port: $bound)*> $crate::FillItem for $item<$($borrow,)? $kit $(, $port)*> {
            type Instruments = $kit;
            type File<$lt> = $view;
            type Relation = $relation;

            fn fill(
                &self,
                $file: &mut Self::File<'_>,
                $words: &mut $crate::Dictionary,
                $rows: &mut impl $crate::Rows<<$relation as $crate::RelationsItem>::Row>,
            ) {
                let instruments: &$kit = &self.instruments;
                $crate::fills!(@measure instruments, $item.fill, {
                    $(let $worker = instruments; $(let $owner = self;)?)?
                    $($body)*
                })
            }
        }

        $crate::fills! {
            @keyed $item<$($borrow,)? $kit $(, $port: $bound)*>, $relation;
            $( ($column) |$key_file, $key_words, $key, $key_rows| { $($key_body)* } )*
        }
    };
    (@keyed $item:ident<$($borrow:lifetime,)? $kit:ident $(, $port:ident : $bound:path)*>, $relation:ty;) => {};
    (
        @keyed $item:ident<$($borrow:lifetime,)? $kit:ident $(, $port:ident : $bound:path)*>, $relation:ty;
        $( ($column:expr) |$file:ident, $words:ident, $key:ident, $rows:ident| { $($body:tt)* } )+
    ) => {
        impl<$kit: $crate::Instruments $(, $port: $bound)*> $crate::KeyedFillItem for $item<$($borrow,)? $kit $(, $port)*> {
            $crate::fills! {
                method $item, self, kit = &self.instruments;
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
            &$this,
            file: &mut Self::File<'_>,
            words: &mut $crate::Dictionary,
            column: $crate::Column,
            key: $crate::CellWord,
            rows: &mut impl $crate::Rows<<$relation as $crate::RelationsItem>::Row>,
        ) {
            let $worker: &Self::Instruments = $selected;
            let selected = $crate::walk::service::FillKeyService::new($worker)
                .key_ordinal(<Self as $crate::KeyedFillItem>::KEYS, column);
            $(
                // Resolve the selector slot and provider metrics at compile time.
                let inventory = const {
                    const ACTIVE: $crate::Column = $column;
                    let declared = <Self as $crate::KeyedFillItem>::KEYS;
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
            _words: &mut $crate::Dictionary,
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
            _words: &mut $crate::Dictionary,
            _demand: &$crate::Demand,
            _rows: &mut impl $crate::Rows<$crate::$row>,
        ) -> $crate::Fill {
            $crate::Fill::Absent($crate::AbsenceCause::NoSuchConstruct)
        }
    };
}
