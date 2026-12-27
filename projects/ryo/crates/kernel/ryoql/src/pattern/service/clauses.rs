//! Single-clause and single-declaration parsers invoked by `PatternService`.

use super::cursor::ParseCursor;
use super::shape::{read_shape, read_tree};
use super::shape_steps::ParsedShape;
use crate::pattern::concepts::clauses::schema::{
    ParsedConstValue, ParsedProjection, ParsedSuppression,
};
use crate::pattern::concepts::compare::schema::ParsedExtractBody;
use crate::pattern::constants as words;
use crate::pattern::schema::{
    BuiltClauseExtent, ClauseOnlyFacts, ClauseOutput, ClauseOutputSpec, DeclarationKind, MatchHead,
    OutputKeyword, Punctuation,
};
use crate::pattern::types::{
    ConstDefinition, PatternDefinition, PatternError, PatternLibrary, StepDefinition, WrittenClause,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, WordText};

/// Parsed body of one `pattern`, `step`, or `const` declaration.
pub(super) enum ParsedDeclaration {
    /// Structural pattern definition.
    Pattern(PatternDefinition),
    /// Wrapper step definition.
    Step(StepDefinition),
    /// Constant value definition.
    Const(ConstDefinition),
}

/// Read the `= body` right-hand side of one `pattern`, `step`, or `const` declaration.
pub(super) fn read_declaration_body<T>(
    body: &mut ParseCursor<'_, '_, T>,
    decl_kind: DeclarationKind,
    name: WordText,
) -> Result<ParsedDeclaration, ByteOffset>
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    body.mark(Punctuation('='))?;
    match decl_kind {
        DeclarationKind::Pattern => {
            let first = read_tree(body)?;
            let mut alternatives = Vec::new();
            while body.mark(Punctuation('|')).is_ok() {
                if alternatives.is_empty() {
                    alternatives.reserve(2);
                }
                alternatives.push(read_tree(body)?);
            }
            Ok(ParsedDeclaration::Pattern(PatternDefinition {
                name,
                body: first,
                alternatives,
            }))
        }
        DeclarationKind::Step => {
            let first_branch = body.step_branch()?;
            let mut alternatives = Vec::new();
            while body.mark(Punctuation('|')).is_ok() {
                if alternatives.is_empty() {
                    alternatives.reserve(2);
                }
                alternatives.push(body.step_branch()?);
            }
            Ok(ParsedDeclaration::Step(StepDefinition {
                name,
                first_branch,
                alternatives,
            }))
        }
        DeclarationKind::Const => {
            let ParsedConstValue(value) =
                ParsedConstValue::try_from((&mut body.cursor, body.tokens))?;
            Ok(ParsedDeclaration::Const(ConstDefinition { name, value }))
        }
    }
}

/// Read one `match` clause followed by `emit`, `exclude`, and/or `extract` outputs.
pub(super) fn read_match_or_extract<T>(
    input: &mut ParseCursor<'_, '_, T>,
    library: &PatternLibrary,
) -> Result<(MatchHead, Vec<ClauseOutputSpec>), PatternError>
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    input.keyword(words::MATCH)?;
    let ParsedShape {
        pattern: root,
        conditions,
        or_groups,
    } = read_shape(input, ClauseOnlyFacts)?;
    input.mark(Punctuation(';'))?;
    let mut specs = Vec::with_capacity(2);
    loop {
        if input.keyword(words::EXTRACT).is_ok() {
            let ParsedExtractBody { relation, columns } =
                ParsedExtractBody::try_from((&mut input.cursor, input.tokens))?;
            let ParsedSuppression(suppression) =
                ParsedSuppression::try_from((&mut input.cursor, input.tokens, library))?;
            input.mark(Punctuation(';'))?;
            specs.push(ClauseOutputSpec::Extract {
                suppression,
                relation,
                columns,
            });
        } else if let OutputKeyword::Present(output) = if input.keyword(words::EXCLUDE).is_ok() {
            OutputKeyword::Present(ClauseOutput::Exclude)
        } else if input.keyword(words::EMIT).is_ok() {
            OutputKeyword::Present(ClauseOutput::Emit)
        } else {
            OutputKeyword::Absent
        } {
            let ParsedProjection { emit, extent: proj } =
                ParsedProjection::try_from((&mut input.cursor, input.tokens))?;
            let BuiltClauseExtent(extent) =
                BuiltClauseExtent::try_from((output, proj, input.offset()))?;
            let ParsedSuppression(suppression) =
                ParsedSuppression::try_from((&mut input.cursor, input.tokens, library))?;
            input.mark(Punctuation(';'))?;
            specs.push(ClauseOutputSpec::Match {
                emit,
                extent,
                suppression,
            });
        } else if specs.is_empty() {
            return Err(input.offset().into());
        } else {
            break;
        }
    }
    Ok((
        MatchHead {
            root,
            conditions,
            or_groups,
        },
        specs,
    ))
}

/// Every match has its own bindings, predicates and projection.
pub(super) fn read_clause<T>(
    input: &mut ParseCursor<'_, '_, T>,
    library: &PatternLibrary,
) -> Result<WrittenClause, PatternError>
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    input.keyword(words::MATCH)?;
    let ParsedShape {
        pattern: root,
        conditions,
        or_groups,
    } = read_shape(input, ClauseOnlyFacts)?;
    input.mark(Punctuation(';'))?;
    let output = if input.keyword(words::EXCLUDE).is_ok() {
        ClauseOutput::Exclude
    } else {
        input.keyword(words::EMIT)?;
        ClauseOutput::Emit
    };
    let ParsedProjection { emit, extent: proj } =
        ParsedProjection::try_from((&mut input.cursor, input.tokens))?;
    let BuiltClauseExtent(extent) = BuiltClauseExtent::try_from((output, proj, input.offset()))?;
    let ParsedSuppression(suppression) =
        ParsedSuppression::try_from((&mut input.cursor, input.tokens, library))?;
    input.mark(Punctuation(';'))?;
    Ok(WrittenClause {
        root,
        emit,
        extent,
        conditions,
        or_groups,
        suppression,
    })
}
