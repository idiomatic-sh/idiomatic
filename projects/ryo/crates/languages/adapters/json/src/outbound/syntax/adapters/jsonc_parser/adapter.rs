//! The syntax port, implemented with `jsonc_parser`, the parser of dprint, Deno and swc for JSON
//! and JSON with comments: its tokens and the objects, members and arrays of its tree are written
//! straight into the file tree writer. The library reads the grammar of json with comments, which
//! every dialect shares, so the tree of a file is the same whichever dialect the file is read as;
//! the dialect decides only what the file is told: a file read as json as the standard defines it
//! gets a diagnostic for each comment and each trailing comma, and one for a file with no value. A
//! file the library cannot read is a flat tree of the tokens the library scans before it fails,
//! then the text it could not read, with the library's one diagnostic. The tree is lossless: white
//! space the library skips is written as `ws` tokens, and text no token spans as text it could not
//! read.
//!
//! The library's names stop in the schemas; what leaves is the language's own `Kind`.
use super::constants::{
    COMMENT_IN_JSON, CONTROL_IN_STRING, NO_VALUE, NOT_UTF8, TRAILING_COMMA_IN_JSON,
};
use super::schemas;
use super::types::{JsoncText, Piece, Reporting, TokenCursor};
use super::writer::Numbered;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::syntax::types::{Dialect, Field};

use jsonc_parser::ast::Value;
use jsonc_parser::common::Range;
use jsonc_parser::errors::ParseError;
use jsonc_parser::tokens::{Token as Scanned, TokenAndRange};
use jsonc_parser::{
    CollectOptions, CommentCollectionStrategy, ParseOptions, ParseResult, Scanner, ScannerOptions,
};
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::KindBits;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// The `jsonc_parser` syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxJsoncParserAdapter<I, T, V> {
    /// Reads the valid UTF-8 prefix of the source.
    source: T,
    /// Records decoded token spellings.
    view: V,
    /// The instrument kit supplied by the language composition root.
    instruments: I,
}

impl<I, T, V> SyntaxJsoncParserAdapter<I, T, V> {
    /// Bind the parser inputs selected by the provider.
    pub(super) const fn new(instruments: I, source: T, view: V) -> Self {
        Self {
            source,
            view,
            instruments,
        }
    }
}

/// The offset of a byte index of the text.
fn offset(index: Count) -> Offset {
    Offset::from(u32::try_from(usize::from(index)).unwrap_or(u32::MAX))
}

/// Where a range of the library starts.
fn start_of(range: Range) -> Offset {
    offset(Count::from(range.start))
}

/// Where a range of the library ends.
fn end_of(range: Range) -> Offset {
    offset(Count::from(range.end))
}

