// tastemaker-ignore[idiomatic.arch/file-length]: the adapter spec places one schemas.rs per adapter: every conversion between the core's types and the SDK's is in it, the request, the placed rows, the params, the report with its typed cells and the errors, each beside the others it shares the SDK's types with.
//! The shape of the data this adapter does not control: the core's request becomes the SDK's, and the SDK's report and
//! errors become the core's. Each refusal of a conversion is the port's own error.

use std::collections::BTreeMap;

use ryo::query::{
    CaseSource, Cell, CellNode, ClosedInventory, ColumnName as SdkColumnName, Corpus as Reads,
    CorpusListing, ExecutablePermission, FieldRequirement, FilePath, FlagState,
    GivenProjectInventory, Glob, GlobSchema, HostCell, HostColumnName, HostKind, HostNumber,
    HostRelation, HostRelationName, HostRow, HostText, HostedColumn, LintError, LinterCache,
    NamedQuery, NodeFile, Offset, OperatorDescription, ParameterCell, ParameterName,
    ParameterNumber, ParameterNumbers, ParameterTable, ParameterText, ParameterValue, PathList,
    ProjectAuthorityInputs, ProjectInventoryCompleteness, ProjectSearchScope, QueryApplicability,
    QueryReport, QueryRequest, QueryTextSchema, RelationDescription, RelationReading,
    RepositorySource, RuleId, RuleIdSchema, RyoQlQuery, Slot, SourceLanguage, SourceText,
    ValidateError,
};

use super::constants::{PLACED, PLACED_COLUMNS, RYO_STORE, SPAN_TEXT};
use crate::outbound::analysis::errors::AnalysisError;
use crate::outbound::analysis::types::{AnalysisReport, AnalysisRequest, Corpus, Hosted};
use tastemaker_values::domain::applications::types::{
    AnswerCell, CellText, CellValue, GlobText, LintAnswer, LintRuleId, LintUnknown, PlacedRow,
    PlacingSpec,
};
use tastemaker_values::domain::catalog::types::{
    CatalogColumn, CatalogEntry, CatalogField, CatalogLanguage, CatalogName, CatalogText,
    OperatorPage, Reading, RelationPage, Requirement,
};
use tastemaker_values::domain::comments::types::ByteSpan;
use tastemaker_values::domain::definitions::types::ColumnName;
use tastemaker_values::domain::entries::types::Value;
use tastemaker_values::domain::findings::types::{ByteOffset, MessageText};
use tastemaker_values::domain::paths::types::RepoPath;
use tastemaker_values::domain::scalars::types::FlagValue;

/// The port's engine error carrying `reason`.
fn engine(reason: impl std::fmt::Display) -> AnalysisError {
    AnalysisError::Engine {
        reason: reason.to_string(),
    }
}

/// The declaration of `tastemaker.placed`: its name and columns, the first a file.
pub(super) fn placed_columns() -> (HostRelationName, Vec<HostedColumn>) {
    let columns = PLACED_COLUMNS
        .iter()
        .enumerate()
        .map(|(index, name)| HostedColumn {
            name: HostColumnName::from(String::from(*name)),
            kind: if index == 0 {
                HostKind::File
            } else {
                HostKind::Text
            },
        })
        .collect();
    (HostRelationName::from(String::from(PLACED)), columns)
}

/// The `tastemaker.placed` relation declared with `rows`.
fn placed(rows: &[PlacedRow]) -> HostRelation {
    let (name, columns) = placed_columns();
    HostRelation {
        name,
        columns,
        rows: rows
            .iter()
            .map(|row| {
                let text = |value: &str| HostCell::Text(HostText::from(value));
                HostRow {
                    cells: vec![
                        HostCell::File(FilePath::from(row.path.0.to_string())),
                        text(&row.entry.0),
                        text(&row.package.0),
                        text(&row.template.0),
                        text(&row.version.0),
                        // ryo's cells hold no absence: a row of no spec carries the empty text in its `spec` column.
                        text(match &row.spec {
                            PlacingSpec::Workspace => "",
                            PlacingSpec::Instance(spec) => &spec.0,
                        }),
                    ],
                }
            })
            .collect(),
    }
}

