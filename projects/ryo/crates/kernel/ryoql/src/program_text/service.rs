//! Read complete root and fragment documents with their written steps and identities.
use crate::program::service::{identified, identity_of, owned, spelling};
use crate::program::types::{FragmentProgram, ImportDeclaration, LetStep, WrittenProgram};
use crate::program_line::service::{FragmentLine, ProgramLine, fragment_line, line};
use crate::query_syntax::types::{
    ArgumentValue, Call, ColumnReference, Columns, Condition, Expression, Filter, Join, JoinKey,
    Joining, QuerySource, Renaming, Select, SelectColumn, SelectedValue, SourceReference,
    WrittenOperand, WrittenTest,
};
use crate::query_tokens::types::{
    Attribution, ByteOffset, Linking, QuerySpan, StepIdentified, StepIdentity, StepName,
    StepSpelling, WrittenLiteral, WrittenRelation,
};
use crate::syntax::constants::expectation;
use crate::syntax::errors::SyntaxError;
use instrumentation::Instruments;
use ryo_operators::{AliasName, SourceAlias};
use ryo_table::ColumnName;
use std::collections::{BTreeMap, BTreeSet};
use winnow::ascii::multispace0;
use winnow::combinator::{eof, opt};
use winnow::prelude::*;
use winnow::stream::LocatingSlice;
/// Converts a parser failure into a source span and user-facing message.
pub(crate) fn unreadable(
    error: &winnow::error::ParseError<LocatingSlice<&'_ str>, winnow::error::ContextError>,
) -> SyntaxError {
    let said = error.inner().to_string();
    SyntaxError::Unreadable {
        span: QuerySpan {
            start: ByteOffset::from(error.offset()),
            end: ByteOffset::from(error.offset()),
        },
        message: if said.is_empty() {
            expectation().to_owned().into()
        } else {
            said.into()
        },
    }
}

/// Parse one root document into a written program.
pub(crate) struct ProgramReader<'i, I> {
    /// Instruments supplied by the syntax reader.
    instruments: &'i I,
}
impl<'i, I: Instruments> ProgramReader<'i, I> {
    /// Borrow the syntax reader's instruments for this document.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
    /// The whole text: lines until the end, put together as parameters, steps and the one `emit`.
    pub(crate) fn program(
        &self,
        input: &mut LocatingSlice<&'_ str>,
    ) -> ModalResult<WrittenProgram> {
        let point = concat!(module_path!(), stringify!(::program)).into();
        self.instruments.measure(point, || {
            let mut parameters = Vec::new();
            let mut imports = Vec::new();
            let mut steps = Vec::new();
            let mut emit = None;
            let mut observations = Vec::new();
            loop {
                multispace0.void().parse_next(input)?;
                if opt(eof).parse_next(input)?.is_some() {
                    break;
                }
                match line.parse_next(input)? {
                    ProgramLine::Import(import) => imports.push(import),
                    ProgramLine::Parameter(parameter) => parameters.push(parameter),
                    ProgramLine::Step(step) => steps.push(step),
                    ProgramLine::Observe(output) => observations.push(output),
                    ProgramLine::Emit(found) => {
                        if emit.replace(found).is_some() {
                            return Err(winnow::error::ErrMode::Cut(
                                winnow::error::ContextError::new(),
                            ));
                        }
                    }
                }
            }
            match emit {
                Some(mut emit) => {
                    assign_step_identities(&mut steps, &mut emit.step);
                    for output in &mut observations {
                        output.step.1 = identified(
                            steps
                                .iter()
                                .rev()
                                .find(|step| step.name.0 == output.step.0)
                                .and_then(|step| identity_of(step.name.1)),
                        );
                    }
                    Ok(WrittenProgram {
                        linked: Linking::Unlinked,
                        imports,
                        origins: Vec::new(),
                        fragment_contracts: Vec::new(),
                        step_origins: BTreeMap::new(),
                        observations,
                        emit_origin: Attribution::Unlocated,
                        parameters,
                        steps,
                        emit,
                    })
                }
                None => Err(winnow::error::ErrMode::Cut(
                    winnow::error::ContextError::new(),
                )),
            }
        })
    }
}

