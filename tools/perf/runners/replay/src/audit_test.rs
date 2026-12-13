//! The negative control must challenge the actual comparison without weakening the clean run.
use crate::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError, Suite,
};

struct Reader<const MODE: u8>;
const EXACT: u8 = 0;
const LENGTH_ONLY: u8 = 1;
const OMIT: u8 = 2;
const DUPLICATE: u8 = 3;
const PANIC: u8 = 4;
const WRONG_RESULT: u8 = 5;

impl<const MODE: u8> ReplayCase<RecordingKit> for Reader<MODE> {
    const OPERATION: OperationId = OperationId::new("later");
    type Prepared = Vec<u8>;
    type Expected = Vec<u8>;
    type Output<'a> = &'a [u8];

    fn prepare(
        capture: &Capture,
        _kit: RecordingKit,
    ) -> Result<Preparation<Vec<u8>, Vec<u8>>, ReplayError> {
        let bytes = capture.only_input()?;
        Ok(Preparation {
            prepared: bytes.to_vec(),
            expected: bytes.to_vec(),
        })
    }
    fn run(state: &mut Vec<u8>) -> &[u8] {
        if MODE == WRONG_RESULT {
            state.clear();
        }
        state
    }
    fn verify<'a>(expected: &Vec<u8>, actual: &'a [u8], checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        if expected.as_slice() == actual || MODE == LENGTH_ONLY && expected.len() == actual.len() {
            checks.check("completion", Ok(()));
            return;
        }
        assert_ne!(MODE, PANIC, "unexpected reference");
        if MODE == OMIT {
            return;
        }
        checks.check("completion", Err(ReplayError::new("value differs")));
        if MODE == DUPLICATE {
            checks.check("completion", Ok(()));
        }
    }
}

fn audit<const MODE: u8>() -> (bool, String) {
    let mut output = Vec::new();
    let mut suite = Suite::from_args(["--audit"], &mut output).expect("audit");
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/typed-point/case.toml");
    suite.run::<Reader<MODE>>(path).expect("write transcript");
    (
        suite.finish().is_ok(),
        String::from_utf8(output).expect("text transcript"),
    )
}

#[test]
fn one_value_change_proves_comparison_without_emitting_performance_data() {
    let (passed, output) = audit::<EXACT>();
    assert!(passed, "{output}");
    assert!(
        output.contains("CHECK\tPASS\tlater\taudit.wrong-answer\tsample=1 rejected=completion")
    );
    assert!(!output.contains("REPLAY\t"));
    assert_eq!(output.matches("audit.wrong-answer").count(), 1);
}

#[test]
fn length_only_comparison_accepts_the_mutation_and_fails_the_audit() {
    let (passed, output) = audit::<LENGTH_ONLY>();
    assert!(!passed);
    assert!(output.contains("verifier accepted the wrong answer"));
}

#[test]
fn verifier_must_report_the_original_decisions_once_without_panicking() {
    for (passed, output) in [audit::<OMIT>(), audit::<DUPLICATE>(), audit::<PANIC>()] {
        assert!(!passed);
        assert!(
            output.contains("CHECK\tFAIL\tlater\taudit.wrong-answer"),
            "{output}"
        );
    }
}

#[test]
fn failed_baseline_cannot_supply_negative_evidence() {
    let (passed, output) = audit::<WRONG_RESULT>();
    assert!(!passed);
    assert!(output.contains("FAIL\tlater\toracle.completion"));
    assert!(!output.contains("audit.wrong-answer"));
}

#[test]
fn nested_sequences_preserve_cardinality_and_skip_empty_prefixes() {
    let mut values = vec![vec![], vec![8_u32]];
    crate::Counterexample::<()>::change(&mut values).expect("editable row");
    assert_eq!(values, [vec![], vec![9]]);
    values.clear();
    crate::Counterexample::<()>::change(&mut values).expect("spurious result row");
    assert_eq!(values, [Vec::<u32>::new()]);
    let mut scalar = Vec::<u32>::new();
    assert!(crate::Counterexample::<()>::change(&mut scalar).is_err());
}

#[test]
fn absent_answer_becomes_an_observable_present_value() {
    let mut value: Option<String> = None;
    crate::Counterexample::<()>::change(&mut value).expect("change presence");
    assert_eq!(value.as_deref(), Some(""));
}