/// A relation tm hosts named `name`, of the columns `columns` (each a name and its kind) and the rows `rows`.
fn hosted(name: &str, columns: &[(&str, HostKind)], rows: Vec<HostRow>) -> HostRelation {
    HostRelation {
        name: HostRelationName::from(String::from(name)),
        columns: columns
            .iter()
            .map(|(column, kind)| HostedColumn {
                name: HostColumnName::from(String::from(*column)),
                kind: *kind,
            })
            .collect(),
        rows,
    }
}

/// A text cell.
fn text_cell(text: &str) -> HostCell {
    HostCell::Text(HostText::from(text))
}

/// A number cell.
fn number_cell(number: u32) -> HostCell {
    HostCell::Number(HostNumber(i64::from(number)))
}

/// The relations of a verdict call: what the scenarios expected and found, what their `only` names, the rules they
/// prove and every rule and check their checks ran.
fn verdict(
    rows: &tastemaker_values::domain::scenario_judging::types::VerdictRows,
) -> Vec<HostRelation> {
    use tastemaker_values::domain::scenario_judging::constants::{
        EVALUATED, EXPECTED, FINDING, FINDING_PATH, FOUND, FULL, LINE, ONLY, ONLY_RULE, OWN, PLACE,
        RULE, SCENARIO,
    };
    let (number, text) = (HostKind::Number, HostKind::Text);
    let rules = |listed: &[tastemaker_values::domain::scenario_judging::types::RuleRow]| {
        listed
            .iter()
            .map(|row| HostRow {
                cells: vec![number_cell(row.scenario.0), text_cell(&row.rule.0)],
            })
            .collect::<Vec<_>>()
    };
    vec![
        hosted(
            EXPECTED,
            &[
                (SCENARIO, number),
                (FINDING, number),
                (RULE, text),
                (FINDING_PATH, text),
                (LINE, number),
            ],
            rows.expected
                .iter()
                .map(|row| HostRow {
                    cells: vec![
                        number_cell(row.scenario.0),
                        number_cell(row.finding.0),
                        text_cell(&row.rule.0),
                        text_cell(&row.path.0),
                        number_cell(row.line.0),
                    ],
                })
                .collect(),
        ),
        hosted(
            FOUND,
            &[
                (SCENARIO, number),
                (FINDING, number),
                (RULE, text),
                (FULL, text),
                (FINDING_PATH, text),
                (LINE, number),
            ],
            rows.found
                .iter()
                .map(|row| HostRow {
                    cells: vec![
                        number_cell(row.scenario.0),
                        number_cell(row.finding.0),
                        text_cell(&row.rule.0),
                        text_cell(&row.full.0),
                        text_cell(&row.path.0),
                        number_cell(row.line.0),
                    ],
                })
                .collect(),
        ),
        hosted(
            ONLY,
            &[(SCENARIO, number), (PLACE, number), (ONLY_RULE, text)],
            rows.only
                .iter()
                .map(|row| HostRow {
                    cells: vec![
                        number_cell(row.scenario.0),
                        number_cell(row.place.0),
                        text_cell(&row.only.0),
                    ],
                })
                .collect(),
        ),
        hosted(OWN, &[(SCENARIO, number), (RULE, text)], rules(&rows.own)),
        hosted(
            EVALUATED,
            &[(SCENARIO, number), (RULE, text)],
            rules(&rows.evaluated),
        ),
    ]
}

