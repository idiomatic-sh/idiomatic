//! Grammar vocabulary and whole-file projection of decoded percent-format outcomes.
use super::constants::{
    DECODED_PERCENT_STRING, DOT_QUANTITY, FIXED_QUANTITY, INCOMPLETE, INCOMPLETE_FORMAT, MAPPING,
    NO_CHARACTER, NO_ERROR_CATEGORY, NO_KEY, NO_QUANTITY, PERCENT_MALFORMED, PERCENT_PARSED,
    PERCENT_STRING, PERCENT_UNAVAILABLE, PERCENT_UNKNOWN_INPUT, POSITIONAL, STAR_QUANTITY,
    UNMATCHED_KEY_PARENTHESES, UNSUPPORTED_FORMAT_CHARACTER, WIDTH_OR_PRECISION_TOO_LARGE,
};
use super::interface::{FormatSyntaxProjectionServicePort, FormatSyntaxServicePort};
use super::types::FormatSyntaxInputs;
use super::types::{
    ArgumentSelection, DynamicInput, ErrorParts, FlagSpelling, FormatArgument, FormatErrorKind,
    FormatFlag, FormatFlags, FormatParseResult, FormatProperty, FormatQuantityMode, FormatSummary,
    PercentOutcome, PositionalConsumption, Summarized,
};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::FormatFieldRow;
use ryo_language::FormatParseRow;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::SignedCellCount;
use ryo_language::author::types::SyntaxCompleteness;
use std::ops::AddAssign;

/// Returns the parse summary and its stable outcome label.
impl From<(Option<&FormatParseResult>, DynamicInput)> for Summarized {
    fn from((result, unknown): (Option<&FormatParseResult>, DynamicInput)) -> Self {
        let summarized = |summary, outcome| Summarized {
            summary,
            outcome: NameText::from(outcome),
        };
        match result {
            Some(FormatParseResult::Parsed(parsed)) => summarized(parsed.summary, PERCENT_PARSED),
            Some(FormatParseResult::Malformed(_)) => {
                summarized(FormatSummary::default(), PERCENT_MALFORMED)
            }
            None if unknown == DynamicInput::Observed => {
                summarized(FormatSummary::default(), PERCENT_UNKNOWN_INPUT)
            }
            Some(FormatParseResult::Unavailable) | None => {
                summarized(FormatSummary::default(), PERCENT_UNAVAILABLE)
            }
        }
    }
}

/// Returns the error category, character and scalar index, or empty defaults.
impl From<Option<&FormatParseResult>> for ErrorParts {
    fn from(result: Option<&FormatParseResult>) -> Self {
        let Some(FormatParseResult::Malformed(error)) = result else {
            return ErrorParts {
                category: NameText::from(NO_ERROR_CATEGORY),
                character: None,
                index: Integer::from(0),
            };
        };
        let category = match error.kind {
            FormatErrorKind::UnmatchedKeyParentheses => UNMATCHED_KEY_PARENTHESES,
            FormatErrorKind::IncompleteFormat => INCOMPLETE_FORMAT,
            FormatErrorKind::UnsupportedFormatCharacter => UNSUPPORTED_FORMAT_CHARACTER,
            FormatErrorKind::WidthOrPrecisionTooLarge => WIDTH_OR_PRECISION_TOO_LARGE,
        };
        ErrorParts {
            category: NameText::from(category),
            character: error.character,
            index: Integer::from(SignedCellCount::from_index(error.index.0).0),
        }
    }
}

/// Converts a format property to the relation's typed flag.
impl From<FormatProperty> for Flag {
    fn from(property: FormatProperty) -> Self {
        if bool::from(property) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Names how a field obtains its width or precision.
impl From<FormatQuantityMode> for NameText<'static> {
    fn from(value: FormatQuantityMode) -> Self {
        NameText::from(match value {
            FormatQuantityMode::None => NO_QUANTITY,
            FormatQuantityMode::Fixed => FIXED_QUANTITY,
            FormatQuantityMode::Star => STAR_QUANTITY,
            FormatQuantityMode::Dot => DOT_QUANTITY,
        })
    }
}

impl<'a> From<&'a FormatArgument> for ArgumentSelection<'a> {
    fn from(argument: &'a FormatArgument) -> Self {
        let (kind, key) = match argument {
            FormatArgument::Positional => (POSITIONAL, NO_KEY),
            FormatArgument::Mapping(key) => (MAPPING, key.0.as_str()),
        };
        Self {
            kind: NameText::from(kind),
            key: NameText::from(key),
        }
    }
}