/// A fragment module document: signature, steps and the one returned step.
pub(crate) fn fragment_program(input: &mut LocatingSlice<&'_ str>) -> ModalResult<FragmentProgram> {
    let mut imports = Vec::new();
    let mut inputs = Vec::new();
    let mut parameters = Vec::new();
    let mut output = None;
    let mut output_span = None;
    let mut steps = Vec::new();
    let mut result = None;
    loop {
        multispace0.void().parse_next(input)?;
        if opt(eof).parse_next(input)?.is_some() {
            break;
        }
        match fragment_line.parse_next(input)? {
            FragmentLine::Import(value) => imports.push(value),
            FragmentLine::Input(value) => inputs.push(value),
            FragmentLine::Parameter(value) => parameters.push(value),
            FragmentLine::Output {
                signature: value,
                span,
            } => {
                if output.replace(value).is_some() || output_span.replace(span).is_some() {
                    return Err(winnow::error::ErrMode::Cut(
                        winnow::error::ContextError::new(),
                    ));
                }
            }
            FragmentLine::Step(value) => steps.push(value),
            FragmentLine::Return(value) => {
                if result.replace(value).is_some() {
                    return Err(winnow::error::ErrMode::Cut(
                        winnow::error::ContextError::new(),
                    ));
                }
            }
        }
    }
    match (output, output_span, result) {
        (Some(output), Some(output_span), Some(mut result)) => {
            assign_step_identities(&mut steps, &mut result.step);
            Ok(FragmentProgram {
                imports,
                inputs,
                parameters,
                output,
                output_span,
                steps,
                result,
            })
        }
        (None, _, _) | (Some(_), None, _) | (Some(_), Some(_), None) => Err(
            winnow::error::ErrMode::Cut(winnow::error::ContextError::new()),
        ),
    }
}

/// Gives each definition a source-local identity and binds preceding-step references to that
/// identity. Unknown and forward references remain unresolved for validation.
/// Assigns each local step an identity and resolves only preceding local references.
fn assign_step_identities(steps: &mut [LetStep], result: &mut StepName) {
    for (place, step) in steps.iter_mut().enumerate() {
        step.name.1 = identified(Some(StepIdentity::from(
            u64::try_from(place).unwrap_or(u64::MAX),
        )));
    }
    for place in 0..steps.len() {
        let (preceding, current) = steps.split_at_mut(place);
        if let Some(step) = current.first_mut() {
            match &mut step.expression {
                Expression::Select(select) => {
                    resolve_source_step(&mut select.from, preceding);
                    if let Joining::Joined(join) = &mut select.join {
                        resolve_source_step(&mut join.source, preceding);
                    }
                }
                Expression::Call(_) => {}
            }
        }
    }
    result.1 = identified(
        steps
            .iter()
            .rev()
            .find(|candidate| candidate.name.0 == result.0)
            .and_then(|candidate| identity_of(candidate.name.1)),
    );
}

/// Resolves a step source only when an earlier definition with that name exists.
fn resolve_source_step(source: &mut QuerySource, preceding: &[LetStep]) {
    if let SourceReference::Step(reference) = &mut source.reference {
        reference.1 = identified(
            preceding
                .iter()
                .rev()
                .find(|candidate| candidate.name.0 == reference.0)
                .and_then(|candidate| identity_of(candidate.name.1)),
        );
    }
}

/// Validated arguments extracted from a `syntax_path(...)` call.
struct SyntaxPathArgs {
    /// Starting source step or relation.
    from: SourceReference,
    /// Column on `from` holding the starting node id (defaults to `"id"`).
    id_column: ColumnName,
    /// Non-empty sequence of `syntax-tree` node kinds to traverse.
    kinds: Vec<WrittenLiteral>,
}

/// Zero-based hop ordinal inside one `syntax_path(...)` expansion.
#[derive(Clone, Copy)]
struct HopIndex(usize);

