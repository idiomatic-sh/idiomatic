//! Original comparison operands use the typed expression evaluator with build-139 verdicts.
#![cfg(test)]
use super::fixtures::{Unread, Worker};
use crate::compare::concepts::binding::service_test::PureBinder;
use crate::compare::interface::CompareServicePort as _;
use crate::compare::service_test::comparators::fixtures::PureComparison;
use crate::compare::types::Comparator;
use crate::compare::types::Function;
use crate::compare::types::PlanConstant;
use crate::compare::types::PlanExpression;
use crate::compare::types::PlanNumber;
use crate::compare::types::PredicateOutcome;
use crate::compare::types::SourceColumns;
use crate::compare::types::{Membership, Scalar};
use crate::file_resources::interface::FileResourcesServicePort as _;
use Cell::{Flag, Text, Whole};
use Comparator::{Equal, Greater, GreaterOrEqual, Less, NotEqual};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::{CellKind, CellWord, DirectSlice, RowNumber};

/// Original operand type before the caller interns and binds it.
#[derive(Clone, Copy)]
pub(super) enum Cell<'a> {
    /// Original spelling.
    Text(&'a str),
    /// Signed whole number.
    Whole(i64),
    /// Boolean cell.
    Flag(bool),
}
pub(super) fn operand(cell: Cell<'_>, worker: &mut Worker<impl InternServicePort>) -> Scalar {
    match cell {
        Text(text) => Scalar::Value(
            CellKind::Symbol,
            u64::from(u32::from(worker.intern_word(text.as_bytes().into()))).into(),
        ),
        Whole(number) => Scalar::Value(CellKind::Number, number.cast_unsigned().into()),
        Flag(state) => Scalar::Value(CellKind::Flag, u64::from(state).into()),
    }
}
pub(super) fn verdict(expr: &Scalar, worker: &mut Worker<impl InternServicePort>) -> bool {
    PureComparison(crate::compare::factory::new(
        crate::run_factory::native_evaluation(&Off),
        Off,
    ))
    .selected_pure::<Unread>(expr, &[], &[], worker)
    .expect("valid scalar operands")
        == PredicateOutcome::Holds
}

const EQUALITY: &str = "crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/equality/item_test.rs";
const ORDERING: &str = "crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/ordering/item_test.rs";
const MEMBERSHIP: &str = "crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/membership/item_test.rs";
/// Source file, case, operation, typed operands and build-139 verdict.
type Example = (
    &'static str,
    &'static str,
    Comparator,
    Cell<'static>,
    Cell<'static>,
    bool,
);
/// Every historical ordinary equality and ordering operand in the signed item fixtures.
const EXAMPLES: &[Example] = &[
    (
        EQUALITY,
        "equal_text_is_equal",
        Equal,
        Text("a"),
        Text("a"),
        true,
    ),
    (
        EQUALITY,
        "unlike_values_are_not_equal",
        Equal,
        Whole(1),
        Text("1"),
        true,
    ),
    (
        EQUALITY,
        "not_equal_holds_for_unlike_values",
        NotEqual,
        Whole(1),
        Whole(2),
        true,
    ),
    (
        EQUALITY,
        "a_lowered_flag_is_equal_to_false",
        Equal,
        Flag(false),
        Text("false"),
        true,
    ),
    (
        EQUALITY,
        "a_raised_flag_is_not_equal_to_false",
        Equal,
        Text("false"),
        Flag(true),
        false,
    ),
    (
        ORDERING,
        "greater_than_holds",
        Greater,
        Whole(5),
        Whole(4),
        true,
    ),
    (
        ORDERING,
        "a_number_and_a_text_are_never_ordered",
        Less,
        Whole(5),
        Text("9"),
        true,
    ),
    (
        ORDERING,
        "texts_are_ordered_byte_by_byte",
        Less,
        Text("crates/a"),
        Text("crates/b"),
        true,
    ),
    (
        ORDERING,
        "a_text_is_not_less_than_itself",
        Less,
        Text("same"),
        Text("same"),
        false,
    ),
    (
        ORDERING,
        "a_text_is_at_least_itself",
        GreaterOrEqual,
        Text("same"),
        Text("same"),
        true,
    ),
    (
        ORDERING,
        "a_longer_text_is_greater_than_its_prefix",
        Greater,
        Text("ab"),
        Text("a"),
        true,
    ),
    (
        ORDERING,
        "ordinary_order_reads_the_same_texts_byte_by_byte",
        Less,
        Text("item2"),
        Text("item10"),
        false,
    ),
];
#[test]
fn original_equality_order_and_membership() {
    let mut worker = Worker::empty(crate::kernel_fixture::symbols(Off));
    for &(source, label, op, left, right, expected) in EXAMPLES {
        let expr = Scalar::Compare(
            op,
            Box::new(operand(left, &mut worker)),
            Box::new(operand(right, &mut worker)),
        );
        crate::cases::check(source, label, &expected, &verdict(&expr, &mut worker));
    }
    for (label, left, right, negated) in [
        ("a_member_is_in", Text("a"), Text("a"), false),
        ("not_in_holds_for_a_stranger", Whole(2), Whole(1), true),
    ] {
        let expr = Scalar::Member(
            Box::new(operand(left, &mut worker)),
            vec![operand(right, &mut worker)],
            if negated {
                Membership::Outside
            } else {
                Membership::Inside
            },
        );
        crate::cases::check(MEMBERSHIP, label, &true, &verdict(&expr, &mut worker));
    }
}