/// The relations of a count call: the counts and pairs a check left waiting, each with its bounds, and what each
/// condition they read answered; a flag or an answer as the number the count queries read.
fn counts(rows: &tastemaker_values::domain::judging::types::CountRows) -> Vec<HostRelation> {
    use tastemaker_values::domain::judging::constants::{
        CONDITION, CONDITION_ANSWER, ELSE_MAX, ELSE_MIN, ENTRY_NUMBER, FOUND, HOLDS, HOLDS_NO,
        HOLDS_UNANSWERED, HOLDS_YES, IDENTITY, KIND_COUNT, KIND_PAIR, MAX, MIN, PAIR_FLAG,
        SCOPE_INDEX, TEMPLATE_ENTRY, THEN_MAX, THEN_MIN,
    };
    use tastemaker_values::domain::judging::types::EntryKind;
    use tastemaker_values::domain::scopes::types::{Answer, ScopeIndex};
    let (number, text) = (HostKind::Number, HostKind::Text);
    let scope = |at: ScopeIndex| number_cell(u32::try_from(at.0).unwrap_or(u32::MAX));
    vec![
        hosted(
            TEMPLATE_ENTRY,
            &[
                (ENTRY_NUMBER, number),
                (SCOPE_INDEX, number),
                (IDENTITY, text),
                (PAIR_FLAG, number),
                (FOUND, number),
                (CONDITION, text),
                (MIN, number),
                (MAX, number),
                (THEN_MIN, number),
                (THEN_MAX, number),
                (ELSE_MIN, number),
                (ELSE_MAX, number),
            ],
            rows.entries
                .iter()
                .map(|row| HostRow {
                    cells: vec![
                        number_cell(row.entry.0),
                        scope(row.scope),
                        text_cell(&row.identity.0),
                        number_cell(match row.kind {
                            EntryKind::Count => KIND_COUNT,
                            EntryKind::Pair => KIND_PAIR,
                        }),
                        number_cell(row.found.0),
                        text_cell(&row.condition.0),
                        number_cell(row.bounds.min.0),
                        number_cell(row.bounds.max.0),
                        number_cell(row.then.min.0),
                        number_cell(row.then.max.0),
                        number_cell(row.otherwise.min.0),
                        number_cell(row.otherwise.max.0),
                    ],
                })
                .collect(),
        ),
        hosted(
            CONDITION_ANSWER,
            &[(SCOPE_INDEX, number), (CONDITION, text), (HOLDS, number)],
            rows.conditions
                .iter()
                .map(|row| HostRow {
                    cells: vec![
                        scope(row.scope),
                        text_cell(&row.condition.0),
                        number_cell(match row.holds {
                            Answer::Holds => HOLDS_YES,
                            Answer::Fails => HOLDS_NO,
                            Answer::Unanswered => HOLDS_UNANSWERED,
                        }),
                    ],
                })
                .collect(),
        ),
    ]
    .into_iter()
    .chain(closings(&rows.closings))
    .collect()
}

