//! Shared contract cases and runner for [`QueryUseCase`] implementations.
use super::super::errors::QueryError;
use super::super::interface::QueryUseCase;
use super::super::types::BatchQueryRequest as QueryRequest;
use super::super::types::{
    QueryCell, QueryColumn, QueryLanguage, QueryNumber, QueryReport, QueryRoundTally, QueryRow,
    QuerySlot,
};
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_plan::lower::errors::WrittenText;
use ryo_relations::description::types::LanguageName;
use ryo_table::table::types::ColumnName;
use ryo_tree::locate::types::{Line, LineColumn, Place};

/// Shared contract cases every [`QueryUseCase`] implementation must honor.
pub(crate) const CASES: &[Case<QueryRequest, QueryReport, QueryError>] = &[
    Case {
        name: CaseName("valid in-memory query emits sorted rows"),
        word: Word::Succeeds,
        input: || super::single_rule_request(vec![("a.txt", "hello")]),
        expect: Expect::Value(|| QueryReport {
            rows: vec![QueryRow {
                rule_id: super::rule_id(WrittenText::from("r1".to_owned())),
                subject: QuerySlot::Value(QueryCell::Number(QueryNumber(5_i64))),
                dedup_key: vec![QuerySlot::Value(QueryCell::Number(QueryNumber(5_i64)))],
                location: Place::At {
                    line: Line::from(1_u32),
                    column: LineColumn::from(1_u32),
                },
                values: vec![QueryColumn {
                    name: ColumnName::from("lines".to_owned()),
                    value: QuerySlot::Value(QueryCell::Number(QueryNumber(5_i64))),
                }],
            }],
            skipped: Vec::new(),
            unknowns: Vec::new(),
            unread: Vec::new(),
            round_tally: QueryRoundTally {
                calls: QueryNumber(1_i64),
                requests: QueryNumber(1_i64),
                programs: QueryNumber(1_i64),
                bindings: QueryNumber(1_i64),
                sources: QueryNumber(1_i64),
                parses: QueryNumber(1_i64),
                evaluated: QueryNumber(1_i64),
                ..QueryRoundTally::default()
            },
        }),
    },
    Case {
        name: CaseName("unknown source language is refused"),
        word: Word::Refuses,
        input: || {
            let mut req = super::single_rule_request(vec![("a.txt", "hi")]);
            req.language = QueryLanguage::Named(LanguageName::from("unknown".to_owned()));
            req
        },
        expect: Expect::Error(|| QueryError::SourceLanguage {
            name: LanguageName::from("unknown".to_owned()),
        }),
    },
];

/// Runs `request` through the supplied `subject` implementation.
pub(crate) fn check(
    subject: &impl QueryUseCase,
    request: QueryRequest,
) -> Result<QueryReport, QueryError> {
    subject.query(request)
}
