//! Replay a truncated assignment refusal and compare checked syntax paths with pinned linked plans.
use super::check;
use super::check::Environment;
use super::ryo_ql_syntax::ReadReplay;
use crate::fixtures;
use instrumentation::Instruments;
use ryo_operators::SourceAlias;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::ryo_ql_syntax::service::{type_name_text, written_literal_text};
use ryo_ryoql::{
    Check as _, CheckError, CheckService, CheckedQuery, ColumnReference, Columns, Condition,
    Expression, FragmentProgram, Joining, LetStep, Linking, QueryRequest, QuerySource,
    QuerySourceId, ReadDocuments as _, Renaming, RyoQlSyntaxEnv, RyoQlSyntaxService, SelectedValue,
    SourceReference, StepIdentified, StepName, Syntax as _, SyntaxError, WrittenOperand,
    WrittenProgram, WrittenTest,
};
use std::marker::PhantomData;

/// Truncated root and parser with instrumentation retained before timing.
pub(crate) struct Truncated<I: Instruments> {
    /// Actual root reader.
    parser: RyoQlSyntaxService<Environment<I>>,
    /// The original prefix through the first equals sign.
    source: String,
}
/// Replay the authenticated truncated-statement error.
pub(crate) struct ProgramTextReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for ProgramTextReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.program_text");
    type Prepared = Truncated<I>;
    type Expected = String;
    type Output<'a> = Result<WrittenProgram, SyntaxError>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut requests = fixtures::documents(capture)?;
        let control = requests
            .pop()
            .ok_or_else(|| ReplayError::new("missing control captured root"))?;
        let control_id = ryo_ql_syntax::root_id(&control.text).to_string();
        let whole = <&str>::from(ryo_ql_syntax::root(&control.text));
        let (start, _) = whole
            .split_once('=')
            .ok_or_else(|| ReplayError::new("missing first control assignment"))?;
        let prefix = format!("program_text\t{control_id}\t");
        let expected = fixtures::text(capture, "front.capture")?
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .ok_or_else(|| ReplayError::new("missing original program text refusal"))?
            .to_owned();
        Ok(Preparation {
            prepared: Truncated {
                parser: RyoQlSyntaxService::new(check::grammar(kit.clone()), kit),
                source: format!("{start}="),
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.parser.read(state.source.as_str().into())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let got = actual.map_or_else(
            |error| error.to_string(),
            |_| String::from("unexpectedly parsed"),
        );
        checks.check(
            "truncated-captured-statement",
            if &got == expected {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected {expected}, observed {got}"
                )))
            },
        );
    }
}

/// Serialize linked identities and joins without depending on generated step spellings or source offsets.
fn identity(step: &StepName) -> Result<u64, ReplayError> {
    match step.1 {
        StepIdentified::Assigned(id) => Ok(u64::from(id)),
        StepIdentified::Unassigned => Err(ReplayError::new("unlinked syntax path step")),
    }
}

/// Preserve the source identity and any alias used by a join.
fn source_label(source: &QuerySource) -> Result<String, ReplayError> {
    let name = match &source.reference {
        SourceReference::Relation(relation) => {
            <&str>::from(ryo_ql_syntax::written_relation_text(relation)).to_owned()
        }
        SourceReference::Step(step) => format!("#{}", identity(step)?),
    };
    Ok(match &source.alias {
        SourceAlias::Unwritten => name,
        SourceAlias::Written(alias) => format!("{name}:{}", alias.as_ref()),
    })
}

/// Include the qualifier to distinguish identically named columns.
fn column_label(column: &ColumnReference) -> String {
    let name = column.column.as_ref();
    match &column.alias {
        SourceAlias::Unwritten => name.to_owned(),
        SourceAlias::Written(alias) => format!("{}.{name}", alias.as_ref()),
    }
}