/// The relations of the closed query: the closed directories and the files beneath them, the files templates place and the
/// `tastemaker.toml` files, the instances nested in the directories and the directories their scopes placed files in.
fn closings(rows: &tastemaker_values::domain::closing::types::Closings) -> Vec<HostRelation> {
    use tastemaker_values::domain::closing::constants::{
        CLOSED_DIR, CLOSED_UNDER, DEPTH, GROUP, HOME, LAST, NESTED_DIR, OCCUPIED, OWN_FILE, OWNER,
        PATH, PLACED_FILE, PREFIX, STRAY,
    };
    let (number, text) = (HostKind::Number, HostKind::Text);
    let scope = |at: tastemaker_values::domain::scopes::types::ScopeIndex| {
        number_cell(u32::try_from(at.0).unwrap_or(u32::MAX))
    };
    vec![
        hosted(
            CLOSED_DIR,
            &[(GROUP, number), (PREFIX, text), (LAST, number)],
            rows.directories
                .iter()
                .map(|row| HostRow {
                    cells: vec![
                        number_cell(row.group.0),
                        text_cell(
                            &tastemaker_values::domain::closing::service::prefix_of(&row.directory)
                                .0,
                        ),
                        row.owners
                            .last()
                            .map_or_else(|| number_cell(0), |owner| scope(owner.scope)),
                    ],
                })
                .collect(),
        ),
        hosted(
            CLOSED_UNDER,
            &[(STRAY, number), (GROUP, number), (PATH, text), (HOME, text)],
            rows.candidates
                .iter()
                .map(|row| HostRow {
                    cells: vec![
                        number_cell(row.stray.0),
                        number_cell(row.group.0),
                        text_cell(&row.path.0),
                        text_cell(&row.home.0),
                    ],
                })
                .collect(),
        ),
        hosted(
            PLACED_FILE,
            &[(PATH, text)],
            rows.placed
                .iter()
                .map(|path| HostRow {
                    cells: vec![text_cell(&path.0)],
                })
                .collect(),
        ),
        hosted(
            OWN_FILE,
            &[(PATH, text)],
            rows.own
                .iter()
                .map(|path| HostRow {
                    cells: vec![text_cell(&path.0)],
                })
                .collect(),
        ),
        hosted(
            NESTED_DIR,
            &[(GROUP, number), (PREFIX, text)],
            rows.nested
                .iter()
                .map(|row| HostRow {
                    cells: vec![number_cell(row.group.0), text_cell(&row.prefix.0)],
                })
                .collect(),
        ),
        hosted(
            OCCUPIED,
            &[
                (GROUP, number),
                (OWNER, number),
                (PREFIX, text),
                (DEPTH, number),
            ],
            rows.occupied
                .iter()
                .map(|row| HostRow {
                    cells: vec![
                        number_cell(row.group.0),
                        scope(row.owner),
                        text_cell(&row.prefix.0),
                        number_cell(row.depth.0),
                    ],
                })
                .collect(),
        ),
    ]
}

/// A param's value as the SDK binds it: a list of whole numbers is numbers, a list of lists is sets of text, any other
/// list is text.
fn parameter(value: &Value) -> ParameterValue {
    match value {
        Value::Whole(number) => ParameterValue::Number(ParameterNumber(number.0)),
        Value::Flag(FlagValue::Yes) => ParameterValue::Flag(FlagState::Raised),
        Value::Flag(FlagValue::No) => ParameterValue::Flag(FlagState::Lowered),
        Value::List(items)
            if !items.is_empty() && items.iter().all(|item| matches!(item, Value::Whole(_))) =>
        {
            ParameterValue::Numbers(ParameterNumbers(
                items
                    .iter()
                    .filter_map(|item| {
                        if let Value::Whole(number) = item {
                            Some(ParameterNumber(number.0))
                        } else {
                            None
                        }
                    })
                    .collect(),
            ))
        }
        // A list of lists is a list of sets, in order: `[["app"], ["domain"]]`.
        Value::List(items)
            if !items.is_empty() && items.iter().all(|item| matches!(item, Value::List(_))) =>
        {
            ParameterValue::TextSets(
                items
                    .iter()
                    .filter_map(|item| {
                        if let Value::List(set) = item {
                            Some(set)
                        } else {
                            None
                        }
                    })
                    .map(|set| set.iter().map(parameter_text).collect())
                    .collect(),
            )
        }
        // A list of tables is a list of rows, each cell under its key: `[{ resource = "languages", path = "a::B" }]`.
        Value::List(items)
            if !items.is_empty() && items.iter().all(|item| matches!(item, Value::Table(_))) =>
        {
            ParameterValue::Tables(
                items
                    .iter()
                    .filter_map(|item| {
                        if let Value::Table(table) = item {
                            Some(table)
                        } else {
                            None
                        }
                    })
                    .map(|table| ParameterTable {
                        entries: table
                            .iter()
                            .map(|(column, cell)| {
                                (
                                    SdkColumnName::from(column.0.to_string()),
                                    ParameterCell::Text(parameter_text(cell)),
                                )
                            })
                            .collect(),
                    })
                    .collect(),
            )
        }
        Value::List(items) => ParameterValue::Texts(items.iter().map(parameter_text).collect()),
        Value::Text(_) | Value::Float(_) | Value::Table(_) => {
            ParameterValue::Text(parameter_text(value))
        }
    }
}

