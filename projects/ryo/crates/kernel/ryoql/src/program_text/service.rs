//! Read complete root and fragment documents with their written steps and identities.
use super::interface::ProgramTextServicePort;
use crate::program::interface::ProgramServicePort;
use crate::program::types::FragmentProgram;
use crate::program::types::ImportDeclaration;
use crate::program::types::LetStep;
use crate::program::types::WrittenProgram;
use crate::program_line::interface::ProgramLineServicePort;
use crate::program_line::types::FragmentLine;
use crate::program_line::types::ProgramLine;
use crate::query_syntax::types::ArgumentValue;
use crate::query_syntax::types::Call;
use crate::query_syntax::types::ColumnReference;
use crate::query_syntax::types::Columns;
use crate::query_syntax::types::Condition;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::Filter;
use crate::query_syntax::types::Join;
use crate::query_syntax::types::JoinKey;
use crate::query_syntax::types::Joining;
use crate::query_syntax::types::QuerySource;
use crate::query_syntax::types::Renaming;
use crate::query_syntax::types::Select;
use crate::query_syntax::types::SelectColumn;
use crate::query_syntax::types::SelectedValue;
use crate::query_syntax::types::SourceReference;
use crate::query_syntax::types::WrittenOperand;
use crate::query_syntax::types::WrittenTest;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::ByteOffset;
use crate::query_tokens::types::Linking;
use crate::query_tokens::types::QueryGrammar;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryView;
use crate::query_tokens::types::StepIdentified;
use crate::query_tokens::types::StepName;
use crate::query_tokens::types::StepSpelling;
use crate::query_tokens::types::WrittenLiteral;
use crate::query_tokens::types::WrittenRelation;
use crate::ryo_ql_syntax::constants as ryo_ql_syntax_constants;
use crate::ryo_ql_syntax::constants::SYNTAX_CHILD_RELATION;
use crate::ryo_ql_syntax::constants::SYNTAX_PATH_STEP_PREFIX;
use crate::ryo_ql_syntax::constants::SYNTAX_PATH_STEP_SEP;
use crate::ryo_ql_syntax::constants::SYNTAX_TREE_RELATION;
use crate::ryo_ql_syntax::constants::SyntaxPathAlias;
use crate::ryo_ql_syntax::constants::SyntaxPathArg;
use crate::ryo_ql_syntax::constants::SyntaxPathColumn;
use crate::ryo_ql_syntax::constants::SyntaxPathRole;
use crate::ryo_ql_syntax::errors::SyntaxError;
use crate::ryo_ql_syntax::errors::SyntaxPathError;
use crate::ryo_ql_syntax::errors::SyntaxPathFault;
use instrumentation::Instruments;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::SourceAlias;
use ryo_table::table::types::ColumnName;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use winnow::ascii::multispace0;
use winnow::combinator;
use winnow::combinator::eof;
use winnow::error::ContextError;
use winnow::error::ErrMode;
use winnow::error::ParseError;
use winnow::prelude::*;
use winnow::stream::LocatingSlice;