/// Whether `from=$param` is permitted when desugaring `syntax_path(...)`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FromParameterMode {
    /// Fragment modules may bind `from=$name` to a fragment input or scalar relation parameter.
    Allow,
    /// Root queries require a step name or relation string literal for `from`.
    Reject,
}

/// Map a `syntax_path(...)` desugaring fault into a consistent `SyntaxError::Unreadable`.
fn syntax_path_unreadable(error: &crate::syntax::errors::SyntaxPathError) -> SyntaxError {
    SyntaxError::Unreadable {
        span: error.span,
        message: error.fault.to_string().into(),
    }
}

/// Desugars any built-in `syntax_path(...)` calls in a root program into standard `select` steps.
pub(crate) fn desugar_program(mut program: WrittenProgram) -> Result<WrittenProgram, SyntaxError> {
    if has_syntax_path_call(&program.steps, &program.imports) == SyntaxPathPresence::Absent {
        return Ok(program);
    }
    program.steps = desugar_steps(program.steps, FromParameterMode::Reject)
        .map_err(|error| syntax_path_unreadable(&error))?;
    assign_step_identities(&mut program.steps, &mut program.emit.step);
    for output in &mut program.observations {
        output.step.1 = identified(
            program
                .steps
                .iter()
                .rev()
                .find(|step| step.name.0 == output.step.0)
                .and_then(|step| identity_of(step.name.1)),
        );
    }
    Ok(program)
}

/// Desugars any built-in `syntax_path(...)` calls in a fragment module into standard `select` steps.
pub(crate) fn desugar_fragment(
    mut fragment: FragmentProgram,
) -> Result<FragmentProgram, SyntaxError> {
    if has_syntax_path_call(&fragment.steps, &fragment.imports) == SyntaxPathPresence::Absent {
        return Ok(fragment);
    }
    fragment.steps = desugar_steps(fragment.steps, FromParameterMode::Allow)
        .map_err(|error| syntax_path_unreadable(&error))?;
    assign_step_identities(&mut fragment.steps, &mut fragment.result.step);
    Ok(fragment)
}

/// Whether a document contains at least one unshadowed `syntax_path(...)` call.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SyntaxPathPresence {
    /// Contains a built-in `syntax_path` call to expand.
    Present,
    /// Contains no built-in `syntax_path` call.
    Absent,
}

/// Checks whether `steps` contains an unshadowed `syntax_path` call.
fn has_syntax_path_call(steps: &[LetStep], imports: &[ImportDeclaration]) -> SyntaxPathPresence {
    if imports
        .iter()
        .any(|import| spelling(&import.alias) == crate::syntax::constants::SYNTAX_PATH_OP)
    {
        return SyntaxPathPresence::Absent;
    }
    if steps.iter().any(|step| {
        matches!(
            &step.expression,
            Expression::Call(call) if spelling(&call.name) == crate::syntax::constants::SYNTAX_PATH_OP
        )
    }) {
        SyntaxPathPresence::Present
    } else {
        SyntaxPathPresence::Absent
    }
}

