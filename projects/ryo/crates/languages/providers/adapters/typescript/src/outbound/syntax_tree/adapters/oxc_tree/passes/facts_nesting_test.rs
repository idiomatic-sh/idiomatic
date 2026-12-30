//! Unit tests for the LUT-accelerated TypeScript lexical delimiter nesting guard.

use super::super::types::SourceText;
use super::facts_nesting::{
    self, CLASS_CLOSE, CLASS_DQUOTE, CLASS_OPEN, CLASS_OTHER, CLASS_RBRACE, CLASS_SLASH,
    CLASS_SQUOTE, CLASS_TICK, MAX_DELIMITER_NESTING_DEPTH, NestingCheck, SourceByte,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_language::{ByteSpan, Offset};

/// Scenarios exercised on `facts_nesting`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Every 8-bit byte maps to its exact expected lexical byte class.
    CodeClassTable,
    /// Delimiters inside comments, strings, and templates do not trigger overflow.
    IgnoresDelimitersInLiteralsAndComments,
    /// Overflow in code and template interpolations reports exact spans.
    DetectsOverflowSpans,
}

type Input = Scenario;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("code_class_table_matches_every_byte_value"),
        word: Word::Succeeds,
        input: || Scenario::CodeClassTable,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("ignores_delimiters_in_comments_strings_and_templates"),
        word: Word::Succeeds,
        input: || Scenario::IgnoresDelimitersInLiteralsAndComments,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("detects_overflow_in_code_and_template_interpolation"),
        word: Word::Succeeds,
        input: || Scenario::DetectsOverflowSpans,
        expect: Expect::Value("ok"),
    },
];

fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::CodeClassTable => {
            for byte in 0_u8..=u8::MAX {
                let expected = match byte {
                    b'(' | b'[' | b'{' => CLASS_OPEN,
                    b')' | b']' => CLASS_CLOSE,
                    b'}' => CLASS_RBRACE,
                    b'/' => CLASS_SLASH,
                    b'\'' => CLASS_SQUOTE,
                    b'"' => CLASS_DQUOTE,
                    b'`' => CLASS_TICK,
                    _ => CLASS_OTHER,
                };
                assert_eq!(
                    facts_nesting::code_class(SourceByte(byte)),
                    expected,
                    "CODE_CLASS mismatch for byte {byte:#04x}"
                );
            }
        }
        Scenario::IgnoresDelimitersInLiteralsAndComments => {
            let opens = "(".repeat(MAX_DELIMITER_NESTING_DEPTH + 64_usize);
            let source = format!(
                "// {opens}\n/* ** {opens} **/\nconst single = '{opens}\\'{opens}';\nconst dbl = \"{opens}\\\"{opens}\";\nconst tmpl = `{opens}${{(1 + 2)}}{opens}`;\n"
            );
            assert_eq!(
                facts_nesting::check_delimiter_nesting(SourceText(&source)),
                NestingCheck::Safe,
                "delimiters inside comments, strings, and templates must not trigger overflow"
            );
        }
        Scenario::DetectsOverflowSpans => {
            let over = MAX_DELIMITER_NESTING_DEPTH + 1_usize;
            let code_source = format!("{}{}", "(".repeat(over), ")".repeat(over));
            let expected_code = u32::try_from(MAX_DELIMITER_NESTING_DEPTH).unwrap_or(u32::MAX);
            assert_eq!(
                facts_nesting::check_delimiter_nesting(SourceText(&code_source)),
                NestingCheck::ExceededAt(ByteSpan {
                    start: Offset::from(expected_code),
                    end: Offset::from(expected_code + 1_u32),
                }),
                "overflow in code must report the exact 1-byte delimiter span"
            );

            let tmpl_prefix = "`${".repeat(MAX_DELIMITER_NESTING_DEPTH);
            let tmpl_source = format!("{tmpl_prefix}`${{1}}`");
            let expected_tmpl = u32::try_from(tmpl_prefix.len() + 1_usize).unwrap_or(u32::MAX);
            assert_eq!(
                facts_nesting::check_delimiter_nesting(SourceText(&tmpl_source)),
                NestingCheck::ExceededAt(ByteSpan {
                    start: Offset::from(expected_tmpl),
                    end: Offset::from(expected_tmpl + 2_u32),
                }),
                "overflow at template interpolation must report the exact 2-byte `${{` span"
            );
        }
    }
    "ok"
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
