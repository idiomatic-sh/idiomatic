//! Walking a source with the language's walk, for unit tests: element counts, declared key columns,
//! seeded fixed-name dictionaries, and generic `FileVisit` runners.

use ryo_language::FileSources as _;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellKind, CheckedNames, Column, ColumnNumber,
    ColumnSet, Demand, Dictionary, FieldRequest, FileId, FileTree, FileVisit, FrozenDictionary,
    Intern as _, Relation, RelationsItem, SourcePath, TextBytes, TreeRead as _, WalkError,
    WalkRequest, freeze, writer,
};

/// How many elements the file's own tree has in the walk's table: its nodes, then its tokens; the embedded segments follow.
#[must_use = "caller bounds own-tree scans using this count"]
pub(crate) fn walked_own_count(table: &FileTree<crate::fixtures::contract::QuietKit>) -> usize {
    usize::try_from(u32::from(table.own_end())).unwrap_or(usize::MAX)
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
                let place = T::columns()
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
#[must_use = "caller passes this demand to FileFacts::fill"]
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
pub(crate) fn walk_words<W>(
    walk: &W,
) -> Result<Dictionary<crate::fixtures::contract::QuietKit>, ryo_language::FixedNamesError>
where
    W: WalkUseCase<Instruments = crate::fixtures::contract::QuietKit>,
{
    let names = walk.vocabulary().fixed;
    let _checked = CheckedNames::try_from(names.0.as_slice())?;
    let mut base_words = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
        &FrozenDictionary::default(),
    );
    let _empty = base_words.intern(TextBytes::from(&b""[..]));
    for &name in &names.0 {
        let text: &str = name.into();
        let _id = base_words.intern(TextBytes::from(text.as_bytes()));
    }
    let frozen = freeze(base_words);
    Ok(ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
        &frozen,
    ))
}

/// No-op `FileVisit` for tests that only inspect the written `FileTree`.
pub(crate) struct NoopVisit;

impl FileVisit for NoopVisit {
    type Instruments = crate::fixtures::contract::QuietKit;
    fn visit<F>(
        &mut self,
        _file: ryo_language::FileFacts<'_, crate::fixtures::contract::QuietKit, F>,
    ) where
        F: ryo_language::FactSource<Instruments = crate::fixtures::contract::QuietKit>,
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
    table: &mut FileTree<crate::fixtures::contract::QuietKit>,
    scratch: &mut W::Scratch,
    visit: &mut V,
) -> Result<(), WalkError>
where
    W: WalkUseCase<Instruments = crate::fixtures::contract::QuietKit>,
    V: FileVisit<Instruments = crate::fixtures::contract::QuietKit>,
{
    let mut builder = writer(table, W::KIND_COUNT);
    walk.walk(
        WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(0_u32),
            source: ByteSlice::from(bytes),
            fields: FieldRequest::Wanted,
        },
        &mut builder,
        scratch,
        &mut ryo_language::WalkFiles::new(walk, &crate::fixtures::contract::QuietKit).bind(visit),
    )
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
    table: &mut FileTree<crate::fixtures::contract::QuietKit>,
    scratch: &mut W::Scratch,
) -> Result<(), WalkError>
where
    W: WalkUseCase<Instruments = crate::fixtures::contract::QuietKit>,
{
    let mut noop = NoopVisit;
    walked_with(walk, path, bytes, table, scratch, &mut noop)
}

/// Lends the actual worker state to tests that force a partial result between fills.
struct StateVisit<F>(F);

impl<W, F> ryo_language::ParsedVisit<W> for StateVisit<F>
where
    W: ryo_language::Fillers,
    F: for<'f> FnMut(&mut W::File<'f>),
{
    fn visit(&mut self, parsed: ryo_language::ParsedFile<'_, '_, W>) {
        (self.0)(parsed.state);
    }
}

/// Parses a fixture with the linked walk and lends its state before the first fill.
pub(crate) fn with_parsed<W>(walk: &W, source: &str, visit: impl for<'f> FnMut(&mut W::File<'f>))
where
    W: WalkUseCase<Instruments = crate::fixtures::contract::QuietKit>,
    W::Scratch: Default,
{
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut builder = writer(&mut tree, W::KIND_COUNT);
    let result = walk.walk(
        WalkRequest {
            path: SourcePath::from("input.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
        },
        &mut builder,
        &mut W::Scratch::default(),
        &mut StateVisit(visit),
    );
    assert!(result.is_ok(), "fixture walk failed: {result:?}");
}