/// Expands all `syntax_path(...)` steps into deterministic, non-colliding `select` steps.
fn desugar_steps(
    steps: Vec<LetStep>,
    from_parameter_mode: FromParameterMode,
) -> Result<Vec<LetStep>, crate::syntax::errors::SyntaxPathError> {
    use crate::syntax::constants::{SyntaxPathColumn, SyntaxPathRole};
    let mut used_names: BTreeSet<StepSpelling> =
        steps.iter().map(|step| step.name.0.clone()).collect();
    let mut expanded = Vec::with_capacity(steps.len());
    for step in steps {
        match &step.expression {
            Expression::Call(call)
                if spelling(&call.name) == crate::syntax::constants::SYNTAX_PATH_OP =>
            {
                let args = parse_syntax_path_args(call, from_parameter_mode)?;
                let out_spelling = step.name.0.clone();
                let mut current_source = args.from;
                let mut current_id_col = args.id_column;
                let total = args.kinds.len();
                let final_kind = args.kinds.last().cloned();
                let mut kind_steps: BTreeMap<WrittenLiteral, StepSpelling> = BTreeMap::new();
                for (index, kind) in args.kinds.into_iter().enumerate() {
                    let hop = HopIndex(index);
                    let is_first = index == 0;
                    let is_last = index + 1 == total;
                    let edge_name =
                        fresh_step_name(&mut used_names, &out_spelling, hop, SyntaxPathRole::Edge);
                    let node_name = if is_last {
                        out_spelling.clone()
                    } else {
                        fresh_step_name(&mut used_names, &out_spelling, hop, SyntaxPathRole::Node)
                    };
                    let from_col = if is_first {
                        current_id_col.clone()
                    } else {
                        column_named(SyntaxPathColumn::From)
                    };
                    let join_projection = if is_last {
                        KindProjection::Full
                    } else {
                        KindProjection::IdOnly
                    };
                    expanded.push(build_edge_step(
                        &edge_name,
                        current_source,
                        &from_col,
                        &current_id_col,
                        step.span,
                        call.span,
                    ));
                    let kind_name = if let Some(existing) = kind_steps.get(&kind) {
                        existing.clone()
                    } else {
                        let fresh = fresh_step_name(
                            &mut used_names,
                            &out_spelling,
                            hop,
                            SyntaxPathRole::Kind,
                        );
                        let scan_projection = if final_kind.as_ref() == Some(&kind) {
                            KindProjection::Full
                        } else {
                            KindProjection::IdOnly
                        };
                        expanded.push(build_kind_step(
                            &fresh,
                            kind.clone(),
                            scan_projection,
                            step.span,
                            call.span,
                        ));
                        let _previous = kind_steps.insert(kind, fresh.clone());
                        fresh
                    };
                    expanded.push(build_join_step(
                        &node_name,
                        &edge_name,
                        &kind_name,
                        join_projection,
                        step.span,
                        call.span,
                    ));
                    current_source =
                        SourceReference::Step(StepName(node_name, StepIdentified::Unassigned));
                    current_id_col = column_named(SyntaxPathColumn::Id);
                }
            }
            Expression::Select(_) | Expression::Call(_) => expanded.push(step),
        }
    }
    Ok(expanded)
}