/// These fixtures contain only explicit projections, one-key joins and simple kind tests.
fn describe_step(step: &LetStep) -> Result<String, ReplayError> {
    let Expression::Select(select) = &step.expression else {
        return Err(ReplayError::new("unexpanded syntax path"));
    };
    let Columns::Listed(columns) = &select.columns else {
        return Err(ReplayError::new("missing explicit projection"));
    };
    let mut names = Vec::new();
    for item in columns {
        let SelectedValue::Column(column) = &item.column else {
            return Err(ReplayError::new("computed path column"));
        };
        let name = column_label(column);
        names.push(match &item.rename {
            Renaming::Unchanged => name,
            Renaming::Renamed(alias) => format!("{name}:{}", alias.as_ref()),
        });
    }
    let clause = match (&select.join, select.filters.as_slice()) {
        (Joining::Alone, [Condition::Test(test)]) => {
            let (WrittenOperand::Column(column), WrittenTest::Equal, WrittenOperand::Text(value)) =
                (&test.left, test.test, &test.right)
            else {
                return Err(ReplayError::new("unexpected path filter"));
            };
            format!(
                "where {}={}",
                column_label(column),
                <&str>::from(written_literal_text(value))
            )
        }
        (Joining::Joined(join), []) => {
            let [key] = join.on.as_slice() else {
                return Err(ReplayError::new("wrong path join keys"));
            };
            format!(
                "join {} on {}={}",
                source_label(&join.source)?,
                column_label(&key.left),
                column_label(&key.right)
            )
        }
        _ => return Err(ReplayError::new("unexpected path conditions")),
    };
    Ok(format!(
        "{} {} {clause} -> {}",
        identity(&step.name)?,
        source_label(&select.from)?,
        names.join(",")
    ))
}