/// A value as ryo reads a text parameter: text and a float as written, a whole number and a flag as TOML writes them,
/// and a list or a table as TOML writes it inline, the text a rule's entry wrote.
fn parameter_text(value: &Value) -> ParameterText {
    ParameterText(match value {
        Value::Text(text) => text.0.to_string(),
        Value::Float(text) => text.0.to_string(),
        Value::Whole(_) | Value::Flag(_) | Value::List(_) | Value::Table(_) => {
            inline(value).to_string()
        }
    })
}

/// A value as a TOML value: a float keeps the text it was read as.
fn inline(value: &Value) -> toml_edit::Value {
    match value {
        Value::Text(text) => toml_edit::Value::from(&*text.0),
        Value::Whole(number) => toml_edit::Value::from(number.0),
        Value::Float(text) => text
            .0
            .parse::<toml_edit::Value>()
            .unwrap_or_else(|_unparsed| toml_edit::Value::from(&*text.0)),
        Value::Flag(FlagValue::Yes) => toml_edit::Value::from(true),
        Value::Flag(FlagValue::No) => toml_edit::Value::from(false),
        Value::List(items) => {
            toml_edit::Value::Array(items.iter().map(inline).collect::<toml_edit::Array>())
        }
        Value::Table(table) => toml_edit::Value::InlineTable(
            table
                .iter()
                .map(|(key, item)| (&*key.0, inline(item)))
                .collect::<toml_edit::InlineTable>(),
        ),
    }
}

/// The core's request, offered to the conversion into the SDK's.
pub(super) struct AnalysisRequestSchema(pub AnalysisRequest);

/// The SDK's report, offered to the conversion into the core's.
pub(super) struct QueryReportSchema(pub QueryReport);

/// The SDK's failure, offered to the conversion into the core's.
pub(super) struct LintErrorSchema(pub LintError);

impl TryFrom<AnalysisRequestSchema> for QueryRequest {
    type Error = AnalysisError;

    fn try_from(schema: AnalysisRequestSchema) -> Result<Self, Self::Error> {
        convert_request(schema.0)
    }
}

impl From<QueryReportSchema> for AnalysisReport {
    fn from(schema: QueryReportSchema) -> Self {
        convert_report(schema.0)
    }
}

impl From<LintErrorSchema> for AnalysisError {
    fn from(schema: LintErrorSchema) -> Self {
        convert_error(schema.0)
    }
}

/// The SDK's request for the core's.
///
/// # Errors
///
/// `Rule` for a rule whose id or glob the SDK refuses.
pub(super) fn request(request: AnalysisRequest) -> Result<QueryRequest, AnalysisError> {
    AnalysisRequestSchema(request).try_into()
}

/// The core's report for the SDK's.
pub(super) fn report(report: QueryReport) -> AnalysisReport {
    QueryReportSchema(report).into()
}

/// The core's error for the SDK's: one rule's failure names the rule, so the caller can leave it out.
pub(super) fn error(error: LintError) -> AnalysisError {
    LintErrorSchema(error).into()
}

/// Where ryo keeps its work for `store`: in the store's own directory, or nowhere under `-n/--dry-run`.
pub(super) fn cache(store: &tastemaker_values::domain::settings::types::Store) -> LinterCache {
    match store.writing {
        tastemaker_values::domain::writing::types::Writing::Write => LinterCache::At(
            std::path::PathBuf::from(&*store.directory.0)
                .join(RYO_STORE)
                .into(),
        ),
        tastemaker_values::domain::writing::types::Writing::DryRun => LinterCache::Off,
    }
}

