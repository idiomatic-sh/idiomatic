//! Compare each public answer with the independent reference response.
use ryo_relations::{
    CatalogService, DescriptionService, catalog::interface::Catalog as _,
    catalog::types::RelationLookup, description::interface::Description as _,
};
use ryo_replay::{Capture, ReplayError};
use std::path::Path;

#[test]
fn captured_catalog_columns_match() -> Result<(), ReplayError> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/catalog/django");
    let capture = Capture::load(&Capture::manifest(&root))?;
    let read = |name: &str| {
        str::from_utf8(capture.file(name)?)
            .map_err(|error| ReplayError::new(format!("{name}: {error}")))
    };
    let requests = read("requests.capture")?;
    let expected = read("columns.capture")?;
    let descriptors = read("descriptors.capture")?;
    assert_eq!(requests.lines().count(), 1024);
    assert_eq!(requests.lines().count(), expected.lines().count());
    assert_eq!(requests.lines().count(), descriptors.lines().count());
    for ((name, columns), descriptor) in requests
        .lines()
        .zip(expected.lines())
        .zip(descriptors.lines())
    {
        let RelationLookup::Found(relation) = CatalogService.relation_named(name.into()) else {
            return Err(ReplayError::new(format!(
                "missing captured relation {name}"
            )));
        };
        assert_eq!(<&str>::from(CatalogService.name(relation)), name);
        assert_eq!(
            format!(
                "{:?}\t{:?}",
                DescriptionService.class_of(relation),
                CatalogService.scope_of(relation)
            ),
            descriptor,
            "reference descriptor differs for {name}"
        );
        let actual = CatalogService.columns(relation).iter().map(|&column| {
            assert_eq!(CatalogService.relation_of(column), relation);
            <&str>::from(CatalogService.column_name(column))
        });
        assert!(
            actual.eq(columns.split(',')),
            "reference columns differ for {name}"
        );
    }
    Ok(())
}

/// These bounds are part of the public vocabulary used by external language crates.
#[test]
fn closed_vocabularies_iterate_both_ways_and_lend_their_static_names() {
    use ryo_relations::terms::types::{
        DeclarationKind, DependencyKind, DependencyOrigin, MappingKind, ParameterKind, ValueKind,
    };
    use std::iter::FusedIterator;
    use strum::IntoEnumIterator;

    fn vocabulary<T, Iter>()
    where
        T: IntoEnumIterator<Iterator = Iter>,
        Iter: DoubleEndedIterator<Item = T> + FusedIterator,
        &'static str: for<'a> From<&'a T>,
    {
        let forward: Vec<&str> = T::iter().map(|word| <&str>::from(&word)).collect();
        let reverse = T::iter().rev().map(|word| <&str>::from(&word));
        assert!(
            forward.len() >= 2,
            "each declared vocabulary has at least two words"
        );
        assert!(forward.into_iter().rev().eq(reverse));
    }
    vocabulary::<DeclarationKind, ryo_relations::terms::types::DeclarationKindIter>();
    vocabulary::<DependencyKind, ryo_relations::terms::types::DependencyKindIter>();
    vocabulary::<DependencyOrigin, ryo_relations::terms::types::DependencyOriginIter>();
    vocabulary::<MappingKind, ryo_relations::terms::types::MappingKindIter>();
    vocabulary::<ParameterKind, ryo_relations::terms::types::ParameterKindIter>();
    vocabulary::<ValueKind, ryo_relations::terms::types::ValueKindIter>();
}

/// Every declared wire word agrees with the frozen build-139 ID and spelling and its enrolled vocabulary.
#[test]
fn all_declared_words_round_trip_through_their_original_blocks() {
    use ryo_relations::{
        TermsService,
        terms::interface::{Term, Terms as _},
        terms::types::{
            DeclarationKind, DeclaredTerm, DependencyKind, DependencyOrigin, MappingKind,
            ParameterKind, SymbolMeaning, ValueKind, Wordness,
        },
    };
    use strum::IntoEnumIterator;

    fn check_block<T>(base: u32, declared: &mut impl Iterator<Item = DeclaredTerm>)
    where
        T: Term + IntoEnumIterator,
        &'static str: From<T>,
    {
        use ryo_relations::catalog::interface::CatalogServicePort as _;
        use ryo_relations::terms::interface::TermsServicePort as _;
        let mut spellings = ryo_relations::factory::new(instrumentation::Off)
            .terms()
            .words_of(T::BLOCK)
            .into_iter();
        for (offset, word) in T::iter().enumerate() {
            let ordinal = u32::try_from(offset).expect("a closed vocabulary fits its wire block");
            let expected_symbol = (base + ordinal).into();
            let expected_text: &'static str = word.into();
            let entry = declared.next().expect("expected a declared word");
            assert_eq!(entry.symbol, expected_symbol, "{expected_text}");
            assert_eq!(entry.text, expected_text.into());
            assert_eq!(TermsService.term_symbol(word), expected_symbol);
            assert_eq!(TermsService.is_term(expected_symbol), Wordness::Term);
            assert_eq!(
                TermsService.symbol_meaning(expected_symbol),
                SymbolMeaning::Word(expected_text.into()),
                "wrong decoder entry for {expected_text}"
            );
            assert_eq!(spellings.next(), Some(expected_text.into()));
        }
        assert!(spellings.next().is_none(), "unexpected word in block");
    }
    // Build 139 produced these IDs and spellings using its own six enumerations and wire table.
    let original = include_str!("../../fixtures/catalog/django/declared-terms.capture");
    let mut listing = TermsService.declared_terms();
    for entry in original.lines() {
        let (wire, name) = entry.split_once('\t').expect("wire ID and spelling");
        let wire: u32 = wire.parse().expect("decimal wire ID");
        let actual = listing.next().expect("missing build-139 vocabulary entry");
        assert_eq!(u32::from(actual.symbol), wire);
        assert_eq!(<&str>::from(actual.text), name);
        assert_eq!(
            TermsService.symbol_meaning(actual.symbol),
            SymbolMeaning::Word(name.into())
        );
    }
    assert!(
        listing.next().is_none(),
        "extra entry relative to build 139"
    );
    let mut declared = TermsService.declared_terms();
    check_block::<DeclarationKind>(0xffff_0000, &mut declared);
    check_block::<ParameterKind>(0xffff_0100, &mut declared);
    check_block::<ValueKind>(0xffff_0200, &mut declared);
    check_block::<MappingKind>(0xffff_0300, &mut declared);
    check_block::<DependencyKind>(0xffff_0400, &mut declared);
    check_block::<DependencyOrigin>(0xffff_0600, &mut declared);
    assert!(
        declared.next().is_none(),
        "unexpected additional declared term"
    );
}

/// The ordinary contract target checks the same answers and repeated borrows.
#[test]
fn columns_answer_a_static_slice() {
    let mut observed = 0_usize;
    crate::catalog::catalog_workloads(|workload| {
        workload();
        observed += 1;
    });
    assert_eq!(observed, 2, "the heap probe must run both operations");
    for &relation in CatalogService.all() {
        let first = std::hint::black_box(CatalogService.columns(relation));
        assert!(std::ptr::eq(first, CatalogService.columns(relation)));
    }
}
