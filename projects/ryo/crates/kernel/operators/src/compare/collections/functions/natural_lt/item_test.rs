//! Historical natural-order boundaries and corpus laws at the shipped expression boundary.
use crate::compare::service_test::registration::test::ScalarCase;
use crate::compare::types::Function;
use crate::compare::types::FunctionItems;
use crate::compare::types::NaturalKey;
use instrumentation::recording::Recorder;
use std::cmp::Ordering;

const SOURCE: &str = "crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/ordering/item_test.rs";

fn order(left: &str, right: &str) -> Ordering {
    NaturalKey(left).cmp(&NaturalKey(right))
}

const LESS: &[(&str, &str)] = &[
    ("item2", "item10"),
    ("item2a", "item10"),
    ("item1", "item1a"),
    ("x01", "x010"),
    ("x02", "x1"),
    ("x001", "x01"),
    ("A2", "a1"),
    ("a9", "a٩"),
    ("aé", "aΩ"),
    ("1 2", "12"),
    ("1a", "1b"),
];

const EQUAL: &[(&str, &str)] = &[
    ("a1", "a 1"),
    ("a\u{2003}1", "a1"),
    ("", " \t"),
    ("1 2", "1  2"),
];

const CORPUS: &[&str] = &[
    "", " ", "0", "00", "01", "1", "1 2", "12", "2", "10", "a", "a1", "a 1", "a01", "a1a", "a2",
    "A1", "é", "e\u{301}", "٩",
];

#[test]
fn natural_order_corpus_and_laws() {
    crate::cases::check(
        SOURCE,
        "natural_order_reads_digit_runs_as_numbers",
        &true,
        &order("item2", "item10").is_lt(),
    );
    crate::cases::check(
        SOURCE,
        "natural_order_never_orders_a_number_and_a_text",
        &true,
        &order("2", "item10").is_lt(),
    );
    let less = LESS
        .iter()
        .filter(|(left, right)| {
            order(left, right) == Ordering::Less && order(right, left) == Ordering::Greater
        })
        .count();
    crate::cases::check(
        SOURCE,
        "numeric_runs_padding_boundaries_and_unicode_are_ordered",
        &LESS.len(),
        &less,
    );
    let equal = EQUAL
        .iter()
        .filter(|(left, right)| order(left, right) == Ordering::Equal)
        .count();
    crate::cases::check(
        SOURCE,
        "equivalent_whitespace_is_equal",
        &EQUAL.len(),
        &equal,
    );
    let long = "9".repeat(4096);
    let longer = format!("1{}", "0".repeat(4096));
    let edges = [order(&long, &longer), order("é", "e\u{301}")];
    crate::cases::check(
        SOURCE,
        "very_long_runs_and_combining_marks_are_ordered",
        &[Ordering::Less, Ordering::Greater],
        &edges,
    );
    for left in CORPUS {
        for right in CORPUS {
            assert_eq!(order(left, right), order(right, left).reverse());
            for last in CORPUS {
                if order(left, right).is_le() && order(right, last).is_le() {
                    assert!(order(left, last).is_le());
                }
                if order(left, right).is_eq() {
                    assert_eq!(order(left, last), order(right, last));
                }
            }
        }
    }
    crate::cases::check(
        SOURCE,
        "antisymmetry_and_transitivity_hold_over_a_corpus",
        &20,
        &CORPUS.len(),
    );
}

#[test]
fn function_contract() {
    let kit = Recorder::default();
    crate::cases::check_function(
        &super::factory::new(kit.clone()),
        &crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &kit), kit.clone()),
        &kit,
        Function::NaturalLess,
        &ScalarCase::Predicate {
            right: b"node10",
            accepted: &[b"node2"],
            rejected: &[b"node11"],
        },
    );
}