/// The SDK's source for a file the core gives with its text. The core hands text alone, never a file mode, so the
/// executable bit is not observed.
fn source(file: crate::outbound::analysis::types::GivenFile) -> CaseSource {
    CaseSource {
        executable: ExecutablePermission::Unknown,
        path: FilePath::from(String::from(file.path.0)),
        text: SourceText(String::from(file.text.0)),
    }
}

/// Converts a core query text into a checked SDK `RyoQlQuery`.
pub(super) fn query(
    text: &tastemaker_values::domain::definitions::types::QueryText,
) -> Result<RyoQlQuery, String> {
    RyoQlQuery::try_from(QueryTextSchema::from(&*text.0)).map_err(|error| error.to_string())
}

/// The SDK's request for the core's, refusing a rule that does not parse.
fn convert_request(request: AnalysisRequest) -> Result<QueryRequest, AnalysisError> {
    let mut rules = BTreeMap::new();
    let mut parsed: BTreeMap<Box<str>, Glob> = BTreeMap::new();
    for rule in request.rules {
        let refused = |reason: String| AnalysisError::Rule {
            rule: rule.id.clone(),
            reason,
        };
        let id = RuleId::try_from(RuleIdSchema::from(&*rule.id.0))
            .map_err(|error| refused(error.to_string()))?;
        let query = RyoQlQuery::try_from(QueryTextSchema::from(&*rule.query.0))
            .map_err(|error| refused(error.to_string()))?;
        // The rules of a request repeat the same globs many times over: each text is parsed once.
        let mut globs = |texts: &[GlobText]| {
            texts
                .iter()
                .map(|glob| {
                    if let Some(parsed) = parsed.get(&glob.0) {
                        return Ok(Glob::clone(parsed));
                    }
                    let made = Glob::try_from(GlobSchema::from(&*glob.0))
                        .map_err(|error| refused(error.to_string()))?;
                    drop(parsed.insert(glob.0.clone(), made.clone()));
                    Ok(made)
                })
                .collect::<Result<Vec<_>, AnalysisError>>()
        };
        let include = globs(&rule.include)?;
        let exclude = globs(&rule.exclude)?;
        // Two rules of one id would leave one of them never run: the request is refused whole, never one dropped.
        let duplicate = rules.insert(
            id,
            NamedQuery {
                // A definition binds no other rule's output: its query reads the relations it names.
                observations: Vec::new(),
                query,
                // A rule runs on every file it governs, as it did before the SDK could hold one back to the syntax
                // its language accepted.
                applicability: QueryApplicability::Always,
                parameters: rule
                    .parameters
                    .iter()
                    .map(|(name, value)| {
                        (ParameterName::from(name.0.to_string()), parameter(value))
                    })
                    .collect(),
                include,
                exclude,
            },
        );
        if duplicate.is_some() {
            return Err(engine(format!(
                "two rules of one lint call share the id `{}`: one of them would never run; this is a Tastemaker bug",
                rule.id.0
            )));
        }
    }
    let (project_inputs, corpus) = match request.corpus {
        Corpus::Listed(paths) => (
            ProjectAuthorityInputs {
                repository: RepositorySource::FromCorpus,
                inventory: ClosedInventory::FromCorpus,
            },
            Reads::Disk(CorpusListing::Listed(PathList(
                paths
                    .into_iter()
                    .map(|path| FilePath::from(path.0.to_string()))
                    .collect(),
            ))),
        ),
        Corpus::Given(files) => (
            ProjectAuthorityInputs {
                repository: RepositorySource::Given,
                inventory: ClosedInventory::FromCorpus,
            },
            Reads::Given(files.into_iter().map(source).collect()),
        ),
    };
    Ok(QueryRequest {
        project_inputs,
        // A given corpus is the files of a case and nothing else: no entry is observed beside them, so an entry the
        // files do not hold stays unknown, never absent.
        given_project_inventory: GivenProjectInventory {
            entries: Vec::new(),
            completeness: ProjectInventoryCompleteness::Partial,
        },
        // The core names no language: each file is read by the language that recognises its path.
        source_language: SourceLanguage::Recognized,
        root: std::path::PathBuf::from(&*request.root.0),
        // The core declares no import roots, which are a language's own: project membership stays the language's to
        // prove, and unknown where it cannot.
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: std::iter::once(placed(&request.placed))
            .chain(match &request.hosted {
                Hosted::Nothing => Vec::new(),
                Hosted::Verdict(rows) => verdict(rows),
                Hosted::Counts(rows) => counts(rows),
            })
            .collect(),
        corpus,
        beside: request.beside.into_iter().map(source).collect(),
    })
}