#[test]
fn integer_successor_crosses_the_whole_number_range() {
    let mut worker = Worker::empty(crate::kernel_fixture::symbols(Off));
    let mut observations = Vec::new();
    for (number, text) in [
        (i64::MAX, "9223372036854775808"),
        (i64::MIN, "-9223372036854775807"),
    ] {
        for (left, right) in [
            (Whole(number), Text(text)),
            (Text(text), Whole(number)),
            (Whole(number), Whole(number)),
        ] {
            let expr = Scalar::Call(
                Function::IntegerSuccessor,
                vec![operand(left, &mut worker), operand(right, &mut worker)],
            );
            observations.push(verdict(&expr, &mut worker));
        }
    }
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/numeric_values/service_test.rs",
        "integer_successor_crosses_the_whole_number_range",
        &[true, false, false, true, false, false].as_slice(),
        &observations.as_slice(),
    );
}

/// A column whose original captured words are selected by the actual row ordinal.
#[derive(Clone, Copy)]
struct Words<'a>(&'a [CellWord]);
impl ColumnReadServicePort for Words<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.0[usize::try_from(u32::from(row)).expect("fixture ordinal fits")]
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}

#[test]
fn compares_with_the_current_rows_pattern() {
    const SOURCE: &str = "crates/ryo/crates/operators/src/domain/comparing/service_test.rs";
    let mut worker = Worker::empty(crate::kernel_fixture::symbols(Off));
    let [main, glob_m, glob_o, bracket] = ["main", "m*", "o*", "["].map(|text| {
        CellWord::from(u64::from(u32::from(
            worker.intern_word(text.as_bytes().into()),
        )))
    });
    let column = |index: u32| Scalar::Column(0.into(), index.into(), CellKind::Symbol);
    let dynamic = Scalar::Call(Function::GlobAny, vec![column(0), column(1)]);
    let names = [main, main];
    let patterns = [glob_m, glob_o];
    let rows = [SourceColumns(vec![Words(&names), Words(&patterns)])];
    let verdicts = [0_u32, 1].map(|row| {
        PureComparison(crate::compare::factory::new(
            crate::run_factory::native_evaluation(&Off),
            Off,
        ))
        .selected_pure(&dynamic, &rows, &[row.into()], &mut worker)
        .expect("valid glob")
            == PredicateOutcome::Holds
    });
    crate::cases::check(
        SOURCE,
        "a_pattern_read_from_a_row_can_change_between_rows",
        &[true, false],
        &verdicts,
    );
    let invalid = Scalar::Call(Function::Matches, vec![column(0), column(0)]);
    let invalid_column = [bracket];
    let refused = matches!(
        PureComparison(crate::compare::factory::new(
            crate::run_factory::native_evaluation(&Off),
            Off
        ))
        .selected_pure(
            &invalid,
            &[SourceColumns(vec![Words(&invalid_column)])],
            &[0.into()],
            &mut worker
        ),
        Err(crate::operator_catalog::errors::OperatorFault::InvalidPattern(_))
    );
    crate::cases::check(
        SOURCE,
        "a_pattern_that_does_not_compile_fails_the_comparison",
        &true,
        &refused,
    );
}

