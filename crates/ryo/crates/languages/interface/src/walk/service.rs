//! Macros expanding per-relation `Fillers` methods, `fills!` items, and `FactSource` fill arms.

/// Declares how a language fills one catalog relation from its per-file state.
///
/// Expands to an implementation of `FillItem`, and when one or more `key(...)` clauses are
/// present, an implementation of `KeyedFillItem` whose key columns are verified at compile time
/// against `<Relation as RelationsItem>::KEYS`.
#[macro_export]
macro_rules! fills {
    (
        $item:ident => $relation:ty, walk ($walk:ty)
        |$file:ident, $words:ident, $rows:ident|
        { $($body:tt)* }
        $(
            key ($column:expr)
            |$key_file:ident, $key_words:ident, $key:ident, $key_rows:ident|
            { $($key_body:tt)* }
        )*
    ) => {
        impl $crate::FillItem for $item {
            type Walk = $walk;
            type Relation = $relation;

            fn fill(
                $file: &mut <$walk as $crate::Fillers>::File<'_>,
                $words: &mut $crate::Dictionary,
                $rows: &mut impl $crate::Rows<<$relation as $crate::RelationsItem>::Row>,
            ) {
                $($body)*
            }
        }

        $crate::fills! {
            @keyed $item, $relation, $walk;
            $( ($column) |$key_file, $key_words, $key, $key_rows| { $($key_body)* } )*
        }
    };
    (@keyed $item:ident, $relation:ty, $walk:ty;) => {};
    (
        @keyed $item:ident, $relation:ty, $walk:ty;
        $( ($column:expr) |$file:ident, $words:ident, $key:ident, $rows:ident| { $($body:tt)* } )+
    ) => {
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

        impl $crate::KeyedFillItem for $item {
            const KEYS: &'static [$crate::Column] = &[ $( $column ),+ ];

            fn fill_key(
                file: &mut <$walk as $crate::Fillers>::File<'_>,
                words: &mut $crate::Dictionary,
                column: $crate::Column,
                key: $crate::CellWord,
                rows: &mut impl $crate::Rows<<$relation as $crate::RelationsItem>::Row>,
            ) {
                $(
                    if column == $column {
                        let ($file, $words, $key, $rows) = (file, words, key, rows);
                        $($body)*
                        return;
                    }
                )+
            }
        }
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
            file: &mut Self::File<'_>,
            words: &mut ::ryo_symbols::Dictionary,
            demand: &::ryo_operators::Demand,
            rows: &mut impl ::ryo_relations::Rows<::ryo_relations::$module::$row>,
        ) -> $crate::connection::types::Fill;
    };
}

/// Implements every `Fillers` relation method as `Fill::Absent(AbsenceCause::NoSuchConstruct)`.
#[doc(hidden)]
#[macro_export]
macro_rules! no_fillers {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!($crate::no_filler, $module); )* )*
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
            _file: &mut Self::File<'_>,
            _words: &mut ::ryo_symbols::Dictionary,
            _demand: &::ryo_operators::Demand,
            _rows: &mut impl ::ryo_relations::Rows<::ryo_relations::$module::$row>,
        ) -> $crate::connection::types::Fill {
            $crate::connection::types::Fill::Absent(::ryo_relations::AbsenceCause::NoSuchConstruct)
        }
    };
}

/// Emits one dispatch branch inside `FileSource::answered` for a `Filled` catalog relation.
#[doc(hidden)]
#[macro_export]
macro_rules! fill_arm {
    (
        $module:ident, $walk:ident, $file:ident, $relation:ident, $demand:ident, $words:ident, $out:ident
        item $item:ident, row $row:tt, column $column:tt, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident, form NodeTable $nodes:tt,
        columns $columns:tt
    ) => {};
    (
        $module:ident, $walk:ident, $file:ident, $relation:ident, $demand:ident, $words:ident, $out:ident
        item $item:ident, row $row:tt, column $column:tt, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident, form Filled $key:tt,
        size $size:ident, keys $keys:tt,
        columns { $( $( #[$col_doc:meta] )* $field:ident $col_variant:ident : $ty:ty => $kind:ident $(($convert:path))? ; )* }
    ) => {
        if $relation == ::ryo_relations::Relation::$item {
            type Item = ::ryo_relations::$module::$item;
            const WIDTH: usize = [ $( stringify!($field) ),* ].len();
            return $crate::connection::concepts::filler_writer::service::run_fill::<Item, _, WIDTH>(
                $out,
                |writer| $walk::$module($file, $words, $demand, writer),
            );
        }
    };
}