impl FromIterator<FormatFlag> for FormatFlags {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = FormatFlag>,
    {
        let mut flags = Self::default();
        for flag in iter {
            match flag {
                FormatFlag::Space => flags.space_sign = FormatProperty::Present,
                FormatFlag::Alternate => flags.alternate_form = FormatProperty::Present,
                FormatFlag::Sign => flags.sign = FormatProperty::Present,
                FormatFlag::Left => flags.left_adjust = FormatProperty::Present,
                FormatFlag::Zero => flags.zero_pad = FormatProperty::Present,
            }
        }
        flags
    }
}

/// Unique flag characters in ASCII order, with no allocation or semantic simplification.
impl From<FormatFlags> for FlagSpelling {
    fn from(flags: FormatFlags) -> Self {
        let index = usize::from(flags.space_sign)
            | (usize::from(flags.alternate_form) << 1_i32)
            | (usize::from(flags.sign) << 2_i32)
            | (usize::from(flags.left_adjust) << 3_i32)
            | (usize::from(flags.zero_pad) << 4_i32);
        FlagSpelling(
            super::constants::FLAG_SPELLINGS
                .get(index)
                .copied()
                .map(<&str>::from)
                .unwrap_or_default(),
        )
    }
}

impl AddAssign<usize> for PositionalConsumption {
    fn add_assign(&mut self, rhs: usize) {
        self.0 += rhs;
    }
}

/// Whether the file was read whole: a percent-format reading of a file the parser or the lexer refused a part of is partial.
fn read_whole(file: &SyntaxFile<'_>) -> SyntaxCompleteness {
    if file.completeness.syntax == SyntaxCompleteness::Incomplete {
        SyntaxCompleteness::Incomplete
    } else {
        file.completeness.lexical
    }
}

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct FormatSyntaxService<I, Source, Out = ()> {
    /// Provider recorder.
    instruments: I,
    /// Dependencies of the worker or a reference to that worker for one request.
    grammar: Source,
    /// Row destination for one request.
    rows: Out,
}

impl<Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort>
    FormatSyntaxService<I, FormatSyntaxInputs<N, Voc>>
{
    /// Bind the node reader and recorder for this worker.
    pub(super) const fn new(spelling: Voc, nodes: N, instruments: I) -> Self {
        Self {
            instruments,
            grammar: FormatSyntaxInputs { spelling, nodes },
            rows: (),
        }
    }
}

