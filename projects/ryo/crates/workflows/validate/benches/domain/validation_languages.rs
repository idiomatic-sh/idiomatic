//! Observe the real declaration resolver's result at the checker boundary.
use crate::inbound::use_cases::validate;
use crate::inbound::use_cases::validate::CorpusLanguage;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::{CheckedQuery, NamedRelationSchema, QueryRequest, QuerySummary};
use ryo_ryoql::parse::types::ParsedModules;
use ryo_ryoql::query_tokens::types::{Attribution, QueryView};
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;
use std::sync::OnceLock;

/// Observe the value crossing the port after the merge clock has closed.
struct ObservedCheck<'a, C> {
    /// Selected production checker.
    inner: C,
    /// Exact schemas received by the checker.
    received: &'a OnceLock<Vec<NamedRelationSchema>>,
}

impl<C: CheckServicePort> CheckServicePort for ObservedCheck<'_, C> {
    fn check_parsed(
        &self,
        request: QueryRequest,
        modules: &ParsedModules,
    ) -> Result<CheckedQuery, CheckError> {
        self.inner.check_parsed(request, modules)
    }
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        assert!(
            self.received.set(request.named.clone()).is_ok(),
            "single front check"
        );
        self.inner.check(request)
    }
    fn summary(&self, query: &CheckedQuery) -> QuerySummary {
        self.inner.summary(query)
    }
    fn locate(&self, query: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        self.inner.locate(query, word)
    }
}

/// A single-column control with a recognizable column name and type.
fn schema(relation: &str, column: &str, kind: CellKind) -> NamedRelationSchema {
    NamedRelationSchema {
        name: relation.to_owned().into(),
        columns: vec![ShapeColumn {
            name: column.to_owned().into(),
            kind,
        }],
    }
}

/// Verify explicit precedence, duplicates, and the order of linked declarations.
pub(crate) struct ValidationLanguagesReplay;
impl ReplayCase<RecordingKit> for ValidationLanguagesReplay {
    const OPERATION: OperationId = OperationId::new("validate.declarations");
    type Prepared = Option<(ValidateRequest, CorpusLanguage<ComponentKit>, ComponentKit)>;
    type Expected = String;
    type Output<'a> = Option<Vec<NamedRelationSchema>>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = validate::load_inputs(capture)?;
        let first = inputs
            .check_requests
            .into_iter()
            .next()
            .ok_or_else(|| ReplayError::new("missing validation request"))?;
        let mut linked = vec![
            schema("replay-site", "linked", CellKind::Number),
            schema("replay-link", "key", CellKind::Node),
        ];
        linked.extend(inputs.declared);
        let language = CorpusLanguage::new(inputs.kinds, &linked);
        let request = ValidateRequest {
            text: first.text,
            observations: first.observations,
            hosted: first.hosted,
            named: vec![
                schema("replay-site", "anchor", CellKind::Span),
                schema("replay-site", "later", CellKind::File),
            ],
        };
        Ok(Preparation {
            prepared: Some((request, language, kit.at_point("validate.declarations"))),
            expected: validate::text(capture, "declarations.expected")?.to_owned(),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (request, language, kit) = state.take()?;
        let received = OnceLock::new();
        let _report = ryo_validate::factory::new(
            ObservedCheck {
                inner: validate::check_service(),
                received: &received,
            },
            validate::lower_service(),
            language,
            kit,
        )
        .validate(request)
        .ok()?;
        received.into_inner()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let result = actual
            .ok_or_else(|| ReplayError::new("validation failed or skipped front check"))
            .and_then(|schemas| {
                let mut found = String::new();
                for schema in schemas {
                    if schema.columns.is_empty() {
                        return Err(ReplayError::new("empty declaration"));
                    }
                    for column in schema.columns {
                        let kind = match column.kind {
                            CellKind::Node => "Node",
                            CellKind::Symbol => "Symbol",
                            CellKind::Number => "Number",
                            CellKind::File => "File",
                            CellKind::Span => "Span",
                            CellKind::Flag => "Flag",
                        };
                        found.push_str(schema.name.as_ref());
                        found.push('\t');
                        found.push_str(column.name.as_ref());
                        found.push('\t');
                        found.push_str(kind);
                        found.push('\n');
                    }
                }
                if &found == expected {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "expected {expected:?}, found {found:?}"
                    )))
                }
            });
        checks.check("declaration-order-and-types", result);
    }
}
