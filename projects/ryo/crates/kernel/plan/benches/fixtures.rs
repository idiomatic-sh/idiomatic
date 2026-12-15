//! Construct plan replay inputs and independent counterexamples.
use crate::suites::kind_check::CorpusInputs;
use instrumentation::{Instruments, Off};
use ryo_operators::{
    CaptureSeparator, CompareService, ConstantEntry, ConstantEntryKey, EdgeKeys, FunctionItems,
    LiteralText, OperatorCall, OperatorCatalogService, OperatorItems, OperatorLookup, OperatorName,
    OptionalColumn, PlanConstant, PlanNumber, WholeNumber,
};
use ryo_plan::KindCheckService;
use ryo_plan::arguments::interface::ArgumentsServicePort;
use ryo_plan::arguments::types::{
    ArgKey, ArgKeyRef, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling,
};
use ryo_plan::captures::interface::CapturesServicePort;
use ryo_plan::deduplication::interface::DeduplicationServicePort;
use ryo_plan::expansion::interface::ExpansionServicePort;
use ryo_plan::lower::interface::{LowerServicePort, MergeServicePort, MergeSessionsServicePort};
use ryo_plan::lower::types::{LowerParts, PlanLoweringError};
use ryo_plan::operators::interface::OperatorsServicePort;
use ryo_plan::parsers::interface::ParsersServicePort;
use ryo_plan::text_ops::interface::TextOpsServicePort;
use ryo_relations::CatalogService;
use ryo_replay::{RecordingKit, ReplayError};
use ryo_ryoql::Argument;
use ryo_table::table::types::ColumnName;

/// Change one placement, keeping the scope counts, rule identities and rows intact.
pub(crate) fn change_cut(row: &mut String) -> Result<(), ReplayError> {
    let (_, after) = row
        .split_once("\tcut=")
        .ok_or_else(|| ReplayError::new("missing plan cut"))?;
    let cut = after
        .split(['\t', '\n'])
        .next()
        .ok_or_else(|| ReplayError::new("missing cut value"))?;
    let wrong = if cut == "file-local" {
        "project-only"
    } else {
        "file-local"
    };
    *row = row.replacen(&format!("\tcut={cut}"), &format!("\tcut={wrong}"), 1);
    Ok(())
}

/// Change one projected name without changing the column count or any later fields.
pub(crate) fn change_heading(rows: &mut [String]) -> Result<(), ReplayError> {
    let row = rows
        .first_mut()
        .ok_or_else(|| ReplayError::new("no heading row"))?;
    let (before, fields) = row
        .split_once("\theadings=")
        .ok_or_else(|| ReplayError::new("missing projected headings"))?;
    let end = fields.find([',', '\t', '\n']).unwrap_or(fields.len());
    let (first, rest) = fields.split_at(end);
    *row = format!("{before}\theadings={first}_wrong{rest}");
    Ok(())
}

/// Logical summaries expose totals only. Keep all binding sizes and mapped steps unchanged.
pub(crate) fn change_merged_nodes(rows: &mut [String]) -> Result<(), ReplayError> {
    let row = rows
        .first_mut()
        .ok_or_else(|| ReplayError::new("no logical result"))?;
    let (before, after) = row
        .split_once("\tnodes=")
        .ok_or_else(|| ReplayError::new("missing merged nodes"))?;
    let (nodes, rest) = after
        .split_once('\t')
        .ok_or_else(|| ReplayError::new("missing logical mapping"))?;
    let count = nodes
        .parse::<usize>()
        .map_err(|error| ReplayError::new(error.to_string()))?;
    *row = format!("{before}\tnodes={}\t{rest}", count ^ 1_usize);
    Ok(())
}

// Unit tests, contracts and replays mirror this wiring so each target selects its recorder.

/// The pack, both roots, and their linked modules are prepared before timing.
pub(crate) struct PackInput<X> {
    /// Public expansion service with the selected recorder.
    pub(crate) expander: X,
    /// Corpus declarations and compiled modules.
    pub(crate) inputs: CorpusInputs,
}