/// Converts a parser failure into a source span and user-facing message.
fn unreadable(error: &ParseError<LocatingSlice<&'_ str>, ContextError>) -> SyntaxError {
    let said = error.inner().to_string();
    SyntaxError::Unreadable {
        span: QuerySpan {
            start: ByteOffset::from(error.offset()),
            end: ByteOffset::from(error.offset()),
        },
        message: if said.is_empty() {
            ryo_ql_syntax_constants::expectation().to_owned().into()
        } else {
            said.into()
        },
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
fn syntax_path_unreadable(error: &SyntaxPathError) -> SyntaxError {
    SyntaxError::Unreadable {
        span: error.span,
        message: error.fault.to_string().into(),
    }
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
        .any(|import| import.alias.as_ref() == crate::ryo_ql_syntax::constants::SYNTAX_PATH_OP)
    {
        return SyntaxPathPresence::Absent;
    }
    if steps.iter().any(|step| {
        matches!(
            &step.expression,
            Expression::Call(call) if call.name.as_ref() == crate::ryo_ql_syntax::constants::SYNTAX_PATH_OP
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
) -> Result<Vec<LetStep>, SyntaxPathError> {
    let mut used_names: BTreeSet<StepSpelling> =
        steps.iter().map(|step| step.name.0.clone()).collect();
    let mut expanded = Vec::with_capacity(steps.len());
    for step in steps {
        match &step.expression {
            Expression::Call(call)
                if call.name.as_ref() == crate::ryo_ql_syntax::constants::SYNTAX_PATH_OP =>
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
) -> Result<SyntaxPathArgs, SyntaxPathError> {
    let fail = |fault| SyntaxPathError {
        span: call.span,
        fault,
    };
    let mut from: Option<SourceReference> = None;
    let mut id_column: Option<ColumnName> = None;
    let mut kinds: Option<Vec<WrittenLiteral>> = None;
    for argument in &call.arguments {
        match ryo_ql_syntax_constants::syntax_path_arg(argument.name.as_ref().into()) {
            Some(SyntaxPathArg::From) => {
                if from.is_some() {
                    return Err(fail(SyntaxPathFault::DuplicateFrom));
                }
                from = Some(match &argument.value {
                    ArgumentValue::Word(word) => SourceReference::Step(StepName(
                        StepSpelling(word.as_ref().into()),
                        StepIdentified::Unassigned,
                    )),
                    ArgumentValue::Step(step) => SourceReference::Step(step.clone()),
                    ArgumentValue::Text(relation) if !relation.as_ref().trim().is_empty() => {
                        SourceReference::Relation(WrittenRelation(relation.as_ref().into()))
                    }
                    ArgumentValue::Parameter(param)
                        if from_parameter_mode == FromParameterMode::Allow =>
                    {
                        SourceReference::Step(StepName(
                            StepSpelling(param.as_ref().into()),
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
                    ArgumentValue::Text(text) => text.as_ref(),
                    ArgumentValue::Word(word) => word.as_ref(),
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
                    if literal.as_ref().trim().is_empty() {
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
    role: SyntaxPathRole,
) -> StepSpelling {
    let mut base = String::new();
    base.push_str(SYNTAX_PATH_STEP_PREFIX);
    base.push_str(output.as_ref());
    base.push_str(SYNTAX_PATH_STEP_SEP);
    base.push_str(&hop.0.to_string());
    base.push_str(SYNTAX_PATH_STEP_SEP);
    base.push_str(ryo_ql_syntax_constants::syntax_path_role_text(role));
    let first = StepSpelling(base.as_str().into());
    if used_names.insert(first.clone()) {
        return first;
    }
    let mut suffix = 1_usize;
    loop {
        let mut candidate = base.clone();
        candidate.push_str(SYNTAX_PATH_STEP_SEP);
        candidate.push_str(&suffix.to_string());
        let spelled = StepSpelling(candidate.into_boxed_str());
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
fn column_named(column: SyntaxPathColumn) -> ColumnName {
    ColumnName::from(crate::ryo_ql_syntax::constants::syntax_path_column_text(column).to_owned())
}

/// Builds a nominal `SourceAlias` from a `syntax_path` alias token.
fn written_alias(alias: SyntaxPathAlias) -> SourceAlias {
    SourceAlias::Written(AliasName::from(
        crate::ryo_ql_syntax::constants::syntax_path_alias_text(alias).to_owned(),
    ))
}

/// Builds a qualified column reference `alias.column`.
fn qualified_column(alias: SyntaxPathAlias, column: ColumnName) -> ColumnReference {
    ColumnReference {
        alias: written_alias(alias),
        column,
    }
}

/// Builds an unqualified column reference `column`.
fn bare_column(column: SyntaxPathColumn) -> ColumnReference {
    ColumnReference {
        alias: SourceAlias::Unwritten,
        column: column_named(column),
    }
}

/// Builds a projected column `alias.column as rename`.
fn renamed_column(
    alias: SyntaxPathAlias,
    column: ColumnName,
    rename: SyntaxPathColumn,
) -> SelectColumn {
    SelectColumn {
        column: SelectedValue::Column(qualified_column(alias, column)),
        rename: Renaming::Renamed(column_named(rename)),
    }
}

/// Builds a projected unqualified column `column`.
fn unchanged_column(column: SyntaxPathColumn) -> SelectColumn {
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
                    reference: SourceReference::Relation(WrittenRelation(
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
                reference: SourceReference::Relation(WrittenRelation(SYNTAX_TREE_RELATION.into())),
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

/// Read written documents and expand syntax paths.
#[derive(Debug)]
pub(super) struct ProgramTextService<Lines, Ids, I> {
    /// Root and fragment statements.
    lines: Lines,
    /// Local definition binding.
    identities: Ids,
    /// Root-selected instrumentation.
    instruments: I,
}
impl<Lines, Ids, I: Instruments> ProgramTextService<Lines, Ids, I> {
    /// Retain the line reader and identity binder for every document.
    #[must_use = "use this reader for syntax operations"]
    pub(super) const fn new(lines: Lines, identities: Ids, instruments: I) -> Self {
        Self {
            lines,
            identities,
            instruments,
        }
    }
}
impl<
    Lines: for<'source> ProgramLineServicePort<LocatingSlice<&'source str>, ErrMode<ContextError>>,
    Ids: ProgramServicePort,
    I: Instruments,
> ProgramTextService<Lines, Ids, I>
{
    fn program<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenProgram> {
        let point = concat!(module_path!(), stringify!(::program)).into();
        self.instruments.measure(point, || {
            let mut parameters = Vec::new();
            let mut imports = Vec::new();
            let mut steps = Vec::new();
            let mut emit = None;
            let mut observations = Vec::new();
            loop {
                multispace0.void().parse_next(input)?;
                if combinator::opt(eof).parse_next(input)?.is_some() {
                    break;
                }
                match self.lines.line(input)? {
                    ProgramLine::Import(import) => imports.push(import),
                    ProgramLine::Parameter(parameter) => parameters.push(parameter),
                    ProgramLine::Step(step) => steps.push(step),
                    ProgramLine::Observe(output) => observations.push(output),
                    ProgramLine::Emit(found) => {
                        if emit.replace(found).is_some() {
                            return Err(ErrMode::Cut(ContextError::new()));
                        }
                    }
                }
            }
            match emit {
                Some(mut emit) => {
                    self.identities
                        .assign_root(&mut steps, &mut emit.step, &mut observations);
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
                None => Err(ErrMode::Cut(ContextError::new())),
            }
        })
    }
    fn fragment_program<'i>(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<FragmentProgram> {
        let point = concat!(module_path!(), stringify!(::fragment_program)).into();
        self.instruments.measure(point, || {
            let mut imports = Vec::new();
            let mut inputs = Vec::new();
            let mut parameters = Vec::new();
            let mut output = None;
            let mut output_span = None;
            let mut steps = Vec::new();
            let mut result = None;
            loop {
                multispace0.void().parse_next(input)?;
                if combinator::opt(eof).parse_next(input)?.is_some() {
                    break;
                }
                match self.lines.fragment_line(input)? {
                    FragmentLine::Import(value) => imports.push(value),
                    FragmentLine::Input(value) => inputs.push(value),
                    FragmentLine::Parameter(value) => parameters.push(value),
                    FragmentLine::Output {
                        signature: value,
                        span,
                    } => {
                        if output.replace(value).is_some() || output_span.replace(span).is_some() {
                            return Err(ErrMode::Cut(ContextError::new()));
                        }
                    }
                    FragmentLine::Step(value) => steps.push(value),
                    FragmentLine::Return(value) => {
                        if result.replace(value).is_some() {
                            return Err(ErrMode::Cut(ContextError::new()));
                        }
                    }
                }
            }
            match (output, output_span, result) {
                (Some(output), Some(output_span), Some(mut result)) => {
                    self.identities
                        .assign_fragment(&mut steps, &mut result.step);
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
                (None, _, _) | (Some(_), None, _) | (Some(_), Some(_), None) => {
                    Err(ErrMode::Cut(ContextError::new()))
                }
            }
        })
    }
}
impl<Lines, Ids, I> ProgramTextService<Lines, Ids, I> {
    /// Expand a root syntax path and rebind any generated steps.
    fn desugar_program(&self, mut program: WrittenProgram) -> Result<WrittenProgram, SyntaxError>
    where
        Ids: ProgramServicePort,
    {
        if has_syntax_path_call(&program.steps, &program.imports) == SyntaxPathPresence::Absent {
            return Ok(program);
        }
        program.steps = desugar_steps(program.steps, FromParameterMode::Reject)
            .map_err(|error| syntax_path_unreadable(&error))?;
        self.identities.assign_root(
            &mut program.steps,
            &mut program.emit.step,
            &mut program.observations,
        );
        Ok(program)
    }
    /// Expand a module syntax path and bind the returned step.
    fn desugar_fragment(
        &self,
        mut fragment: FragmentProgram,
    ) -> Result<FragmentProgram, SyntaxError>
    where
        Ids: ProgramServicePort,
    {
        if has_syntax_path_call(&fragment.steps, &fragment.imports) == SyntaxPathPresence::Absent {
            return Ok(fragment);
        }
        fragment.steps = desugar_steps(fragment.steps, FromParameterMode::Allow)
            .map_err(|error| syntax_path_unreadable(&error))?;
        self.identities
            .assign_fragment(&mut fragment.steps, &mut fragment.result.step);
        Ok(fragment)
    }
}

impl<
    Lines: for<'source> ProgramLineServicePort<LocatingSlice<&'source str>, ErrMode<ContextError>>,
    Ids: ProgramServicePort,
    I: Instruments,
> ProgramTextServicePort for ProgramTextService<Lines, Ids, I>
{
    fn read_program(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError> {
        let program = (|input: &mut LocatingSlice<&str>| self.program(input))
            .parse(LocatingSlice::new(<&str>::from(text)))
            .map_err(|error| unreadable(&error))?;
        self.desugar_program(program)
    }
    fn read_module(&self, text: QueryView<'_>) -> Result<FragmentProgram, SyntaxError> {
        let fragment = (|input: &mut LocatingSlice<&str>| self.fragment_program(input))
            .parse(LocatingSlice::new(<&str>::from(text)))
            .map_err(|error| unreadable(&error))?;
        self.desugar_fragment(fragment)
    }
}
/// Type family used by all productions in a grammar.
pub trait ProgramTextEnv: Send + Sync {
    /// Current input position.
    type Cursor<'i>;
    /// Recoverable or committed failure.
    type Fault;
}

impl ProgramTextEnv for QueryGrammar {
    type Cursor<'i> = LocatingSlice<&'i str>;
    type Fault = ErrMode<ContextError>;
}
