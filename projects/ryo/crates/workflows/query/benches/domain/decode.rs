//! Replay the `decode` domain service across all four corpora.

use crate::fake_store::TestTable as ReplayAnswers;
use crate::outbound::corpus::memory::{CorpusFixture, expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_engine::AnswerWords;
use ryo_language::FilePath;
use ryo_operators::StepNumber;
use ryo_plan::lower::types::{EmitSubject, PlanEmit, RuleId, WrittenText};
use ryo_query::domain::decode::service::{
    append_cross_file_extras, decode_empty_answer, decode_rows_answer, decode_syntax_rejected,
    project_rows,
};
use ryo_query::domain::decode::types::{QueryPlurality, RowLimit};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::table::{
    schema::{ColumnNumber, Shape},
    types::{CellKind, CellWord, ColumnName, ShapeColumn},
};
use std::marker::PhantomData;

/// Prepared state for [`DecodeReplay`].
pub(crate) struct DecodeState {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
}

/// Replay case for the `decode` domain service.
pub(crate) struct DecodeReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for DecodeReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.decode");
    type Prepared = DecodeState;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.decode\t")?;
        Ok(Preparation {
            prepared: DecodeState { fixture },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let rule = RuleId::try_from(WrittenText::from("decode_rule".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let emit = PlanEmit {
            step: StepNumber::from(0_usize),
            subject: EmitSubject::from("lines".to_owned()),
            key: vec![ColumnName::from("lines".to_owned())],
            subject_column: ColumnNumber::from(0_u32),
        };
        let shape = Shape::from(vec![ShapeColumn {
            name: ColumnName::from("lines".to_owned()),
            kind: CellKind::Number,
        }]);
        let words = AnswerWords::new();
        let mut all_rows = Vec::new();
        let mut skipped_total = 0_usize;
        for file in &state.fixture.files {
            let path = FilePath::from(file.path.clone());
            let answers = ReplayAnswers {
                kinds: vec![CellKind::Number],
                rows: vec![(
                    vec![CellWord::from(
                        u64::try_from(file.lines).unwrap_or(u64::MAX),
                    )],
                    1_u32,
                    1_u32,
                )],
                index: Vec::new(),
            };
            let mut decoded =
                decode_rows_answer(&rule, &path, &emit, &shape, &answers, &words, &[]);
            append_cross_file_extras(&rule, &[], &[], &mut decoded);
            all_rows.extend(decoded.rows);
            let empty = decode_empty_answer(&rule, &path, &[]);
            skipped_total += empty.skipped.len();
        }
        let syntax = decode_syntax_rejected(&rule, &FilePath::from("bad.src".to_owned()));
        skipped_total += syntax.skipped.len();
        let projected = project_rows(
            &[vec![ColumnName::from("lines".to_owned())]],
            &all_rows,
            RowLimit::from(2_usize),
            QueryPlurality::One,
        );
        Ok(vec![format!(
            "query.decode\temitted={}\tprojected={}\tcols={}\tskipped={skipped_total}",
            all_rows.len(),
            projected.rows.len(),
            projected.columns.len(),
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.decode summary", expected, &rows),
            Err(err) => checks.check("query.decode summary", Err(err)),
        }
    }
}
