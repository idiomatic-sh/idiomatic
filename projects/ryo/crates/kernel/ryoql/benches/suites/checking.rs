//! Original checking phase observations reached through the public checker.
use super::check;
use super::check::Input;
use instrumentation::Instruments;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::{CheckError, CheckedQuery};
use std::marker::PhantomData;

/// Replay the authenticated checked fragment output columns expectation.
pub(crate) struct CheckingReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for CheckingReplay<I> {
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
        let primary_id = ryo_ql_syntax::root_id(&request.text).to_string();
        let mut found = false;
        let documents =
            ryo_ryoql::ryo_ql_syntax::service::sources(ryo_ql_syntax::modules(&request.text))
                .map(|source| {
                    let id = ryo_ryoql::ryo_ql_syntax::service::query_source_id_text(source.id);
                    if <&str>::from(id).rsplit('/').next()
                        == Some(mutations.checking_fragment.as_str())
                    {
                        if found {
                            return Err(ReplayError::new("ambiguous captured fragment name"));
                        }
                        let original = <&str>::from(source.text);
                        let changed =
                            original.replacen(&mutations.checking_from, &mutations.checking_to, 1);
                        found = changed != original;
                        ryo_ryoql::ryo_ql_syntax::service::query_module_source_try_new(
                            id,
                            changed.as_str().into(),
                        )
                    } else {
                        ryo_ryoql::ryo_ql_syntax::service::query_module_source_try_new(
                            id,
                            source.text,
                        )
                    }
                    .map_err(|error| ReplayError::new(error.to_string()))
                })
                .collect::<Result<Vec<_>, _>>()?;
        if !found {
            return Err(ReplayError::new("captured output declaration changed"));
        }
        let catalog = ryo_ryoql::ryo_ql_syntax::service::query_module_catalog_try_new(documents)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        request.text = ryo_ql_syntax::with_modules(
            primary_id.as_str().into(),
            ryo_ryoql::ryo_ql_syntax::service::root(&request.text),
            &catalog,
        )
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
                for (name, fragment) in query.modules.as_ref() {
                    let columns = fragment
                        .output
                        .columns
                        .iter()
                        .map(|col| {
                            format!(
                                "{}={}",
                                col.name.as_ref(),
                                <&str>::from(ryo_ryoql::ryo_ql_syntax::service::type_name_text(
                                    &col.kind
                                ))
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
impl ReplayCase<RecordingKit> for SignatureReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.fragment-signature");
    type Prepared = Input<ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut data = CheckingReplay::prepare(
            capture,
            kit.at_point("ryo_ryoql::checking::service::fragments_checked"),
        )?;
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
