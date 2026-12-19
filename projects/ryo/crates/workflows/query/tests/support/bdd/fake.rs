//! BDD-suite-specific fakes and builders (`tests/bdd.rs`).
use super::integration;
use super::tables::TestTable;
use ryo_engine::answers::types::AnswerWords;
use ryo_engine::scan::errors::PartialCause;
use ryo_engine::scan::types::{PartialRead, PartialRelation, RuleAnswer};
use ryo_language::author::types::FilePath;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, ExecutableMode, InlineSource, QueryCorpus, QueryDiagnostic,
    QueryHeadingsSelection, QueryLanguage, QueryProjectScope, QueryRule, QuerySourceBody,
    RefusalAttribution, RefusalSelection,
};
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::{HostedRelation, LanguageName};
use ryo_relations::row_writer::types::Missing;
use ryo_ryoql::check::types::{RefusedKind, RefusedQuery};
use ryo_ryoql::query_tokens::types::{Attribution, ByteOffset, QuerySpan, RefusalMessage};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_table::table::types::{CellKind, CellWord, ColumnName, RowCount};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

/// Staged queries for BDD `rows` scenarios without exposing kernel query types to `tests/bdd.rs`.
#[derive(Clone, Debug, Default)]
pub(crate) struct BddRowsQueries(pub(crate) Vec<RyoQlQuery>);

/// Builds a [`RefusalSelection`] returning `attr` when present or defaulting to unspanned.
pub(crate) fn refusal_selection(
    attr: Option<RefusalAttribution>,
) -> RefusalSelection<impl Fn(&RyoQlQuery, &[HostedRelation]) -> RefusalAttribution + Send + Sync> {
    match attr {
        Some(attribution) => {
            RefusalSelection::Custom(move |_: &RyoQlQuery, _: &[HostedRelation]| {
                attribution.clone()
            })
        }
        None => RefusalSelection::Unspanned,
    }
}

/// Builds a [`QueryHeadingsSelection`] serving queued heading outcomes in FIFO order.
pub(crate) fn headings_selection(
    queue: Vec<Result<Vec<ColumnName>, String>>,
) -> QueryHeadingsSelection<
    impl Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync,
> {
    let headings = Mutex::new(VecDeque::from(
        queue
            .into_iter()
            .map(|res| res.map_err(QueryDiagnostic))
            .collect::<Vec<_>>(),
    ));
    QueryHeadingsSelection::Custom(move |_: &RyoQlQuery| {
        headings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .unwrap_or(Ok(Vec::new()))
    })
}

/// Canonical valid `line_count` query.
pub(crate) fn line_count_query() -> Result<RyoQlQuery, String> {
    integration::make_query(
        "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
    )
    .map_err(|err| format!("line_count query parses: {err:?}"))
}

/// Canonical broken query refused by `IntegrationProgramsLoad`.
pub(crate) fn broken_query() -> Result<RyoQlQuery, String> {
    integration::make_query("let broken = ???;")
        .map_err(|err| format!("broken query wraps: {err:?}"))
}

/// Builds a single-rule map keyed by `name`.
pub(crate) fn single_rule_map(
    name: &str,
    query: RyoQlQuery,
) -> Result<BTreeMap<RuleId, QueryRule>, String> {
    let id = integration::rule_id(name).map_err(|err| format!("valid rule id: {err:?}"))?;
    Ok(BTreeMap::from([(id, integration::named_query(query))]))
}

/// Builds a [`FilePath`] from `&str`.
pub(crate) fn file_path(path: &str) -> FilePath {
    FilePath::from(path.to_owned())
}

/// Builds a [`LanguageName`] from `&str`.
pub(crate) fn language_name(name: &str) -> LanguageName {
    LanguageName::from(name.to_owned())
}

/// Builds a [`RowCount`] from `usize`.
pub(crate) fn row_count(count: usize) -> RowCount {
    RowCount::from(count)
}

/// Builds a syntax [`RefusedQuery`] spanning `start..end`.
pub(crate) fn syntax_refusal(message: &str, start: usize, end: usize) -> RefusedQuery {
    RefusedQuery {
        kind: RefusedKind::Syntax,
        message: RefusalMessage::from(message.to_owned()),
        span: QuerySpan {
            start: ByteOffset::from(start),
            end: ByteOffset::from(end),
        },
        origin: Attribution::Unlocated,
    }
}

/// Builds a given-corpus [`BatchQueryRequest`].
pub(crate) fn given_request(
    rules: BTreeMap<RuleId, QueryRule>,
    sources: Vec<(&str, &str)>,
) -> BatchQueryRequest {
    let inline = sources
        .into_iter()
        .map(|(path, text)| InlineSource {
            path: FilePath::from(path.to_owned()),
            source: QuerySourceBody(text.to_owned()),
            permission: ExecutableMode::PosixNotExecutable,
        })
        .collect();
    BatchQueryRequest {
        root: PathBuf::from("/repo"),
        corpus: QueryCorpus::Given(inline),
        overlay: Vec::new(),
        rules,
        file_globs: Vec::new(),
        host_tables: Vec::new(),
        language: QueryLanguage::Recognized,
        project: QueryProjectScope::default(),
    }
}

/// Emits `count` numbered rows for every file.
pub(crate) fn fixed_rows_answer(count: usize) -> RuleAnswer<TestTable> {
    let mut rows = Vec::with_capacity(count);
    for idx in 0_usize..count {
        let val = u64::try_from(idx.saturating_add(1_usize)).unwrap_or(u64::MAX);
        let line = u32::try_from(idx.saturating_add(1_usize)).unwrap_or(u32::MAX);
        rows.push((vec![CellWord::from(val)], line, 1_u32));
    }
    RuleAnswer::Rows {
        rows: TestTable::from_rows(vec![CellKind::Number], rows),
        words: AnswerWords::default(),
        partial: Vec::new(),
    }
}

/// Rejects `a.txt` as syntax-rejected and emits a partial read on other files.
pub(crate) fn syntax_or_partial_answer(path: &str, len: u64) -> RuleAnswer<TestTable> {
    if path == "a.txt" {
        RuleAnswer::SyntaxRejected
    } else {
        RuleAnswer::Rows {
            rows: TestTable::from_rows(
                vec![CellKind::Number],
                vec![(vec![CellWord::from(len)], 1_u32, 1_u32)],
            ),
            words: AnswerWords::default(),
            partial: vec![PartialRead {
                relation: PartialRelation::Catalog(Relation::FilesystemLineCount),
                cause: PartialCause::from("incomplete facts".to_owned()),
                lacking: Missing::Any,
            }],
        }
    }
}
