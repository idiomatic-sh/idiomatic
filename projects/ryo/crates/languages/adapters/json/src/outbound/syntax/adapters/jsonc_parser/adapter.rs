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

use super::types::{JsoncText, Reporting};
use super::writer::{JsonTokenWriter, Sink as _};
use crate::domain::file_view::types::{Decodings, OpenConstruct};
use crate::domain::syntax::types::Dialect;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use jsonc_parser::errors::ParseError;
use jsonc_parser::{
    CollectOptions, CommentCollectionStrategy, ParseOptions, ParseResult, parse_to_ast,
};
use ryo_language::{ByteSlice, Count, FileTreeWriter, Trees};

/// The `jsonc_parser` syntax adapter.
#[derive(Debug)]
pub(crate) struct SyntaxJsoncParserAdapter<I, V, T, G> {
    /// Interprets value kinds and assigns field codes.
    pub(crate) grammar: G,
    /// Records decoded strings in the selected file view.
    pub(crate) view: V,
    /// Supplies the readable source prefix.
    pub(crate) trees: T,
    /// The instrument kit supplied by the language composition root.
    pub(crate) instruments: I,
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

impl<
    I: ryo_language::Instruments,
    V: crate::domain::file_view::interface::FileView + Send + Sync,
    T: Trees + Send + Sync,
    G: crate::domain::syntax::interface::Syntax + Send + Sync,
> SyntaxOutboundPort<I> for SyntaxJsoncParserAdapter<I, V, T, G>
{
    fn read(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        decodings: &mut Decodings,
        open: &mut Vec<OpenConstruct>,
        builder: &mut FileTreeWriter<'_, I>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxJsoncParserAdapter.read)
            )));
        let readable = self.trees.readable_text(ByteSlice::from(text.0));
        let content = JsoncText(<&str>::from(readable.0));
        let outcome = parsed(content);
        let mut writer = JsonTokenWriter::new(
            &self.view,
            &self.grammar,
            builder,
            decodings,
            open,
            content,
            reporting_of(&outcome),
        );
        writer.write(&outcome, Count::from(text.0.len()), dialect);
        self.instruments.leave(mark, &[]);
    }
}

/// What the library makes of `content`.
fn parsed(content: JsoncText<'_>) -> Result<ParseResult<'_>, ParseError> {
    let collect = CollectOptions {
        comments: CommentCollectionStrategy::AsTokens,
        tokens: true,
    };
    parse_to_ast(content.0, &collect, &grammar())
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
