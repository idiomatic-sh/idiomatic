//! Read numeric literal properties in syntax order.
use super::constants::{FLOAT_NUMBER, WRITTEN_DIGITS_CAPACITY};
use super::interface::NumericLiteralsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::RustTree;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use crate::domain::syntax::constants::{NUMBER_UNREAD, NUMERIC_KIND, NUMERIC_VALUE};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::NumericLiteralRow;
use ryo_language::PointName;
use ryo_language::PropertyText;
use ryo_language::ReportText;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::FloatBits;

/// Reads Rust numbers with the worker's syntax and symbol services.
#[derive(Debug)]
pub(super) struct NumericLiteralsService<I, V, E, C, D> {
    /// The provider recorder.
    instruments: I,
    /// File traversal and cell conversion.
    view: V,
    /// Traversal of individual literal children and source spans.
    elements: E,
    /// Node identifier encoding.
    cells: C,
    /// Property decoding and float exactness.
    decoded: D,
}

impl<I: Instruments, V, E, C, D> NumericLiteralsService<I, V, E, C, D> {
    /// Bind the worker's dependencies once.
    pub(super) const fn new(instruments: I, view: V, elements: E, cells: C, decoded: D) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            decoded,
        }
    }
}

impl<I: Instruments, V: FileViewServicePort, E: Columns, C: Cells, D: Decoded>
    NumericLiteralsServicePort for NumericLiteralsService<I, V, E, C, D>
{
    fn numeric_literal_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = Result<NumericLiteralRow, ReportText<'static>>> {
        // Keep the established replay point across the service rename.
        let scope = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NumberWriter.numeric_literal_rows)
        )));
        let FileParts { tree, .. } = file;
        let literal = syntax_types::kind_bits(Kind::Node(Node::Literal));
        let tokens = [Token::IntNumber, Token::FloatNumber]
            .map(|token| syntax_types::kind_bits(Kind::Token(token)));
        self.view
            .visited(tree.elements, VisitScope::WithExpansions)
            .filter_map(move |at| {
                let _span = &scope;
                if self.elements.kind_at(tree.elements, at) != literal {
                    return None;
                }
                let token = self
                    .elements
                    .children(tree.elements, at)
                    .find(|child| tokens.contains(&self.elements.kind_at(tree.elements, *child)))?;
                let (PropertyText::Recorded(kind), PropertyText::Recorded(value)) = (
                    self.elements.property(tree.elements, at, NUMERIC_KIND),
                    self.elements.property(tree.elements, at, NUMERIC_VALUE),
                ) else {
                    return Some(Err(ReportText::from(NUMBER_UNREAD)));
                };
                let span = ByteSpan {
                    start: self.elements.start_at(tree.elements, at),
                    end: self.elements.end_at(tree.elements, at),
                };
                let token_span = ByteSpan {
                    start: self.elements.start_at(tree.elements, token),
                    end: self.elements.end_at(tree.elements, token),
                };
                Some(Ok(NumericLiteralRow {
                    id: self.cells.node_id(tree.file, at),
                    kind: self.view.word(words, kind),
                    value: self.view.word(words, value),
                    exact_digits: self.exactness(&tree, token_span, kind, value),
                    file: tree.file,
                    span,
                }))
            })
    }
}

impl<I, V, E, C, D: Decoded> NumericLiteralsService<I, V, E, C, D> {
    /// Checks whether a float's stored binary64 value preserves every written significant digit.
    fn exactness(
        &self,
        tree: &RustTree<'_>,
        span: ByteSpan,
        kind: NameText<'_>,
        value: NameText<'_>,
    ) -> Flag {
        if <&str>::from(kind) != FLOAT_NUMBER {
            return Flag::Raised;
        }
        let Ok(bits) = <&str>::from(value)
            .parse::<f64>()
            .map(|parsed| FloatBits::from(parsed.to_bits()))
        else {
            return Flag::Lowered;
        };
        let source: &[u8] = tree.source.into();
        let written = source
            .get(
                usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX)
                    ..usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX),
            )
            .unwrap_or_default();
        let mut digits = [0_u8; WRITTEN_DIGITS_CAPACITY];
        let mut length = 0_usize;
        for byte in written
            .iter()
            .take_while(|byte| byte.is_ascii_digit() || matches!(byte, b'_' | b'.'))
            .filter(|byte| **byte != b'_')
            .skip_while(|byte| **byte == b'0')
        {
            let Some(slot) = digits.get_mut(length) else {
                return Flag::Lowered;
            };
            *slot = *byte;
            length += 1;
        }
        match digits.get(..length).map(std::str::from_utf8) {
            Some(Ok(text)) => self.decoded.exact_digits(NameText::from(text), bits),
            Some(Err(_)) | None => Flag::Lowered,
        }
    }
}
