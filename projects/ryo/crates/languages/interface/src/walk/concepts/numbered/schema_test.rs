//! Registration rejects invalid names before selecting the symbol table.
use super::schema::CheckedVocabulary;
use super::service_test;
use super::service_test::{DuplicateFixedWalk, EmptyFixedWalk, SpelledWalk};
use crate::author::errors::FixedNamesError;
use crate::author::types::FixedWord;
use crate::author::types_test::author_fixture;
use crate::walk::concepts::walk_factory::interface::WalkFactoryServicePort as _;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{TextBytes, TextId};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn construction_keeps_the_worker_that_supplied_the_vocabulary() {
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    let workers = move || {
        let _previous = observed.fetch_add(1, Ordering::Relaxed);
        SpelledWalk
    };
    let dictionaries = crate::author::types_test::fixture_symbols::new(Off);
    let worker = workers.worker();
    let walk = CheckedVocabulary::try_from((
        worker,
        dictionaries.clone(),
        crate::author::factory::new,
        &Off,
    ))
    .expect("unique vocabulary");
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let layer = dictionaries.layer(&walk.base);
    // Registration reserves slot zero for empty text before the one declared spelling.
    assert_eq!(u64::from(dictionaries.count(&layer)), 2);
    for (slot, spelling) in (0_u32..).zip(["", "alpha"]) {
        assert_eq!(
            dictionaries.text(&layer, TextId::from(slot)),
            TextBytes::from(spelling.as_bytes())
        );
    }
    assert_eq!(
        walk.vocabulary.fixed.0,
        [ryo_table::table::types::NameText::from("alpha")]
    );
}

#[test]
fn a_language_whose_fixed_names_repeat_is_refused_at_link() {
    let selected = Cell::new(false);
    let result = service_test::numbered(
        || DuplicateFixedWalk,
        crate::author::types_test::fixture_symbols::new(Off),
        || {
            selected.set(true);
            crate::author::concepts::token_words::factory::new(author_fixture::table(), Off)
        },
        Off,
        crate::author::types_test::fixture_trees::new(Off),
    );
    assert!(!selected.get(), "invalid grammar must not select a table");
    assert_eq!(
        result.err(),
        Some(FixedNamesError::Twice {
            first: FixedWord::from(0_u32),
            again: FixedWord::from(2_u32),
        }),
        "duplicate fixed names are refused with Twice"
    );
}

#[test]
fn a_vocabulary_that_states_a_fixed_name_twice_is_refused_naming_it() {
    let result = service_test::numbered(
        || DuplicateFixedWalk,
        crate::author::types_test::fixture_symbols::new(Off),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::author::types_test::fixture_trees::new(Off),
    );
    assert_eq!(
        result.err().map(|error| error.to_string()),
        Some("the fixed name at place 2 is stated before, at place 0".to_owned()),
        "duplicate fixed name prints build 139 error text"
    );
}

#[test]
fn an_empty_fixed_name_is_refused_at_link() {
    let selected = Cell::new(false);
    let result = service_test::numbered(
        || EmptyFixedWalk,
        crate::author::types_test::fixture_symbols::new(Off),
        || {
            selected.set(true);
            crate::author::concepts::token_words::factory::new(author_fixture::table(), Off)
        },
        Off,
        crate::author::types_test::fixture_trees::new(Off),
    );
    assert!(!selected.get(), "invalid grammar must not select a table");
    assert_eq!(
        result.err(),
        Some(FixedNamesError::Empty {
            place: FixedWord::from(1_u32),
        }),
        "empty fixed name is refused with Empty"
    );
}
