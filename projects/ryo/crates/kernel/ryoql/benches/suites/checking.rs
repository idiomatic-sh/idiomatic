//! Original checking phase observations reached through the public checker.
use super::check;
use super::check::Input;
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::query_tokens::types::{QuerySourceId, QueryView};
use ryo_ryoql::ryo_ql_syntax::schema::CatalogSources;
use ryo_ryoql::ryo_ql_syntax::schema::{
    QueryBundle, QueryModuleCatalog, QueryModuleSource, RyoQlQuery,
};
use ryo_ryoql::ryo_ql_syntax::types::QueryModuleText;

/// Replay the authenticated checked fragment output columns expectation.
pub(crate) struct CheckingReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for CheckingReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.checking");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut data = check::restore(capture, kit, "checking")?;
        let mutations = crate::fixtures::mutations(capture)?;
        let mut request = data
            .prepared
            .requests
            .first()
            .ok_or_else(|| ReplayError::new("missing primary captured root"))?
            .clone();
        let primary_id = <&QuerySourceId>::from(&request.text).to_string();
        let mut found = false;
        let documents = CatalogSources::from(<&QueryModuleCatalog>::from(&request.text))
            .map(|source| {
                let id = QueryView::from((source.id).as_ref());
                if <&str>::from(id).rsplit('/').next() == Some(mutations.checking_fragment.as_str())
                {
                    if found {
                        return Err(ReplayError::new("ambiguous captured fragment name"));
                    }
                    let original = <&str>::from(source.text);
                    let changed =
                        original.replacen(&mutations.checking_from, &mutations.checking_to, 1);
                    found = changed != original;
                    QueryModuleSource::try_from(QueryModuleText {
                        id,
                        text: changed.as_str().into(),
                    })
                } else {
                    QueryModuleSource::try_from(QueryModuleText {
                        id,
                        text: source.text,
                    })
                }
                .map_err(|error| ReplayError::new(error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if !found {
            return Err(ReplayError::new("captured output declaration changed"));
        }
        let catalog = QueryModuleCatalog::try_from(documents)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        request.text = RyoQlQuery::try_from(QueryBundle {
            id: primary_id.as_str().into(),
            text: QueryView::from(&request.text),
            catalog: &catalog,
        })
        .map_err(|error| ReplayError::new(error.to_string()))?;
        data.prepared.requests.push(request);
        Ok(data)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut answers = actual;
        let last = answers
            .pop()
            .and_then(Result::err)
            .map(|error| format!("checking\trefusal\t{error}"))
            .into_iter()
            .collect::<Vec<_>>();
        let (refusal, positive): (Vec<_>, Vec<_>) = expected
            .iter()
            .cloned()
            .partition(|row| row.starts_with("checking\trefusal\t"));
        check::matches_rows(
            checks,
            "duplicate-output-column-and-declaration-origin",
            &refusal,
            &last,
        );
        check::compare(
            &positive,
            answers,
            checks,
            "checked-fragment-output-columns",
            |query, rows| {
                let id = &query.source;
                for (name, fragment) in &query.modules.as_ref().0 {
                    let columns = fragment
                        .output
                        .columns
                        .iter()
                        .map(|col| {
                            format!(
                                "{}={}",
                                col.name.as_ref(),
                                <&str>::from(QueryView::from(col.kind.as_ref()))
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(",");
                    rows.push(format!("checking\t{id}\t{name}\t{columns}"));
                }
            },
        );
    }
}

/// Price the declaration checks on the catalog with a duplicate output column.
pub(crate) struct SignatureReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for SignatureReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.fragment-signature");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut data = <CheckingReplay as ReplayCase<K, _>>::prepare(capture, kit)?;
        let changed = data
            .prepared
            .requests
            .pop()
            .ok_or_else(|| ReplayError::new("missing mutated declaration"))?;
        data.prepared.requests = vec![changed];
        data.expected
            .retain(|row| row.starts_with("checking\trefusal\t"));
        Ok(data)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let rows = actual
            .into_iter()
            .map(|result| match result {
                Err(error @ CheckError::Located { .. }) => {
                    format!("checking\trefusal\t{error}")
                }
                Err(error) => format!("unexpected refusal: {error}"),
                Ok(_) => String::from("unexpected acceptance"),
            })
            .collect::<Vec<_>>();
        check::matches_rows(
            checks,
            "duplicate-output-column-and-declaration-origin",
            expected,
            &rows,
        );
    }
}