/// What the library reads: the grammar of json with comments, and nothing the library adds beyond it.
const fn grammar() -> ParseOptions {
    ParseOptions {
        allow_comments: true,
        allow_loose_object_property_names: false,
        allow_trailing_commas: true,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

/// What the library scans: the same tokens the grammar reads.
const fn scanning() -> ScannerOptions {
    ScannerOptions {
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

impl<I: Instruments, T: Trees + Send + Sync + 'static, V: FileViewServicePort<Instruments = I>>
    SyntaxReadServicePort<I> for SyntaxJsoncParserAdapter<I, T, V>
{
    type Scratch = ParserScratch;
    fn scratch(&self) -> Self::Scratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxJsoncParserReader<'a, Tree, I, T, V>;
}

/// The worker and output writer for this visit.
pub(super) struct SyntaxJsoncParserReader<'a, Tree, I, T, V> {
    /// Shared parser configuration.
    parser: &'a SyntaxJsoncParserAdapter<I, T, V>,
    /// Engine destination for this visit.
    builder: &'a mut Tree,
    /// Only the parser owns these buffers during this visit.
    scratch: &'a mut ParserScratch,
}

impl<'a, Tree, I, T, V>
    From<(
        &'a SyntaxJsoncParserAdapter<I, T, V>,
        &'a mut Tree,
        &'a mut ParserScratch,
    )> for SyntaxJsoncParserReader<'a, Tree, I, T, V>
{
    fn from(
        (parser, builder, scratch): (
            &'a SyntaxJsoncParserAdapter<I, T, V>,
            &'a mut Tree,
            &'a mut ParserScratch,
        ),
    ) -> Self {
        Self {
            parser,
            builder,
            scratch,
        }
    }
}

impl<
    Tree: TreeRead,
    I: Instruments,
    T: Trees + Send + Sync,
    V: FileViewServicePort<Instruments = I>,
> BoundSyntaxServicePort for SyntaxJsoncParserReader<'_, Tree, I, T, V>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let model = &mut *self.scratch;
        model.decodings.places.clear();
        model.decodings.text.0.clear();
        let dialect = Dialect::from(request.path);
        let builder = &mut *self.builder;
        let mark = self.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxJsoncParserAdapter.read)
        )));
        let readable = self.parser.source.readable_text(request.source);
        let content = JsoncText(<&str>::from(readable.0));
        builder.enter_node(
            KindBits::from(schemas::piece_kind(Piece::File)),
            FieldCode::from(Field::None),
            Offset::from(0_u32),
        );
        let outcome = parsed(content);
        let mut writer = Numbered::new(
            &self.parser.view,
            builder,
            &mut model.decodings,
            &mut model.open,
            content,
            reporting_of(&outcome),
        );
        writer.write(
            &outcome,
            content,
            Count::from(<&[u8]>::from(request.source).len()),
            dialect,
        );
        writer.builder.set_syntax_acceptance(if writer.said.0 == 0 {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.parser.instruments.leave(mark, &[]);
        Ok(())
    }
}

