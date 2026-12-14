//! The `format_syntax` service's cases: flag characters fed in order until one is no flag, and the spelling of the flags kept.

use super::interface::FormatSyntax as _;
use super::interface::FormatSyntaxServicePort;
use super::service::FormatSyntaxService;
use super::types::{FlagRecognition, FormatCharacter, FormatFlags};
use crate::cases::{Case, CaseName, Expect, Word, run};

/// The characters after a `%`, fed to the flag grammar in order.
type Input = &'static str;
/// How many characters the grammar consumed as flags, and the canonical spelling of the flags it kept.
type Value = (usize, &'static str);
/// Reading flags is never refused.
type Failure = ();

/// The rows of this concept's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("no_flag_consumes_nothing"),
        word: Word::Succeeds,
        input: || "d",
        expect: Expect::Value((0, "")),
    },
    Case {
        name: CaseName("flags_are_spelled_in_ascii_order"),
        word: Word::Succeeds,
        input: || "0-+ #d",
        expect: Expect::Value((5, " #+-0")),
    },
    Case {
        name: CaseName("a_repeated_flag_is_kept_once"),
        word: Word::Succeeds,
        input: || "++-d",
        expect: Expect::Value((3, "+-")),
    },
    Case {
        name: CaseName("the_first_non_flag_stops_the_flags"),
        word: Word::Succeeds,
        input: || "#5-d",
        expect: Expect::Value((1, "#")),
    },
];

/// Feeds the input's characters to the flag grammar until one is no flag, then spells the flags kept.
fn subject(input: Input) -> (usize, &'static str) {
    let mut flags = FormatFlags::default();
    let mut consumed = 0;
    for character in input.chars() {
        if FormatSyntaxService.insert_flag(&mut flags, FormatCharacter(character))
            == FlagRecognition::Other
        {
            break;
        }
        consumed += 1;
    }
    (consumed, FormatSyntaxService.flag_text(flags).0)
}

/// Check the worker projection on a single string expression.
fn check(service: &impl FormatSyntaxServicePort) {
    crate::fixtures::syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = crate::fixtures::contracts::projection_words();
        let mut memo = crate::domain::model_names::types::FixedWords::default();
        let id = crate::fixtures::syntax_files::literal_id(file);

        let mut rows = crate::fixtures::contracts::Projected::default();
        let outcomes = || std::iter::once(super::types::PercentOutcome { id, parsed: None });
        service.parse_rows(file, outcomes(), &mut words, &mut memo, &mut rows);
        assert_eq!(rows.rows.len(), 1);
        let mut fields = crate::fixtures::contracts::Projected::default();
        service.field_rows(file, outcomes(), &mut words, &mut memo, &mut fields);
        assert_eq!(fields.rows.len(), 0);
        assert_eq!(
            rows.rows[0].id,
            crate::fixtures::contracts::node(u32::from(id))
        );
        assert_eq!(rows.partial, 0);
    });
}

#[test]
fn succeeds() {
    crate::fixtures::contracts::projection_point::<ryo_language::FormatParse>(
        "ryo_python::domain::format_syntax::service::PercentWriter.parse_rows",
        "format_parse",
        ryo_language::FillExtent::Whole,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/format_parse/input.py"),
        )],
    );
    crate::fixtures::contracts::projection_point::<ryo_language::FormatField>(
        "ryo_python::domain::format_syntax::service::PercentWriter.field_rows",
        "format_field",
        ryo_language::FillExtent::Whole,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/format_field/input.py"),
        )],
    );
    check(&super::factory::new(
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