/// Concrete merge session wiring real domain collaborators over `I`.
pub(crate) struct Environment<I> {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: I,
}

impl<I> MergeSessionsServicePort for Environment<I>
where
    I: Instruments,
{
    fn merge(&self) -> impl MergeServicePort {
        let normalization = ryo_plan::factory::new(&self.instruments).canonical();
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

/// Construct the production lowerer over the supplied measuring kit.
pub(crate) fn service<I>(kit: I) -> impl LowerServicePort
where
    I: Instruments,
{
    ryo_plan::factory::new(LowerParts {
        sessions: Environment {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(OperatorItems::all(), Off),
            instruments: kit.clone(),
        },
        expand: build_expansion(
            CatalogService,
            OperatorCatalogService::new(OperatorItems::all(), Off),
            kit.clone(),
        ),
        kind_check: KindCheckService::new(
            CatalogService,
            CompareService::new(FunctionItems::all(), Off),
            kit.clone(),
        ),
        typing: ryo_plan::factory::new((
            ryo_relations::factory::new(kit.clone()),
            ryo_plan::factory::new(kit.clone()).sessions(),
        ))
        .typing(),
        passes: ryo_plan::factory::new(kit.clone()).passes(),
        partition: ryo_plan::factory::new(kit.clone()).partition(),
        instruments: kit,
    })
    .lower()
}

/// Wire the row parser and text builder to the same argument policy.
fn operator_calls<I>(
    arguments: impl ArgumentsServicePort + Clone,
    kit: I,
) -> impl OperatorsServicePort
where
    I: Instruments,
{
    let parsers = ryo_plan::factory::new((arguments.clone(), kit.clone())).parsers();
    let text = ryo_plan::factory::new((arguments.clone(), parsers.clone(), kit.clone())).text_ops();
    ryo_plan::factory::new((arguments, parsers, text, kit)).operator_calls()
}

/// Build the fixture expander with the selected instruments.
pub(crate) fn build_expansion<I>(
    catalog: CatalogService,
    operators: OperatorCatalogService<Off>,
    kit: I,
) -> impl ExpansionServicePort
where
    I: Instruments,
{
    let arguments = ryo_plan::factory::new(kit.clone()).arguments();
    let calls = operator_calls(arguments.clone(), kit.clone());
    ryo_plan::factory::new((catalog, operators, arguments, calls, kit)).expansion()
}

/// Replay the same policies used by the expander, with direct access to each contract.
pub(crate) struct DecodingInput<A, P, T, B> {
    /// Projection with repeated arguments from the corpus control query.
    projection: Vec<Argument>,
    /// Syntax kind used for literal, map and table values.
    kind: String,
    /// Production components bound before preparation.
    selected: Decoders<A, P, T, B>,
}

/// Typed argument policy and selected builders.
pub(crate) struct Decoders<A, P, T, B> {
    /// Primitive argument reads.
    reader: A,
    /// Structured values.
    parser: P,
    /// Text operators.
    text: T,
    /// General operator calls.
    calls: B,
}

/// Supply a constant under the name used by the operator.
fn named(name: &str, value: PlanConstant) -> LoweredArg {
    LoweredArg {
        name: ArgKey(name.to_owned()),
        value: LoweredArgValue::Constant(value),
    }
}

/// Supply a step reference.
fn step(name: &str, index: usize) -> LoweredArg {
    LoweredArg {
        name: ArgKey(name.to_owned()),
        value: LoweredArgValue::Step(index.into()),
    }
}

/// Preserve literal spelling in an argument value.
fn literal(value: &str) -> PlanConstant {
    PlanConstant::Text(LiteralText::from(value.to_owned()))
}

/// Preserve the specified column or value order.
fn list(values: &[&str]) -> PlanConstant {
    PlanConstant::List(values.iter().map(|value| literal(value)).collect())
}

/// Build a named mapping for projected columns, extensions and captures.
fn mapping(key: &str, value: PlanConstant) -> PlanConstant {
    PlanConstant::Map(vec![ConstantEntry {
        key: ConstantEntryKey::from(key.to_owned()),
        value,
    }])
}

/// Derive written input order from the supplied step arguments.
fn given(operator: &'static str, arguments: Vec<LoweredArg>) -> GivenArgs<'static> {
    let written_inputs = arguments
        .iter()
        .filter_map(|arg| match arg.value {
            LoweredArgValue::Step(number) => Some(number),
            LoweredArgValue::Constant(_) => None,
        })
        .collect();
    GivenArgs {
        operator: OperatorSpelling(operator),
        arguments,
        written_inputs,
    }
}

/// Compare complete lists in order, including any unexpected elements.
fn names<T>(values: &[T]) -> String
where
    T: AsRef<str>,
{
    values
        .iter()
        .map(AsRef::as_ref)
        .collect::<Vec<_>>()
        .join(",")
}

/// Select the same primitive reader, parsers and text builder for every decoder.
pub(crate) fn decoders(
    kit: RecordingKit,
) -> Decoders<
    impl ArgumentsServicePort + DeduplicationServicePort,
    impl ParsersServicePort + CapturesServicePort,
    impl TextOpsServicePort,
    impl OperatorsServicePort,
> {
    let reader = ryo_plan::factory::new(kit.clone()).arguments();
    let parser = ryo_plan::factory::new((reader.clone(), kit.clone())).parsers();
    let text_builder =
        ryo_plan::factory::new((reader.clone(), parser.clone(), kit.clone())).text_ops();
    let calls = ryo_plan::factory::new((reader.clone(), parser.clone(), text_builder.clone(), kit))
        .operator_calls();
    Decoders {
        reader,
        parser,
        text: text_builder,
        calls,
    }
}

impl<A, P, T, B> DecodingInput<A, P, T, B>
where
    A: ArgumentsServicePort + DeduplicationServicePort,
    P: ParsersServicePort + CapturesServicePort,
    T: TextOpsServicePort,
    B: OperatorsServicePort,
{
    /// Pair the capture with the already selected decoding policy.
    pub(crate) fn new(
        projection: Vec<Argument>,
        kind: String,
        selected: Decoders<A, P, T, B>,
    ) -> Self {
        Self {
            projection,
            kind,
            selected,
        }
    }

    /// Compare selected positions, value types and diagnostics for missing values.
    pub(crate) fn primitives(&self) -> Result<String, PlanLoweringError> {
        let selected = self.selected.reader.deduplicate_args(&self.projection);
        let positions = selected
            .iter()
            .map(|arg| {
                self.projection
                    .iter()
                    .position(|item| std::ptr::eq(item, *arg))
                    .map_or_else(|| String::from("foreign"), |index| index.to_string())
            })
            .collect::<Vec<_>>()
            .join(",");
        let mut args = given(
            "capture",
            vec![
                step("from", 3),
                named("path", literal("file")),
                named("pattern", literal(&self.kind)),
                named("captures", list(&["word", "line"])),
                named("separator", literal("/")),
            ],
        );
        let from = self
            .selected
            .reader
            .take_step(&mut args, ArgKeyRef("from"))?;
        let path = self
            .selected
            .reader
            .take_column(&mut args, ArgKeyRef("path"))?;
        let pattern = self
            .selected
            .reader
            .take_text(&mut args, ArgKeyRef("pattern"))?;
        let captures = self
            .selected
            .reader
            .take_columns(&mut args, ArgKeyRef("captures"))?;
        let CaptureSeparator::Written(separator) = self
            .selected
            .reader
            .take_capture_separator(&mut args, ArgKeyRef("separator"))?
        else {
            return Ok(String::from("missing separator"));
        };
        let absent = self.selected.reader.has_arg(&args, ArgKeyRef("path"));
        let missing = self.selected.reader.arg_err(&args, ArgKeyRef("path"));
        let Err(refusal) = self
            .selected
            .reader
            .take_column(&mut args, ArgKeyRef("path"))
        else {
            return Ok(String::from("consumed argument accepted twice"));
        };
        let PlanLoweringError::OperatorArgument { operator, argument } = &refusal else {
            return Err(refusal);
        };
        if refusal != missing || !args.arguments.is_empty() {
            return Ok(String::from("incorrect refusal or leftover arguments"));
        }
        Ok(format!(
            "DECODE\tselected={positions}\tfrom={}\tpath={}\tpattern={}\tcaptures={}\tseparator={}\tconsumed={absent:?}\terror={}.{}",
            usize::from(from),
            path.as_ref(),
            pattern.as_ref(),
            names(&captures),
            separator.as_ref(),
            operator.as_ref(),
            argument.as_ref()
        ))
    }

    /// Exercise optional values and the two distinct list representations.
    pub(crate) fn values(&self) -> Result<String, PlanLoweringError> {
        let mut args = given(
            "values",
            vec![
                named("kind", literal(&self.kind)),
                named("labels", list(&["b", "a"])),
                named("output", literal("match")),
                named(
                    "width",
                    PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(8_i64))),
                ),
            ],
        );
        let value = self
            .selected
            .reader
            .take_constant(&mut args, ArgKeyRef("kind"))?;
        let kind = self
            .selected
            .reader
            .require_text(&args, ArgKeyRef("kind"), value)?;
        let labels = self
            .selected
            .reader
            .take_texts(&mut args, ArgKeyRef("labels"))?;
        let width = self
            .selected
            .reader
            .take_whole(&mut args, ArgKeyRef("width"))?;
        let OptionalColumn::Written(output) = self
            .selected
            .reader
            .take_optional_column(&mut args, ArgKeyRef("output"))?
        else {
            return Ok(String::from("missing optional output"));
        };
        let omitted = self
            .selected
            .reader
            .take_optional_column(&mut args, ArgKeyRef("base-line"))?;
        let separator = self
            .selected
            .reader
            .take_capture_separator(&mut args, ArgKeyRef("separator"))?;
        Ok(format!(
            "DECODE\tkind={}\tlabels={}\twidth={}\toutput={}\tbase={omitted:?}\tseparator={separator:?}",
            kind.as_ref(),
            names(&labels),
            i64::from(width),
            output.as_ref()
        ))
    }

    /// Decode both sides of a graph edge and an ordered join.
    pub(crate) fn graph(&self) -> Result<String, PlanLoweringError> {
        let direction = self.selected.parser.take_direction(&mut given(
            "axis",
            vec![named("direction", literal("ancestor"))],
        ))?;
        let mut join = given(
            "as-of",
            vec![
                named("bound", literal("at-or-before")),
                named("output", mapping("hit", list(&["right", "span"]))),
            ],
        );
        let bound = self.selected.parser.take_bound(&mut join)?;
        let outputs = self.selected.parser.take_output_columns(&mut join)?;
        let [column] = outputs.as_slice() else {
            return Ok(String::from("wrong join arity"));
        };
        let edge = self.selected.parser.take_edges(&mut given(
            "closure",
            vec![
                step("edges", 5),
                named("source", literal("parent")),
                named("destination", literal("child")),
                named("keys", list(&["file", "scope"])),
            ],
        ))?;
        let EdgeKeys::Written(keys) = edge.keys else {
            return Ok(String::from("missing graph keys"));
        };
        Ok(format!(
            "DECODE\tdirection={direction:?}\tbound={bound:?}\t{}={:?}.{}\tedges={}:{}->{}\tkeys={}",
            column.name.as_ref(),
            column.side,
            column.column.as_ref(),
            usize::from(edge.edges),
            edge.source.as_ref(),
            edge.destination.as_ref(),
            names(&keys)
        ))
    }

    /// Decode ordering, columns and comparison direction.
    pub(crate) fn ordering(&self) -> Result<String, PlanLoweringError> {
        let group = self.selected.parser.take_group_order(&mut given(
            "group-min",
            vec![
                step("from", 2),
                named("keys", list(&["file", "id"])),
                named("order", literal("line")),
            ],
        ))?;
        let by = self.selected.parser.take_order_by(&mut given(
            "order",
            vec![named(
                "by",
                PlanConstant::List(vec![
                    list(&["path", "natural-folded", "desc"]),
                    list(&["line", "number"]),
                ]),
            )],
        ))?;
        let comparisons = by
            .iter()
            .map(|key| format!("{}:{:?}:{:?}", key.column.as_ref(), key.kind, key.direction))
            .collect::<Vec<_>>()
            .join(",");
        Ok(format!(
            "DECODE\tgroup={}:{}:{}\tby={comparisons}",
            usize::from(group.from),
            names(&group.keys),
            group.order.as_ref()
        ))
    }

    /// Use the captured kind as both a row cell and an extended value.
    pub(crate) fn tables(&self) -> Result<String, PlanLoweringError> {
        let columns = [
            ColumnName::from("word".to_owned()),
            ColumnName::from("key".to_owned()),
        ];
        let rows = self.selected.parser.take_constant_rows(
            &mut given(
                "rows",
                vec![named(
                    "from",
                    PlanConstant::List(vec![
                        list(&[&self.kind, "first"]),
                        list(&["other", "second"]),
                    ]),
                )],
            ),
            &columns,
        )?;
        let cells = rows
            .iter()
            .map(|row| names(&row.cells))
            .collect::<Vec<_>>()
            .join("|");
        let values = self.selected.parser.take_extended_values(&mut given(
            "extend",
            vec![named("values", mapping("kind", literal(&self.kind)))],
        ))?;
        let captures = self.selected.parser.take_capture_texts(&mut given(
            "source-matches",
            vec![named("capture-texts", mapping("group", literal("matched")))],
        ))?;
        let ([value], [capture]) = (values.as_slice(), captures.as_slice()) else {
            return Ok(String::from("wrong map arity"));
        };
        let PlanConstant::Text(word) = &value.value else {
            return Ok(String::from("wrong extended value"));
        };
        Ok(format!(
            "DECODE\tcells={cells}\textend={}={}\tcapture={}={}",
            value.name.as_ref(),
            word.as_ref(),
            capture.group.as_ref(),
            capture.output.as_ref()
        ))
    }

    /// Check both public operator builders independently of pack admission.
    pub(crate) fn builders(&self) -> Result<String, PlanLoweringError> {
        let query = given(
            "project",
            vec![step("from", 1), named("columns", list(&["span", "file"]))],
        );
        let project = self.selected.calls.build_operator_call(
            OperatorLookup::Named(OperatorName::Project),
            query.operator,
            query.arguments,
            query.written_inputs,
        )?;
        let mut args = given(
            "span-bounds",
            vec![
                step("from", 1),
                named("span", literal("span")),
                named("start-output", literal("lo")),
                named("end-output", literal("hi")),
            ],
        );
        let span = self
            .selected
            .text
            .build_text_and_tree_call(&mut args, OperatorName::SpanBounds)?;
        let (OperatorCall::Project(project), OperatorCall::SpanBounds(bounds)) = (project, span)
        else {
            return Ok(String::from("unexpected operator"));
        };
        Ok(format!(
            "DECODE\tproject={}:{}\tbounds={}:{}:{},{}\tremaining={}",
            usize::from(project.from),
            names(&project.columns),
            usize::from(bounds.from),
            bounds.span.as_ref(),
            bounds.start_output.as_ref(),
            bounds.end_output.as_ref(),
            args.arguments.len()
        ))
    }
}

/// Bind the production graph to the replay's clock before preparation.
pub(crate) fn pack_expansion(kit: impl Instruments) -> impl ExpansionServicePort {
    build_expansion(
        CatalogService,
        OperatorCatalogService::new(OperatorItems::all(), Off),
        kit,
    )
}