impl<Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort> FormatSyntaxServicePort
    for FormatSyntaxService<I, FormatSyntaxInputs<N, Voc>>
{
    type Nodes = N;

    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Projection<'a, Out>
        = FormatSyntaxService<&'a I, &'a Self, &'a mut Out>
    where
        Self: 'a,
        Out: 'a;
}
impl<'a, Out, I: Instruments, Worker: FormatSyntaxServicePort<Recorder = I>>
    From<(&'a Worker, &'a mut Out)> for FormatSyntaxService<&'a I, &'a Worker, &'a mut Out>
{
    fn from((grammar, rows): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            grammar,
            rows,
            instruments: grammar.instruments(),
        }
    }
}
impl<Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort, Out>
    FormatSyntaxProjectionServicePort<Out>
    for FormatSyntaxService<&I, &FormatSyntaxService<I, FormatSyntaxInputs<N, Voc>>, &mut Out>
{
    fn parse_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        outcomes: impl Iterator<Item = PercentOutcome>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
    ) where
        Out: Rows<FormatParseRow>,
    {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PercentWriter.parse_rows)
        )));
        let mut whole = read_whole(syntax);
        for PercentOutcome { id, parsed } in outcomes {
            let parsed = parsed.as_ref();
            let summary = Summarized::from((parsed, DynamicInput::from(parsed.is_none())));
            let error = ErrorParts::from(parsed);
            let mut buffer = [0_u8; 4];
            let character = match error.character {
                Some(character) => &*character.0.encode_utf8(&mut buffer),
                None => NO_CHARACTER,
            };
            if matches!(parsed, Some(FormatParseResult::Unavailable)) {
                whole = SyntaxCompleteness::Incomplete;
            }
            self.rows.write(FormatParseRow {
                id: self.grammar.grammar.nodes.node_cell(syntax, id),
                dialect: self.grammar.grammar.spelling.fixed_word(
                    words,
                    memo,
                    NameText::from(PERCENT_STRING),
                ),
                representation: self.grammar.grammar.spelling.fixed_word(
                    words,
                    memo,
                    NameText::from(DECODED_PERCENT_STRING),
                ),
                outcome: self
                    .grammar
                    .grammar
                    .spelling
                    .fixed_word(words, memo, summary.outcome),
                error_category: self.grammar.grammar.spelling.fixed_word(
                    words,
                    memo,
                    error.category,
                ),
                error_character: self
                    .grammar
                    .grammar
                    .spelling
                    .word(words, NameText::from(character)),
                error_index: error.index,
                positional_consumption: Integer::from(
                    SignedCellCount::from_index(summary.summary.positional_consumption.0).0,
                ),
                mapping_present: Flag::from(summary.summary.mapping_present),
                dynamic_width: Flag::from(summary.summary.dynamic_width),
                dynamic_precision: Flag::from(summary.summary.dynamic_precision),
                file: syntax.file,
                span: self.grammar.grammar.nodes.span_at(syntax, id),
            });
        }
        if whole == SyntaxCompleteness::Incomplete {
            self.rows
                .partial(ReportText::from(INCOMPLETE), Missing::Any);
        }
        self.instruments.leave(mark, &[]);
    }
    fn field_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        outcomes: impl Iterator<Item = PercentOutcome>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
    ) where
        Out: Rows<FormatFieldRow>,
    {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PercentWriter.field_rows)
        )));
        let mut whole = read_whole(syntax);
        for PercentOutcome { id, parsed } in outcomes {
            let parsed = parsed.as_ref();
            if matches!(parsed, Some(FormatParseResult::Unavailable)) {
                whole = SyntaxCompleteness::Incomplete;
            }
            let Some(FormatParseResult::Parsed(parsed)) = parsed else {
                continue;
            };
            for field in &parsed.fields {
                let mut buffer = [0_u8; 4];
                let selection = ArgumentSelection::from(&field.argument);
                let conversion = &*field.conversion.0.encode_utf8(&mut buffer);
                self.rows.write(FormatFieldRow {
                    id: self.grammar.grammar.nodes.node_cell(syntax, id),
                    ordinal: Integer::from(SignedCellCount::from_index(field.ordinal.0).0),
                    argument_kind: self.grammar.grammar.spelling.fixed_word(
                        words,
                        memo,
                        selection.kind,
                    ),
                    mapping_key: self.grammar.grammar.spelling.word(words, selection.key),
                    conversion: self
                        .grammar
                        .grammar
                        .spelling
                        .word(words, NameText::from(conversion)),
                    width_mode: self.grammar.grammar.spelling.fixed_word(
                        words,
                        memo,
                        NameText::from(field.width),
                    ),
                    precision_mode: self.grammar.grammar.spelling.fixed_word(
                        words,
                        memo,
                        NameText::from(field.precision),
                    ),
                    file: syntax.file,
                    span: self.grammar.grammar.nodes.span_at(syntax, id),
                });
            }
        }
        if whole == SyntaxCompleteness::Incomplete {
            self.rows
                .partial(ReportText::from(INCOMPLETE), Missing::Any);
        }
        self.instruments.leave(mark, &[]);
    }
}
