//! Walking a source with the language's walk, for unit tests: element counts, declared key columns,
//! seeded fixed-name dictionaries, and generic `ParsedVisitServicePort` runners.

use crate::fixtures::contract::QuietKit;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellKind, CheckedNames, Column, ColumnNumber,
    ColumnSet, Demand, Dictionary, FieldRequest, FileColumns, FileId, FrozenDictionary, Relation,
    RelationsItem, SourcePath, TextBytes, WalkError, WalkRequest,
};

/// How many elements the file's own tree has in the walk's table: its nodes, then its tokens; the embedded segments follow.
#[must_use = "caller bounds own-tree scans using this count"]
pub(crate) fn walked_own_count(table: &FileColumns) -> usize {
    usize::try_from(u32::from(ryo_language::FileSummary::from(table).own_end)).unwrap_or(usize::MAX)
}

/// The key columns the catalog declares of a relation, in its order: each with its place in a row and what it holds.
#[must_use = "caller tests keyed fill against these declared key columns"]
pub(crate) fn declared_keys(relation: Relation) -> Vec<(Column, usize, CellKind)> {
    /// Extracts `(Column, index, CellKind)` for a single `RelationsItem` type.
    fn of_item<T>(wrap: impl Fn(T::Column) -> Column) -> Vec<(Column, usize, CellKind)>
    where
        T: RelationsItem,
        ryo_language::CatalogMembership: From<[T; 0]>,
    {
        T::KEYS
            .iter()
            .filter_map(|key| {
                let place = T::TYPED_COLUMNS
                    .iter()
                    .position(|column| wrap(*column) == *key)?;
                let kind = T::kinds().get(place)?;
                Some((*key, place, *kind))
            })
            .collect()
    }
    if relation == Relation::BindingRead {
        of_item::<ryo_language::BindingRead>(Column::BindingRead)
    } else if relation == Relation::BindingShadow {
        of_item::<ryo_language::BindingShadow>(Column::BindingShadow)
    } else if relation == Relation::ConstantKey {
        of_item::<ryo_language::ConstantKey>(Column::ConstantKey)
    } else if relation == Relation::ExpressionShape {
        of_item::<ryo_language::ExpressionShape>(Column::ExpressionShape)
    } else if relation == Relation::ExpressionType {
        of_item::<ryo_language::ExpressionType>(Column::ExpressionType)
    } else if relation == Relation::Function {
        of_item::<ryo_language::Function>(Column::Function)
    } else if relation == Relation::Inherits {
        of_item::<ryo_language::Inherits>(Column::Inherits)
    } else if relation == Relation::LookupScope {
        of_item::<ryo_language::LookupScope>(Column::LookupScope)
    } else if relation == Relation::RawFormatSegment {
        of_item::<ryo_language::RawFormatSegment>(Column::RawFormatSegment)
    } else if relation == Relation::Reference {
        of_item::<ryo_language::Reference>(Column::Reference)
    } else if relation == Relation::Resolves {
        of_item::<ryo_language::Resolves>(Column::Resolves)
    } else if relation == Relation::Scope {
        of_item::<ryo_language::Scope>(Column::Scope)
    } else if relation == Relation::TokenLink {
        of_item::<ryo_language::TokenLink>(Column::TokenLink)
    } else {
        Vec::new()
    }
}

/// Builds a `Demand` asking for every column of `relation`.
#[must_use = "caller passes this demand to FactSource::fill"]
pub(crate) fn whole_demand(relation: Relation) -> Demand {
    let count = CatalogService.kinds(relation).len();
    let cols: Box<[ColumnNumber]> = (0..count)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols))
}

/// A worker's words for the files `walk` lends, seeded with the language's fixed vocabulary names.
///
/// # Errors
///
/// Returns `FixedNamesError` if the language's fixed names are duplicated or empty.
pub(crate) fn walk_words<W>(walk: &W) -> Result<Dictionary, ryo_language::FixedNamesError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let names = walk.vocabulary().fixed;
    let _checked = CheckedNames::try_from(names.0.as_slice())?;
    let dictionaries = ryo_language::testing::dictionaries::factory::new(QuietKit);
    let mut base_words =
        ryo_language::Dictionaries::layer(&dictionaries, &FrozenDictionary::default());
    let _empty = ryo_language::Dictionaries::intern(
        &dictionaries,
        &mut base_words,
        TextBytes::from(&b""[..]),
    );
    for &name in &names.0 {
        let text: &str = name.into();
        let _id = ryo_language::Dictionaries::intern(
            &dictionaries,
            &mut base_words,
            TextBytes::from(text.as_bytes()),
        );
    }
    let frozen = ryo_language::Dictionaries::freeze(&dictionaries, base_words);
    Ok(ryo_language::Dictionaries::layer(&dictionaries, &frozen))
}

/// No-op `ParsedVisitServicePort` for tests that only inspect the written `FileColumns`.
pub(crate) struct NoopVisit;

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for NoopVisit
{
    fn visit<'file>(&mut self, _file: ryo_language::ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
    }
}

/// Walks `bytes` with `walk` as file 0 and hands the lent file to `visit`.
///
/// # Errors
///
/// Returns `WalkError` if the language refuses to walk the file.
pub(crate) fn walked_with<W, V>(
    walk: &W,
    path: &str,
    bytes: &[u8],
    table: &mut impl ryo_language::TreeRead,
    scratch: &mut W::Scratch,
    visit: &mut V,
) -> Result<(), WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
    V: ryo_language::ParsedVisitServicePort<W>,
{
    let builder = ryo_language::TreeRead::writer(table, W::KIND_COUNT);
    ryo_language::walk::factory::new(walk, &mut *builder, scratch, visit).walk(WalkRequest {
        path: SourcePath::from(path),
        file: FileId::from(0_u32),
        source: ByteSlice::from(bytes),
        fields: FieldRequest::Wanted,
    })
}

/// Walks `bytes` with `walk` as file 0 without filling any relations.
///
/// # Errors
///
/// Returns `WalkError` if the language refuses to walk the file.
pub(crate) fn walked<W>(
    walk: &W,
    path: &str,
    bytes: &[u8],
    table: &mut impl ryo_language::TreeRead,
    scratch: &mut W::Scratch,
) -> Result<(), WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let mut noop = NoopVisit;
    walked_with(walk, path, bytes, table, scratch, &mut noop)
}