/// Validates and extracts `from`, optional `id`, and non-empty string list `kinds`.
fn parse_syntax_path_args(
    call: &Call,
    from_parameter_mode: FromParameterMode,
) -> Result<SyntaxPathArgs, crate::syntax::errors::SyntaxPathError> {
    use crate::syntax::constants::{SyntaxPathArg, SyntaxPathColumn, syntax_path_arg};
    use crate::syntax::errors::{SyntaxPathError, SyntaxPathFault};
    let fail = |fault| SyntaxPathError {
        span: call.span,
        fault,
    };
    let mut from: Option<SourceReference> = None;
    let mut id_column: Option<ColumnName> = None;
    let mut kinds: Option<Vec<WrittenLiteral>> = None;
    for argument in &call.arguments {
        match syntax_path_arg(spelling(&argument.name).into()) {
            Some(SyntaxPathArg::From) => {
                if from.is_some() {
                    return Err(fail(SyntaxPathFault::DuplicateFrom));
                }
                from = Some(match &argument.value {
                    ArgumentValue::Word(word) => SourceReference::Step(StepName(
                        owned::<StepSpelling>(spelling(word).into()),
                        StepIdentified::Unassigned,
                    )),
                    ArgumentValue::Step(step) => SourceReference::Step(step.clone()),
                    ArgumentValue::Text(relation) if !spelling(relation).trim().is_empty() => {
                        SourceReference::Relation(owned::<WrittenRelation>(
                            spelling(relation).into(),
                        ))
                    }
                    ArgumentValue::Parameter(param)
                        if from_parameter_mode == FromParameterMode::Allow =>
                    {
                        SourceReference::Step(StepName(
                            owned::<StepSpelling>(spelling(param).into()),
                            StepIdentified::Unassigned,
                        ))
                    }
                    ArgumentValue::Text(_)
                    | ArgumentValue::Number(_)
                    | ArgumentValue::Parameter(_)
                    | ArgumentValue::List(_)
                    | ArgumentValue::Map(_) => return Err(fail(SyntaxPathFault::InvalidFrom)),
                });
            }
            Some(SyntaxPathArg::Id) => {
                if id_column.is_some() {
                    return Err(fail(SyntaxPathFault::DuplicateId));
                }
                let column = match &argument.value {
                    ArgumentValue::Text(text) => spelling(text),
                    ArgumentValue::Word(word) => spelling(word),
                    ArgumentValue::Number(_)
                    | ArgumentValue::Step(_)
                    | ArgumentValue::Parameter(_)
                    | ArgumentValue::List(_)
                    | ArgumentValue::Map(_) => return Err(fail(SyntaxPathFault::InvalidId)),
                };
                if column.trim().is_empty() {
                    return Err(fail(SyntaxPathFault::BlankId));
                }
                id_column = Some(ColumnName::from(column.to_owned()));
            }
            Some(SyntaxPathArg::Kinds) => {
                if kinds.is_some() {
                    return Err(fail(SyntaxPathFault::DuplicateKinds));
                }
                let ArgumentValue::List(items) = &argument.value else {
                    return Err(fail(SyntaxPathFault::KindsNotList));
                };
                if items.is_empty() {
                    return Err(fail(SyntaxPathFault::EmptyKinds));
                }
                let mut parsed = Vec::with_capacity(items.len());
                for item in items {
                    let ArgumentValue::Text(literal) = item else {
                        return Err(fail(SyntaxPathFault::KindNotString));
                    };
                    if spelling(literal).trim().is_empty() {
                        return Err(fail(SyntaxPathFault::BlankKind));
                    }
                    parsed.push(literal.clone());
                }
                kinds = Some(parsed);
            }
            None => {
                return Err(fail(SyntaxPathFault::UnknownArgument {
                    name: argument.name.clone(),
                }));
            }
        }
    }
    let from = from.ok_or_else(|| fail(SyntaxPathFault::MissingFrom))?;
    let kinds = kinds.ok_or_else(|| fail(SyntaxPathFault::MissingKinds))?;
    Ok(SyntaxPathArgs {
        from,
        id_column: id_column.unwrap_or_else(|| column_named(SyntaxPathColumn::Id)),
        kinds,
    })
}

/// Allocates a deterministic synthetic step name that never collides with any existing step.
fn fresh_step_name(
    used_names: &mut BTreeSet<StepSpelling>,
    output: &StepSpelling,
    hop: HopIndex,
    role: crate::syntax::constants::SyntaxPathRole,
) -> StepSpelling {
    use crate::syntax::constants::{
        SYNTAX_PATH_STEP_PREFIX, SYNTAX_PATH_STEP_SEP, syntax_path_role_text,
    };
    let mut base = String::new();
    base.push_str(SYNTAX_PATH_STEP_PREFIX);
    base.push_str(spelling(output));
    base.push_str(SYNTAX_PATH_STEP_SEP);
    base.push_str(&hop.0.to_string());
    base.push_str(SYNTAX_PATH_STEP_SEP);
    base.push_str(syntax_path_role_text(role));
    let first = owned::<StepSpelling>(base.as_str().into());
    if used_names.insert(first.clone()) {
        return first;
    }
    let mut suffix = 1_usize;
    loop {
        let mut candidate = base.clone();
        candidate.push_str(SYNTAX_PATH_STEP_SEP);
        candidate.push_str(&suffix.to_string());
        let spelled = owned::<StepSpelling>(candidate.into_boxed_str());
        if used_names.insert(spelled.clone()) {
            return spelled;
        }
        suffix = suffix.saturating_add(1);
    }
}

/// Which columns a `syntax_path` hop projects from `"syntax-tree"`.
#[derive(Clone, Copy)]
enum KindProjection {
    /// Intermediate hop needs only `id`.
    IdOnly,
    /// Final hop exposes `(from, id, file, span, text)`.
    Full,
}