/// What the library makes of `content`.
fn parsed(content: JsoncText<'_>) -> Result<ParseResult<'_>, ParseError> {
    let collect = CollectOptions {
        comments: CommentCollectionStrategy::AsTokens,
        tokens: true,
    };
    jsonc_parser::parse_to_ast(content.0, &collect, &grammar())
}

/// Whether text no token spans is told: when the library read the file it said nothing of it, and
/// when it did not, it said what it could.
const fn reporting_of(outcome: &Result<ParseResult<'_>, ParseError>) -> Reporting {
    if outcome.is_ok() {
        Reporting::Told
    } else {
        Reporting::Silent
    }
}

impl<I, V, Tree: TreeRead> Numbered<'_, '_, '_, '_, Tree, V>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
{
    /// Writes the tokens that start before `before`, in the order of the file: the ones between the constructs.
    fn drain(&mut self, tokens: &[TokenAndRange<'_>], next: &mut TokenCursor, before: Offset) {
        while let Some(scanned) = tokens
            .get(next.0)
            .filter(|each| start_of(each.range) < before)
        {
            self.token(scanned);
            next.0 = next.0.saturating_add(1);
        }
    }

    /// Writes `value` of the library's tree: each object, member and array is opened where it starts
    /// and closed where it ends, and the tokens the library scanned are written between.
    fn walk(&mut self, value: &Value<'_>, tokens: &[TokenAndRange<'_>], next: &mut TokenCursor) {
        match value {
            Value::Object(object) => {
                self.drain(tokens, next, start_of(object.range));
                self.enter(Piece::Object, start_of(object.range));
                for property in &object.properties {
                    self.drain(tokens, next, start_of(property.range));
                    self.enter(Piece::Member, start_of(property.range));
                    self.walk(&property.value, tokens, next);
                    self.drain(tokens, next, end_of(property.range));
                    self.leave(end_of(property.range));
                }
                self.drain(tokens, next, end_of(object.range));
                self.leave(end_of(object.range));
            }
            Value::Array(array) => {
                self.drain(tokens, next, start_of(array.range));
                self.enter(Piece::Array, start_of(array.range));
                for element in &array.elements {
                    self.walk(element, tokens, next);
                }
                self.drain(tokens, next, end_of(array.range));
                self.leave(end_of(array.range));
            }
            Value::StringLit(_)
            | Value::NumberLit(_)
            | Value::BooleanLit(_)
            | Value::NullKeyword(_) => {}
        }
    }

    /// Writes the tokens of a file the library read, opening each construct where it starts and closing
    /// it where it ends.
    fn structured(&mut self, parsed: &ParseResult<'_>) {
        let tokens = parsed.tokens.as_deref().unwrap_or_default();
        let mut next = TokenCursor(0);
        if let Some(value) = &parsed.value {
            self.walk(value, tokens, &mut next);
        }
        self.drain(tokens, &mut next, Offset::from(u32::MAX));
    }

    /// Writes the tokens the library scans before it fails, flat under the root.
    fn flat(&mut self, text: JsoncText<'_>) {
        let mut scanner = Scanner::new(text.0, &scanning());
        while let Ok(Some(found)) = scanner.scan() {
            let piece = TokenAndRange {
                range: Range::new(scanner.token_start(), scanner.token_end()),
                token: found,
            };
            self.token(&piece);
        }
    }

    /// What a file read as json as the standard defines it has that json with comments has not, as
    /// diagnostics: a comment, a comma before a closing brace or bracket, and no value.
    fn strictness(&mut self, parsed: &ParseResult<'_>) {
        if parsed.value.is_none() {
            self.diagnose(
                NameText::from(NO_VALUE),
                Offset::from(0_u32),
                Offset::from(0_u32),
            );
        }
        let mut comma: Option<Range> = None;
        for scanned in parsed.tokens.iter().flatten() {
            match scanned.token {
                Scanned::CommentLine(_) | Scanned::CommentBlock(_) => {
                    self.diagnose(
                        NameText::from(COMMENT_IN_JSON),
                        start_of(scanned.range),
                        end_of(scanned.range),
                    );
                }
                Scanned::Comma => comma = Some(scanned.range),
                Scanned::CloseBrace | Scanned::CloseBracket => {
                    if let Some(trailing) = comma.take() {
                        self.diagnose(
                            NameText::from(TRAILING_COMMA_IN_JSON),
                            start_of(trailing),
                            end_of(trailing),
                        );
                    }
                }
                Scanned::OpenBrace
                | Scanned::OpenBracket
                | Scanned::Colon
                | Scanned::String(_)
                | Scanned::Word(_)
                | Scanned::Boolean(_)
                | Scanned::Number(_)
                | Scanned::Null => comma = None,
            }
        }
    }

    /// What a string of the file has that the standard does not allow and the library reads: a control
    /// character written as it is. Both dialects are told, as the configuration files of TypeScript and
    /// VS Code are.
    fn controls(&mut self, parsed: &ParseResult<'_>, text: JsoncText<'_>) {
        for scanned in parsed.tokens.iter().flatten() {
            if !matches!(scanned.token, Scanned::String(_)) {
                continue;
            }
            let inside = text
                .0
                .get(scanned.range.start..scanned.range.end)
                .unwrap_or_default();
            if let Some(found) = inside.bytes().position(|byte| byte < b' ') {
                let at = offset(Count::from(scanned.range.start + found));
                self.diagnose(
                    NameText::from(CONTROL_IN_STRING),
                    at,
                    offset(Count::from(scanned.range.start + found + 1)),
                );
            }
        }
    }

    /// What the library said of a file it could not read, as a diagnostic.
    fn refusal(&mut self, error: &ParseError) {
        let message = error.to_string();
        let range = error.range();
        self.diagnose(
            NameText::from(message.as_str()),
            start_of(range),
            end_of(range),
        );
    }

    /// Writes what the library read of a file under the open file node, followed by its diagnostics.
    fn write(
        &mut self,
        outcome: &Result<ParseResult<'_>, ParseError>,
        content: JsoncText<'_>,
        whole: Count,
        dialect: Dialect,
    ) {
        let length = offset(whole);
        match outcome {
            Ok(parsed) => self.structured(parsed),
            Err(_) => self.flat(content),
        }
        self.close(length);
        if content.0.len() < usize::from(whole) {
            self.diagnose(
                NameText::from(NOT_UTF8),
                offset(Count::from(content.0.len())),
                length,
            );
        }
        match outcome {
            Ok(parsed) => {
                self.controls(parsed, content);
                if dialect == Dialect::Strict {
                    self.strictness(parsed);
                }
            }
            Err(error) => self.refusal(error),
        }
    }
}