#[test]
fn compares_a_fixed_name_to_the_original_three_rows() {
    const SOURCE: &str =
        "crates/ryo/crates/operators/src/domain/comparing/service_test/names_test.rs";
    let mut worker = Worker::empty(crate::kernel_fixture::symbols(Off));
    let words = ["main", "maiX", "other"].map(|text| {
        CellWord::from(u64::from(u32::from(
            worker.intern_word(text.as_bytes().into()),
        )))
    });
    let rows = [SourceColumns(vec![Words(&words)])];
    let counts = [Equal, NotEqual].map(|op| {
        let expr = Scalar::Compare(
            op,
            Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
            Box::new(operand(Text("main"), &mut worker)),
        );
        (0..3_u32)
            .filter(|row| {
                PureComparison(crate::compare::factory::new(
                    crate::run_factory::native_evaluation(&Off),
                    Off,
                ))
                .selected_pure(&expr, &rows, &[(*row).into()], &mut worker)
                .expect("valid name row")
                    == PredicateOutcome::Holds
            })
            .count()
    });
    crate::cases::check(
        SOURCE,
        "a_name_equal_to_a_text_is_told_by_its_hash",
        &[1, 2],
        &counts,
    );
}

#[test]
fn a_number_the_query_wrote_is_that_number() {
    let mut worker = Worker::empty(crate::kernel_fixture::symbols(Off));
    let authored = PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(7.into())));
    let bound = PureBinder::new(
        crate::kernel_fixture::symbols(Off),
        crate::compare::factory::new(crate::run_factory::native_evaluation(&Off), Off),
    )
    .bind_pure(
        &authored,
        &[],
        std::iter::empty(),
        worker.symbols(),
        &mut None,
    )
    .expect("literal number binds");
    let value = PureComparison(crate::compare::factory::new(
        crate::run_factory::native_evaluation(&Off),
        Off,
    ))
    .projected_pure::<Unread>(&bound, &[], &[], &mut worker)
    .expect("literal number projects");
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/operands/service_test.rs",
        "a_number_the_query_wrote_is_that_number",
        &7_u64,
        &u64::from(value),
    );
}

/// Original `float_text_gte` uses stored text on both sides; numeric coercion is a different function.
#[test]
fn finite_text_keeps_the_original_cell_domains() {
    let mut worker = Worker::empty(crate::kernel_fixture::symbols(Off));
    let compare = crate::compare::factory::new(crate::run_factory::native_evaluation(&Off), Off);
    for (left, right, expected) in [
        (Text("2"), Text("1"), true),
        (Whole(2), Text("1"), false),
        (Text("2"), Whole(1), false),
        (Whole(2), Whole(1), false),
    ] {
        let dynamic = Scalar::Call(
            Function::FloatTextGreaterOrEqual,
            vec![operand(left, &mut worker), operand(right, &mut worker)],
        );
        assert_eq!(verdict(&dynamic, &mut worker), expected);
        if let Text(spelling) = right {
            let fixed = compare
                .bind(
                    Function::FloatTextGreaterOrEqual,
                    spelling.as_bytes().into(),
                )
                .expect("valid literal");
            assert_eq!(
                verdict(
                    &Scalar::Test(
                        fixed,
                        Box::new(operand(left, &mut worker)),
                        crate::compare::types::AnswerScope::Shared
                    ),
                    &mut worker
                ),
                expected
            );
        }
    }
}