/// Match a checked program to an independently written plan after the timed checker call.
fn verify_plan(
    source_id: &str,
    output: Result<CheckedQuery, CheckError>,
    expected: &str,
) -> Result<(), ReplayError> {
    let query = output.map_err(|err| ReplayError::new(err.to_string()))?;
    if <&str>::from(ryo_ryoql::ryo_ql_syntax::service::query_source_id_text(
        &query.source,
    )) != source_id
    {
        return Err(ReplayError::new(format!(
            "expected {source_id}, got {}",
            query.source
        )));
    }
    let program = query.linked;
    if program.linked != Linking::Linked {
        return Err(ReplayError::new("expected linked syntax path"));
    }
    let mut lines = program
        .steps
        .iter()
        .map(describe_step)
        .collect::<Result<Vec<_>, _>>()?;
    for contract in &program.fragment_contracts {
        let signature = contract
            .output
            .columns
            .iter()
            .map(|col| {
                format!(
                    "{}:{}",
                    col.name.as_ref(),
                    <&str>::from(type_name_text(&col.kind))
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        lines.push(format!(
            "contract #{} #{} {signature}",
            u64::from(contract.first),
            u64::from(contract.result)
        ));
    }
    let emit = program.emit;
    let keys = emit
        .key
        .iter()
        .map(AsRef::as_ref)
        .collect::<Vec<&str>>()
        .join(",");
    lines.push(format!(
        "emit #{} {} {keys}",
        identity(&emit.step)?,
        emit.subject.as_ref()
    ));
    if !lines.iter().map(String::as_str).eq(expected.lines()) {
        return Err(ReplayError::new(format!(
            "{} linked plan differs from the pinned answer: {}",
            query.source,
            lines.join("; ")
        )));
    }
    Ok(())
}

/// Four checked roots share three pinned answers. The first pair must agree on the full expansion.
pub(crate) struct SyntaxPathReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for SyntaxPathReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.syntax_path");
    type Prepared = (CheckService<Environment<I>>, [QueryRequest; 4]);
    type Expected = [String; 3];
    type Output<'a> = [Result<CheckedQuery, CheckError>; 4];

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let documents = fixtures::documents(capture)?;
        let requests: [QueryRequest; 4] =
            documents.try_into().map_err(|roots: Vec<QueryRequest>| {
                ReplayError::new(format!(
                    "expected four syntax path roots, found {}",
                    roots.len()
                ))
            })?;
        if capture.operation_count(Self::OPERATION)? != 4 {
            return Err(ReplayError::new(
                "syntax path operation count must match the four captured roots",
            ));
        }
        Ok(Preparation {
            prepared: (check::checker(kit), requests),
            expected: [
                fixtures::text(capture, "repeated.plan")?.to_owned(),
                fixtures::text(capture, "fragment.plan")?.to_owned(),
                fixtures::text(capture, "chained.plan")?.to_owned(),
            ],
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .1
            .each_ref()
            .map(|request| state.0.check(request.clone()))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let [desugared, handwritten, fragment, chained] = actual;
        let [repeated, parameter, chain] = expected;
        checks.check(
            "syntax-path-desugaring-equivalence",
            verify_plan("syntax-path-desugared", desugared, repeated).and(verify_plan(
                "syntax-path-handwritten",
                handwritten,
                repeated,
            )),
        );
        checks.check(
            "syntax-path-fragment-parameter",
            verify_plan("syntax-path-fragment", fragment, parameter),
        );
        checks.check(
            "syntax-path-text-source-and-chaining",
            verify_plan("syntax-path-chained", chained, chain),
        );
    }
}

/// Isolate the written program parser before syntax desugaring.
pub(crate) struct ProgramReplay;
impl ReplayCase<RecordingKit> for ProgramReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.root-program");
    type Prepared = RootInput;
    type Expected = (Vec<String>, Vec<String>);
    type Output<'a> = (&'a QuerySourceId, Result<WrittenProgram, SyntaxError>);
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = super::ryo_ql_syntax::primary(capture)?;
        Ok(Preparation {
            prepared: RootInput {
                request: data.prepared,
                reader: check::grammar(kit.at_point("ryo_ryoql::program_text::service::program")),
            },
            expected: data.expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let doc = &state.request.text;
        (
            ryo_ql_syntax::root_id(doc),
            state.reader.read_program(ryo_ql_syntax::root(doc)),
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        ReadReplay::<ComponentKit>::verify(expected, actual, checks);
    }
}

/// Read the same primary document through the inner grammar.
pub(crate) struct RootInput {
    /// Original source bundle.
    request: QueryRequest,
    /// Root-selected document reader.
    reader: <Environment<ComponentKit> as RyoQlSyntaxEnv>::Documents,
}

/// Read the first named module before the syntax layer attaches its source ID.
pub(crate) struct ModuleReplay;
/// Restored module and its dedicated recorder.
pub(crate) struct ModuleInput {
    /// Name in the original catalog.
    id: QuerySourceId,
    /// Original UTF-8 bytes.
    source: String,
    /// Reader selecting just the fragment entry clock.
    reader: <Environment<ComponentKit> as RyoQlSyntaxEnv>::Documents,
}
impl ReplayCase<RecordingKit> for ModuleReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.module-program");
    type Prepared = ModuleInput;
    type Expected = (String, String);
    type Output<'a> = (&'a QuerySourceId, Result<FragmentProgram, SyntaxError>);
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let request = fixtures::documents(capture)?
            .into_iter()
            .next()
            .ok_or_else(|| ReplayError::new("missing primary root"))?;
        let source = ryo_ql_syntax::sources(ryo_ql_syntax::modules(&request.text))
            .next()
            .ok_or_else(|| ReplayError::new("missing primary fragment"))?;
        let prefix = format!("FRAGMENT\t{}\t", source.name);
        let mut signatures = fixtures::text(capture, "expected.capture")?
            .lines()
            .filter(|row| row.starts_with(&prefix));
        let expected = signatures
            .next()
            .ok_or_else(|| ReplayError::new("missing captured module signature"))?
            .to_owned();
        if signatures.any(|row| row != expected) {
            return Err(ReplayError::new(
                "conflicting captured signatures for the same module",
            ));
        }
        let column_prefix = format!(
            "checking\t{}\t{}\t",
            ryo_ryoql::ryo_ql_syntax::service::root_id(&request.text),
            source.name
        );
        let mut outputs = fixtures::text(capture, "front.capture")?
            .lines()
            .filter_map(|line| line.strip_prefix(&column_prefix));
        let columns = outputs
            .next()
            .ok_or_else(|| ReplayError::new("missing captured module output columns"))?
            .to_owned();
        if outputs.any(|row| row != columns) {
            return Err(ReplayError::new(
                "conflicting captured output columns for the same module",
            ));
        }
        Ok(Preparation {
            prepared: ModuleInput {
                id: source.name.clone(),
                source: <&str>::from(source.text).to_owned(),
                reader: check::grammar(
                    kit.at_point("ryo_ryoql::program_text::service::fragment_program"),
                ),
            },
            expected: (expected, columns),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        (
            &state.id,
            state.reader.read_module(state.source.as_str().into()),
        )
    }
    fn verify<'a>(
        expected: &Self::Expected,
        (id, actual): Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        let (row, columns) = actual.map_or_else(
            |error| (error.to_string(), error.to_string()),
            |module| {
                let row = format!(
                    "FRAGMENT\t{id}\t{}\t{}\t{}\t{}\t{}",
                    module.imports.len(),
                    module.inputs.len(),
                    module.parameters.len(),
                    module.steps.len(),
                    module.result.step.0
                );
                let columns = module
                    .output
                    .columns
                    .iter()
                    .map(|column| {
                        format!(
                            "{}={}",
                            column.name.as_ref(),
                            <&str>::from(type_name_text(&column.kind))
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                (row, columns)
            },
        );
        check::matches_rows(
            checks,
            "written-module-signature",
            std::slice::from_ref(&expected.0),
            &[row],
        );
        check::matches_rows(
            checks,
            "written-module-output-columns",
            std::slice::from_ref(&expected.1),
            &[columns],
        );
    }
}
