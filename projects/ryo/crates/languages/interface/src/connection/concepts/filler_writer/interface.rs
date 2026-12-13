//! Typed relation operations bound to the worker selected by the provider root.

use crate::connection::types::Fill;
use instrumentation::Instruments;
use ryo_operators::Demand;
use ryo_relations::{CatalogMembership, Column, RelationsItem, Rows};
use ryo_symbols::Dictionary;
use ryo_table::{CellWord, Count};

/// Dispatch on the worker bound when the provider is built.
pub trait FillDispatch {
    /// Worker that owns the provider's measurements.
    type Recorder: Instruments;
    /// Readers selected at the provider's composition root.
    type Readers;
    /// Borrow the same readers on whole and keyed fills.
    fn readers(&self) -> &Self::Readers;
    /// Recorder used by generated item methods.
    fn instruments(&self) -> &Self::Recorder;
    /// Return the one-based ordinal of the requested key, or zero when absent.
    fn key_ordinal(&self, declared: &[Column], requested: Column) -> Count;

    /// Write the full relation, preserving the requested extent.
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
        CatalogMembership: From<[I::Relation; 0]>;

    /// Runs a `KeyedFillItem`, dispatching to `fill_key` when `demand` names a declared key.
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
        CatalogMembership: From<[I::Relation; 0]>;
}

/// Collection-member item implemented by `fills!` for a whole-relation filler.
pub trait FillItem
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Catalog relation filled by this item.
    type Relation: RelationsItem;

    /// Recorder type used by the dictionary for this file.
    type Instruments: Instruments;
    /// Borrowed view read by this relation, independent of the registered walk.
    type File<'f>;
}

/// Worker operation for a single typed relation.
pub trait FillRows<Item: FillItem>
where
    CatalogMembership: From<[Item::Relation; 0]>,
{
    /// Writes every row of this relation for the open file.
    fn fill(
        &self,
        file: &mut Item::File<'_>,
        words: &mut Dictionary<Item::Instruments>,
        rows: &mut impl Rows<<Item::Relation as RelationsItem>::Row>,
    );
}

/// Collection-member item implemented by `fills!` when one or more key clauses are present.
pub trait KeyedFillItem<Item: FillItem>: FillRows<Item>
where
    CatalogMembership: From<[Item::Relation; 0]>,
{
    /// Columns for which this item provides a dedicated keyed fill body.
    const KEYS: &'static [Column];

    /// Writes only the rows whose `column` equals `key`.
    fn fill_key(
        &self,
        file: &mut Item::File<'_>,
        words: &mut Dictionary<Item::Instruments>,
        column: Column,
        key: CellWord,
        rows: &mut impl Rows<<Item::Relation as RelationsItem>::Row>,
    );
}