/// Builds a nominal `ColumnName` from a `syntax_path` column token.
fn column_named(column: crate::syntax::constants::SyntaxPathColumn) -> ColumnName {
    ColumnName::from(crate::syntax::constants::syntax_path_column_text(column).to_owned())
}

/// Builds a nominal `SourceAlias` from a `syntax_path` alias token.
fn written_alias(alias: crate::syntax::constants::SyntaxPathAlias) -> SourceAlias {
    SourceAlias::Written(AliasName::from(
        crate::syntax::constants::syntax_path_alias_text(alias).to_owned(),
    ))
}

/// Builds a qualified column reference `alias.column`.
fn qualified_column(
    alias: crate::syntax::constants::SyntaxPathAlias,
    column: ColumnName,
) -> ColumnReference {
    ColumnReference {
        alias: written_alias(alias),
        column,
    }
}

/// Builds an unqualified column reference `column`.
fn bare_column(column: crate::syntax::constants::SyntaxPathColumn) -> ColumnReference {
    ColumnReference {
        alias: SourceAlias::Unwritten,
        column: column_named(column),
    }
}

/// Builds a projected column `alias.column as rename`.
fn renamed_column(
    alias: crate::syntax::constants::SyntaxPathAlias,
    column: ColumnName,
    rename: crate::syntax::constants::SyntaxPathColumn,
) -> SelectColumn {
    SelectColumn {
        column: SelectedValue::Column(qualified_column(alias, column)),
        rename: Renaming::Renamed(column_named(rename)),
    }
}

/// Builds a projected unqualified column `column`.
fn unchanged_column(column: crate::syntax::constants::SyntaxPathColumn) -> SelectColumn {
    SelectColumn {
        column: SelectedValue::Column(bare_column(column)),
        rename: Renaming::Unchanged,
    }
}

/// Builds `let <edge_name> = select s.<from_col> as from, e.child as id from <source> as s join "syntax-child" as e on s.<join_col> = e.parent;`.
fn build_edge_step(
    edge_name: &StepSpelling,
    source: SourceReference,
    from_col: &ColumnName,
    join_col: &ColumnName,
    step_span: QuerySpan,
    call_span: QuerySpan,
) -> LetStep {
    use crate::syntax::constants::{SYNTAX_CHILD_RELATION, SyntaxPathAlias, SyntaxPathColumn};
    LetStep {
        name: StepName(edge_name.clone(), StepIdentified::Unassigned),
        expression: Expression::Select(Select {
            columns: Columns::Listed(vec![
                renamed_column(
                    SyntaxPathAlias::Source,
                    from_col.clone(),
                    SyntaxPathColumn::From,
                ),
                renamed_column(
                    SyntaxPathAlias::Edge,
                    column_named(SyntaxPathColumn::Child),
                    SyntaxPathColumn::Id,
                ),
            ]),
            from: QuerySource {
                reference: source,
                alias: written_alias(SyntaxPathAlias::Source),
                span: call_span,
            },
            join: Joining::Joined(Join {
                source: QuerySource {
                    reference: SourceReference::Relation(owned::<WrittenRelation>(
                        SYNTAX_CHILD_RELATION.into(),
                    )),
                    alias: written_alias(SyntaxPathAlias::Edge),
                    span: call_span,
                },
                on: vec![JoinKey {
                    left: qualified_column(SyntaxPathAlias::Source, join_col.clone()),
                    right: qualified_column(
                        SyntaxPathAlias::Edge,
                        column_named(SyntaxPathColumn::Parent),
                    ),
                }],
            }),
            filters: Vec::new(),
        }),
        span: step_span,
    }
}