/// A byte offset of a span the SDK hands back, as the core counts it.
fn offset(offset: Offset) -> ByteOffset {
    ByteOffset(usize::try_from(u32::from(offset)).unwrap_or(usize::MAX))
}

/// A syntax node rendered as stable text preserving its file and packed node identity.
fn node_text(node: CellNode) -> Box<str> {
    let id = u64::from(node.id);
    match node.file {
        NodeFile::Known(path) => format!("{}:{id}", path.as_ref()).into(),
        NodeFile::Unknown => id.to_string().into(),
    }
}

/// The path a finding is of, read from its subject: a file as it is. A subject of another kind is the text it reads as, as before
/// the SDK typed its cells.
fn subject_path(subject: Slot) -> RepoPath {
    let text: Box<str> = match subject {
        Slot::Nothing => Box::default(),
        Slot::Value(cell) => match cell {
            Cell::File(path) => path.as_ref().into(),
            Cell::Symbol(text) => text.0.into(),
            Cell::Number(number) => number.0.to_string().into(),
            Cell::Span(span) => format!(
                "{}{SPAN_TEXT}{}",
                u32::from(span.start),
                u32::from(span.end)
            )
            .into(),
            Cell::Flag(flag) => match flag {
                FlagState::Raised => "true".into(),
                FlagState::Lowered => "false".into(),
            },
            Cell::Node(node) => match node.file {
                NodeFile::Known(path) => path.as_ref().into(),
                NodeFile::Unknown => u64::from(node.id).to_string().into(),
            },
        },
    };
    RepoPath(text)
}

/// A column of the SDK's row as a cell, by the kind the SDK typed it: the row's own file, a span, or text; a number is
/// the text it reads as, and `Slot::Nothing` is empty text.
fn cell(path: &RepoPath, name: ColumnName, value: Slot) -> AnswerCell {
    let value = match value {
        Slot::Nothing => CellValue::Text(CellText(Box::default())),
        Slot::Value(cell) => match cell {
            Cell::File(file) if file.as_ref() == &*path.0 => CellValue::File(path.clone()),
            Cell::File(file) => CellValue::Text(CellText(file.as_ref().into())),
            Cell::Span(span) => CellValue::Span(ByteSpan {
                start: offset(span.start),
                end: offset(span.end),
            }),
            Cell::Symbol(text) => CellValue::Text(CellText(text.0.into())),
            Cell::Number(number) => CellValue::Text(CellText(number.0.to_string().into())),
            Cell::Flag(flag) => CellValue::Text(CellText(
                match flag {
                    FlagState::Raised => "true",
                    FlagState::Lowered => "false",
                }
                .into(),
            )),
            Cell::Node(node) => CellValue::Text(CellText(node_text(node))),
        },
    };
    AnswerCell { name, value }
}

