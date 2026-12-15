//! Construct plan replay inputs and independent counterexamples.
use instrumentation::{Instruments, Off};
use ryo_operators::{
    CaptureSeparator, ConstantEntry, ConstantEntryKey, EdgeKeys, LiteralText, OperatorCall,
    OperatorLookup, OperatorName, OptionalColumn, PlanConstant, PlanNumber, WholeNumber,
};
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{
    ArgKey, ArgKeyRef, ArgumentsService, BuildOperatorCall as _, BuildTextCall as _,
    DeduplicateArguments as _, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling,
    OperatorsService, ParseArguments as _, ParseCaptures as _, ParsersService, ReadArguments as _,
    TextOpsService, lower::types::PlanLoweringError,
};
use ryo_plan::{LowerParts, LowerService};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_replay::RecordingKit;
use ryo_replay::ReplayError;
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
/// Structured argument parser selected for these fixtures.
type FixtureParsers<I> = ParsersService<ArgumentsService<I>, I>;

/// Operator builders sharing the fixture's recorder.
type FixtureCalls<I> = OperatorsService<
    ArgumentsService<I>,
    FixtureParsers<I>,
    TextOpsService<ArgumentsService<I>, FixtureParsers<I>, I>,
    I,
>;

/// Plan expansion selected for these fixtures.
type FixtureExpansion<I> = ryo_plan::ExpansionService<
    CatalogService,
    OperatorCatalogService<Off>,
    ArgumentsService<I>,
    FixtureCalls<I>,
    I,
>;

/// Concrete [`LowerEnv`] wiring real domain collaborators over `I`.
pub(crate) struct Environment<I> {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: I,
}

impl<I> LowerEnv for Environment<I>
where
    I: Instruments,
{
    type Expand = FixtureExpansion<I>;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, I>;
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<I>,
    >;
    type Passes = PassesService<I>;
    type Partition = PartitionService<I>;
    type Instruments = I;
}

impl<I> ryo_plan::lower::interface::MergeSessionsServicePort for Environment<I>
where
    I: Instruments,
{
    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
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

/// Construct the production [`LowerService`] over the supplied measuring kit.
pub(crate) fn service<I>(kit: I) -> LowerService<Environment<I>>
where
    I: Instruments,
{
    ryo_plan::factory::new(LowerParts {
        sessions: Environment {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            instruments: kit.clone(),
        },
        expand: build_expansion(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            kit.clone(),
        ),
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            kit.clone(),
        ),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(kit.clone()),
        ))
        .typing(),
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit,
    })
    .lower()
}

/// Wire the row parser and text builder to the same argument policy.
fn operator_calls<I>(arguments: ArgumentsService<I>, kit: I) -> FixtureCalls<I>
where
    I: Instruments,
{
    let parsers = ParsersService::new(arguments.clone(), kit.clone());
    let text = TextOpsService::new(arguments.clone(), parsers.clone(), kit.clone());
    OperatorsService::new(arguments, parsers, text, kit)
}

/// Build the fixture expander with the selected instruments.
pub(crate) fn build_expansion<I>(
    catalog: CatalogService,
    operators: OperatorCatalogService<Off>,
    kit: I,
) -> FixtureExpansion<I>
where
    I: Instruments,
{
    let arguments = ArgumentsService::new(kit.clone());
    let calls = operator_calls(arguments.clone(), kit.clone());
    ryo_plan::ExpansionService::new(catalog, operators, arguments, calls, kit)
}

/// Replay the same policies used by the expander, with direct access to each contract.
pub(crate) struct DecodingInput {
    /// Projection with repeated arguments from the corpus control query.
    projection: Vec<Argument>,
    /// Syntax kind used for literal, map and table values.
    kind: String,
    /// Resolve names and consume typed values.
    reader: ArgumentsService<RecordingKit>,
    /// Parse graph, ordering and table arguments.
    parser: FixtureParsers<RecordingKit>,
    /// Build the span projection.
    text:
        TextOpsService<ArgumentsService<RecordingKit>, FixtureParsers<RecordingKit>, RecordingKit>,
    /// Build the column projection.
    calls: FixtureCalls<RecordingKit>,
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

impl DecodingInput {
    /// Share the selected parser and text builder across direct requests and operator calls.
    pub(crate) fn new(projection: Vec<Argument>, kind: String, kit: RecordingKit) -> Self {
        let reader = ArgumentsService::new(kit.clone());
        let parser = ParsersService::new(reader.clone(), kit.clone());
        let text_builder = TextOpsService::new(reader.clone(), parser.clone(), kit.clone());
        let calls =
            OperatorsService::new(reader.clone(), parser.clone(), text_builder.clone(), kit);
        Self {
            projection,
            kind,
            reader,
            parser,
            text: text_builder,
            calls,
        }
    }

    /// Compare selected positions, value types and diagnostics for missing values.
    pub(crate) fn primitives(&self) -> Result<String, PlanLoweringError> {
        let selected = self.reader.deduplicate_args(&self.projection);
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
        let from = self.reader.take_step(&mut args, ArgKeyRef("from"))?;
        let path = self.reader.take_column(&mut args, ArgKeyRef("path"))?;
        let pattern = self.reader.take_text(&mut args, ArgKeyRef("pattern"))?;
        let captures = self.reader.take_columns(&mut args, ArgKeyRef("captures"))?;
        let CaptureSeparator::Written(separator) = self
            .reader
            .take_capture_separator(&mut args, ArgKeyRef("separator"))?
        else {
            return Ok(String::from("missing separator"));
        };
        let absent = self.reader.has_arg(&args, ArgKeyRef("path"));
        let missing = self.reader.arg_err(&args, ArgKeyRef("path"));
        let Err(refusal) = self.reader.take_column(&mut args, ArgKeyRef("path")) else {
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
        let value = self.reader.take_constant(&mut args, ArgKeyRef("kind"))?;
        let kind = self.reader.require_text(&args, ArgKeyRef("kind"), value)?;
        let labels = self.reader.take_texts(&mut args, ArgKeyRef("labels"))?;
        let width = self.reader.take_whole(&mut args, ArgKeyRef("width"))?;
        let OptionalColumn::Written(output) = self
            .reader
            .take_optional_column(&mut args, ArgKeyRef("output"))?
        else {
            return Ok(String::from("missing optional output"));
        };
        let omitted = self
            .reader
            .take_optional_column(&mut args, ArgKeyRef("base-line"))?;
        let separator = self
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
        let direction = self.parser.take_direction(&mut given(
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
        let bound = self.parser.take_bound(&mut join)?;
        let outputs = self.parser.take_output_columns(&mut join)?;
        let [column] = outputs.as_slice() else {
            return Ok(String::from("wrong join arity"));
        };
        let edge = self.parser.take_edges(&mut given(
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
        let group = self.parser.take_group_order(&mut given(
            "group-min",
            vec![
                step("from", 2),
                named("keys", list(&["file", "id"])),
                named("order", literal("line")),
            ],
        ))?;
        let by = self.parser.take_order_by(&mut given(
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
        let rows = self.parser.take_constant_rows(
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
        let values = self.parser.take_extended_values(&mut given(
            "extend",
            vec![named("values", mapping("kind", literal(&self.kind)))],
        ))?;
        let captures = self.parser.take_capture_texts(&mut given(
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
        let project = self.calls.build_operator_call(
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