/// Builds `let <kind_name> = select id[, file, span, text] from "syntax-tree" where kind = "<kind>";`.
fn build_kind_step(
    kind_name: &StepSpelling,
    kind: WrittenLiteral,
    projection: KindProjection,
    step_span: QuerySpan,
    call_span: QuerySpan,
) -> LetStep {
    use crate::syntax::constants::{SYNTAX_TREE_RELATION, SyntaxPathColumn};
    let columns = match projection {
        KindProjection::IdOnly => vec![unchanged_column(SyntaxPathColumn::Id)],
        KindProjection::Full => vec![
            unchanged_column(SyntaxPathColumn::Id),
            unchanged_column(SyntaxPathColumn::File),
            unchanged_column(SyntaxPathColumn::Span),
            unchanged_column(SyntaxPathColumn::Text),
        ],
    };
    LetStep {
        name: StepName(kind_name.clone(), StepIdentified::Unassigned),
        expression: Expression::Select(Select {
            columns: Columns::Listed(columns),
            from: QuerySource {
                reference: SourceReference::Relation(owned::<WrittenRelation>(
                    SYNTAX_TREE_RELATION.into(),
                )),
                alias: SourceAlias::Unwritten,
                span: call_span,
            },
            join: Joining::Alone,
            filters: vec![Condition::Test(Filter {
                left: WrittenOperand::Column(bare_column(SyntaxPathColumn::Kind)),
                test: WrittenTest::Equal,
                right: WrittenOperand::Text(kind),
                span: call_span,
            })],
        }),
        span: step_span,
    }
}

/// Builds `let <node_name> = select p.from as from, n.id as id[, n.file as file, n.span as span, n.text as text] from <edge_name> as p join <kind_name> as n on p.id = n.id;`.
fn build_join_step(
    node_name: &StepSpelling,
    edge_name: &StepSpelling,
    kind_name: &StepSpelling,
    projection: KindProjection,
    step_span: QuerySpan,
    call_span: QuerySpan,
) -> LetStep {
    use crate::syntax::constants::{SyntaxPathAlias, SyntaxPathColumn};
    let columns = match projection {
        KindProjection::IdOnly => vec![
            renamed_column(
                SyntaxPathAlias::Path,
                column_named(SyntaxPathColumn::From),
                SyntaxPathColumn::From,
            ),
            renamed_column(
                SyntaxPathAlias::Node,
                column_named(SyntaxPathColumn::Id),
                SyntaxPathColumn::Id,
            ),
        ],
        KindProjection::Full => vec![
            renamed_column(
                SyntaxPathAlias::Path,
                column_named(SyntaxPathColumn::From),
                SyntaxPathColumn::From,
            ),
            renamed_column(
                SyntaxPathAlias::Node,
                column_named(SyntaxPathColumn::Id),
                SyntaxPathColumn::Id,
            ),
            renamed_column(
                SyntaxPathAlias::Node,
                column_named(SyntaxPathColumn::File),
                SyntaxPathColumn::File,
            ),
            renamed_column(
                SyntaxPathAlias::Node,
                column_named(SyntaxPathColumn::Span),
                SyntaxPathColumn::Span,
            ),
            renamed_column(
                SyntaxPathAlias::Node,
                column_named(SyntaxPathColumn::Text),
                SyntaxPathColumn::Text,
            ),
        ],
    };
    LetStep {
        name: StepName(node_name.clone(), StepIdentified::Unassigned),
        expression: Expression::Select(Select {
            columns: Columns::Listed(columns),
            from: QuerySource {
                reference: SourceReference::Step(StepName(
                    edge_name.clone(),
                    StepIdentified::Unassigned,
                )),
                alias: written_alias(SyntaxPathAlias::Path),
                span: call_span,
            },
            join: Joining::Joined(Join {
                source: QuerySource {
                    reference: SourceReference::Step(StepName(
                        kind_name.clone(),
                        StepIdentified::Unassigned,
                    )),
                    alias: written_alias(SyntaxPathAlias::Node),
                    span: call_span,
                },
                on: vec![JoinKey {
                    left: qualified_column(
                        SyntaxPathAlias::Path,
                        column_named(SyntaxPathColumn::Id),
                    ),
                    right: qualified_column(
                        SyntaxPathAlias::Node,
                        column_named(SyntaxPathColumn::Id),
                    ),
                }],
            }),
            filters: Vec::new(),
        }),
        span: step_span,
    }
}