/// The core's report for the SDK's.
fn convert_report(report: QueryReport) -> AnalysisReport {
    let findings = report
        .rows
        .into_iter()
        .map(|finding| {
            let path = subject_path(finding.subject);
            let cells: Vec<AnswerCell> = finding
                .columns
                .into_iter()
                .map(|column| cell(&path, ColumnName(column.name.as_ref().into()), column.value))
                .collect();
            LintAnswer {
                rule: LintRuleId(finding.rule.to_string().into()),
                path,
                cells,
            }
        })
        .collect();
    AnalysisReport {
        findings,
        unknowns: report
            .unknowns
            .into_iter()
            .map(|unknown| LintUnknown {
                rule: LintRuleId(unknown.rule.to_string().into()),
                path: RepoPath(unknown.path.as_ref().into()),
                message: MessageText(unknown.explanation.0.into()),
            })
            .collect(),
        unread: report
            .unread
            .into_iter()
            .map(|unread| RepoPath(unread.path.as_ref().into()))
            .collect(),
    }
}

/// The core's error for the SDK's failure.
fn convert_error(error: LintError) -> AnalysisError {
    if let LintError::Rule { id, error } = error {
        return AnalysisError::Rule {
            rule: LintRuleId(id.to_string().into()),
            // The lint wrapper displays only the message. Validation also formats the refusal's kind and origin.
            reason: ValidateError::Refused { error: *error }.to_string(),
        };
    }
    match &error {
        LintError::Unrunnable { id, .. } | LintError::MissingParameter { id } => {
            AnalysisError::Rule {
                rule: LintRuleId(id.to_string().into()),
                reason: error.to_string(),
            }
        }
        LintError::DuplicateHostRelation { .. }
        | LintError::Execution { .. }
        | LintError::HostCellKind { .. }
        | LintError::HostRowWidth { .. }
        | LintError::Io { .. }
        | LintError::Language { .. }
        | LintError::MemoryBudgetExceeded { .. }
        | LintError::ObservationBindings { .. }
        | LintError::PathNotText { .. }
        | LintError::Query { .. }
        | LintError::SourceLanguage { .. }
        | _ => engine(error),
    }
}

/// Each item converted, in order.
fn each<T, U>(items: Vec<T>, convert: impl FnMut(T) -> U) -> Vec<U> {
    items.into_iter().map(convert).collect()
}

/// The core's page of a relation ryo describes.
pub(super) fn relation_page(relation: RelationDescription) -> RelationPage {
    RelationPage {
        entry: CatalogEntry {
            name: CatalogName(relation.name.as_ref().into()),
            summary: CatalogText(relation.summary.0.into()),
        },
        columns: each(relation.columns, |column| CatalogColumn {
            name: CatalogName(column.name.as_ref().into()),
            kind: CatalogName(column.kind.0.into()),
            words: each(column.words, |word| CatalogName(word.0.into())),
        }),
        languages: each(relation.languages, |language| CatalogLanguage {
            name: CatalogName(language.name.as_ref().into()),
            reading: match language.reading {
                RelationReading::Reads => Reading::Reads,
                RelationReading::DoesNotRead { reason } => {
                    Reading::Absent(CatalogName(reason.0.into()))
                }
            },
            unknowns: each(language.unknowns, |reason| CatalogName(reason.0.into())),
        }),
    }
}

/// The core's page of an operator ryo describes.
pub(super) fn operator_page(operator: OperatorDescription) -> OperatorPage {
    OperatorPage {
        entry: CatalogEntry {
            name: CatalogName(operator.name.0.into()),
            summary: CatalogText(operator.summary.0.into()),
        },
        fields: each(operator.fields, |field| CatalogField {
            name: CatalogName(field.name.0.into()),
            requirement: match field.requirement {
                FieldRequirement::Required => Requirement::Required,
                FieldRequirement::Optional => Requirement::Optional,
            },
            summary: CatalogText(field.summary.0.into()),
        }),
        options: each(operator.notes, |option| CatalogText(option.0.into())),
        example: CatalogText(operator.example.0.into()),
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
