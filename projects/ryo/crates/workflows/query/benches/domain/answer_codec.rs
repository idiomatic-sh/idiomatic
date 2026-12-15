//! Replay the `answer_codec` domain service across all four corpora.
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::CorpusFixture;
use instrumentation::Instruments;
use ryo_language::FilePath;
use ryo_plan::lower::types::{RuleId, WrittenText};
use ryo_query::domain::answer_codec::service as answer_codec;
use ryo_query::domain::answer_codec::types::{
    EncodedSlice, ExecutableFlagTag, FileKeySeed, FileModeBits, ReadStateTag, ScopeKeySeed,
    ScopePayload, SeedText, UnreadRecord,
};
use ryo_query::domain::decode::types::{Cell, CellNumber, EmittedColumn, EmittedRow, RowKey, Slot};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::table::types::ColumnName;
use ryo_tree::locate::types::{Line, LineColumn, Place};
use std::marker::PhantomData;

/// Prepared state for [`AnswerCodecReplay`].
pub(crate) struct AnswerCodecState {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
}

/// Replay case for the `answer_codec` domain service.
pub(crate) struct AnswerCodecReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for AnswerCodecReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.answer_codec");
    type Prepared = AnswerCodecState;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = memory::load_corpus(capture)?;
        let expected = memory::expected_lines(capture, "query.answer_codec\t")?;
        Ok(Preparation {
            prepared: AnswerCodecState { fixture },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let mut file_seeds = Vec::new();
        let mut file_key_xor = 0_u8;
        let mut rows = Vec::new();
        let first_rule = state
            .fixture
            .rules
            .first()
            .map_or("r0", |rule| rule.id.as_str());
        let rule_id = RuleId::try_from(WrittenText::from(first_rule.to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        for file in &state.fixture.files {
            let raw = file.bytes();
            let content = answer_codec::digest_bytes(EncodedSlice(&raw));
            let seed = FileKeySeed {
                path: FilePath::from(file.path.clone()),
                mode: FileModeBits::from(0o644_u32),
                executable: ExecutableFlagTag::from(0_u8),
                read_state: ReadStateTag::from(0_u8),
                content,
            };
            let fk = answer_codec::derive_file_key(&seed);
            file_key_xor ^= fk.0[0];
            file_seeds.push(seed);
            let cell = Slot::Value(Cell::Number(CellNumber::from(
                i64::try_from(file.lines).unwrap_or(i64::MAX),
            )));
            rows.push(EmittedRow {
                rule: rule_id.clone(),
                subject: cell.clone(),
                key: RowKey(vec![cell.clone()]),
                place: Place::At {
                    line: Line::from(1_u32),
                    column: LineColumn::from(1_u32),
                },
                columns: vec![EmittedColumn {
                    name: ColumnName::from("lines".to_owned()),
                    value: cell,
                }],
            });
        }
        let scope_key = answer_codec::derive_scope_key(&ScopeKeySeed {
            languages: Vec::new(),
            source_language: SeedText::from("replay_lang"),
            root: SeedText::from("corpus"),
            rules: Vec::new(),
            hosted: Vec::new(),
            project_digest: answer_codec::digest_bytes(EncodedSlice(&[])),
            globs: state
                .fixture
                .globs
                .iter()
                .map(|glob| SeedText::from(glob.as_str()))
                .collect(),
            files: file_seeds,
        });
        let payload = ScopePayload {
            emitted_rows: rows,
            skipped_rules: Vec::new(),
            partial_unknowns: Vec::new(),
            unread_files: vec![UnreadRecord {
                path: FilePath::from("missing.tmp".to_owned()),
                failure: SeedText::from("absent"),
            }],
            observed_entries: Vec::new(),
        };
        let encoded = answer_codec::encode_payload(&payload);
        let decoded = answer_codec::decode_payload(EncodedSlice(&encoded.0))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let roundtrip_ok = decoded == payload;
        Ok(vec![format!(
            "query.answer_codec\tbytes={}\troundtrip={roundtrip_ok}\tkey_head={:02x}{:02x}\tfk={file_key_xor:02x}",
            encoded.0.len(),
            scope_key.0[0],
            scope_key.0[1]
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.answer_codec summary", expected, &rows),
            Err(err) => checks.check("query.answer_codec summary", Err(err)),
        }
    }
}
