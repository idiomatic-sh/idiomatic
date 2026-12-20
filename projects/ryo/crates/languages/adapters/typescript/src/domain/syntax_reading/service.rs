//! Implementation of `SyntaxReadingServicePort` over `TypeScriptFile` and `WordSink`.
use super::interface::NumericLiteralRowsServicePort;
use super::interface::SyntaxReadingServicePort;
use super::types::WordSink;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{TokenOrdinal, TypeScriptFile};
use crate::domain::model::types::WordBuffer;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    FLOAT_NUMBER, LEGACY_OCTAL_PREFIX, NUMERIC_KIND, NUMERIC_VALUE, RECEIVER, REQUIRE,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, Leaf};
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileSummary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::KindBits;
use ryo_language::NameText;
use ryo_language::NumericLiteralRow;
use ryo_language::Offset;
use ryo_language::ParameterKind;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::PropertyId;
use ryo_language::PropertyText;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::author::concepts::decoded::constants::WRITTEN_DIGITS_BYTES;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::author::concepts::symbol_table::types::SymbolText;

/// Reads syntax with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct SyntaxReadingService<Owner, V = (), D = (), L = (), N = (), Output = ()> {
    /// Checks significant digits against the selected binary64 representation.
    decoder: N,
    /// Resolves the selected parser properties.
    lookup: L,
    /// Resolve worker-local spellings.
    dictionaries: D,
    /// The worker owns its recorder. A projection borrows the entire worker.
    owner: Owner,
    /// A bound projection borrows one concrete destination for its entire lifetime.
    output: Output,
    /// Worker-bound file view operations.
    views: V,
}

impl<D: Dictionaries, I, V, L: TreeLookup, N: Decoded> SyntaxReadingService<I, V, D, L, N>
where
    I: Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(
        instruments: I,
        decoder: N,
        dictionaries: D,
        lookup: L,
        views: V,
    ) -> Self {
        Self {
            decoder,
            lookup,
            dictionaries,
            owner: instruments,
            output: (),
            views,
        }
    }

    /// Whether a numeric literal written as `raw`, of the parser's `kind` and `value`, writes digits its value gives back.
    #[must_use = "returns whether the literal digits round-trip exactly"]
    fn exactness_of(&self, kind: NameText<'_>, value: NameText<'_>, raw: NameText<'_>) -> Flag {
        if <&str>::from(kind) != FLOAT_NUMBER {
            return Flag::Raised;
        }
        let Ok(parsed_value) = <&str>::from(value).parse::<f64>() else {
            return Flag::Lowered;
        };
        let raw = <&str>::from(raw).as_bytes();
        let (prefix, rest) = match raw {
            [
                b'0',
                prefix @ (b'x' | b'X' | b'o' | b'O' | b'b' | b'B'),
                rest @ ..,
            ] => (Some([b'0', prefix.to_ascii_lowercase()]), rest),
            [b'0', rest @ ..]
                if !rest.is_empty() && rest.iter().all(|byte| matches!(byte, b'0'..=b'7')) =>
            {
                (Some(LEGACY_OCTAL_PREFIX), rest)
            }
            decimal => (None, decimal),
        };
        let decimal = prefix.is_none();
        let mut digits = [0_u8; WRITTEN_DIGITS_BYTES.0];
        let mut length = 0;
        let significant = rest
            .iter()
            .take_while(|byte| !decimal || !matches!(byte, b'e' | b'E'))
            .filter(|byte| **byte != b'_')
            .skip_while(|byte| **byte == b'0');
        for byte in prefix.iter().flatten().chain(significant) {
            let Some(slot) = digits.get_mut(length) else {
                return Flag::Lowered;
            };
            *slot = *byte;
            length += 1;
        }
        match digits.get(..length).map(std::str::from_utf8) {
            Some(Ok(text)) => self.decoder.exact_digits(
                NameText::from(text),
                FloatBits::from(parsed_value.to_bits()),
            ),
            Some(Err(_)) | None => Flag::Lowered,
        }
    }
}

impl<D: Dictionaries, I, V, L: TreeLookup, N: Decoded + Clone + Send + Sync + 'static>
    SyntaxReadingServicePort for SyntaxReadingService<I, V, D, L, N>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
{
    type Instruments = I;

    fn word_sink<'w>(&self, words: &'w mut Dictionary, built: &'w mut WordBuffer) -> WordSink<'w> {
        built.0.clear();
        WordSink { words, built }
    }

    fn kind_bits(&self, file: &TypeScriptFile<'_>, at: Position) -> KindBits {
        Element::from((file.table, at)).kind
    }

    fn kind(&self, file: &TypeScriptFile<'_>, at: Position) -> Kind {
        syntax_types::kind_of(Element::from((file.table, at)).kind)
    }

    fn is_token(&self, file: &TypeScriptFile<'_>, at: Position) -> Leaf {
        if usize::try_from(u32::from(at))
            .is_ok_and(|index| index >= usize::from(FileSummary::from(file.table).nodes))
        {
            Leaf::Token
        } else {
            Leaf::Node
        }
    }

    fn parent(&self, file: &TypeScriptFile<'_>, at: Position) -> Position {
        Element::from((file.table, at)).parent
    }

    fn children<'a>(
        &'a self,
        file: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        Element::from((file.table, at)).children.iter().copied()
    }

    fn nodes<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.children(tree, at)
            .filter(|child| matches!(self.kind(tree, *child), Kind::Node(_)))
    }

    fn specifier(&self, tree: &TypeScriptFile<'_>, at: Position) -> Flag {
        let enclosing = self.parent(tree, at);
        let enclosing_kind = self.kind(tree, enclosing);
        let imports = if matches!(
            enclosing_kind,
            Kind::Node(
                Node::ImportDeclaration
                    | Node::ExportAllDeclaration
                    | Node::ExportNamedDeclaration
                    | Node::ImportExpression
                    | Node::TSExternalModuleReference
                    | Node::TSImportType
            )
        ) {
            true
        } else if enclosing_kind == Kind::Node(Node::TSLiteralType) {
            self.kind(tree, self.parent(tree, enclosing)) == Kind::Node(Node::TSImportType)
        } else if enclosing_kind == Kind::Node(Node::CallExpression) {
            let mut parts = self.nodes(tree, enclosing);
            parts.next().is_some_and(|callee| {
                self.kind(tree, callee) == Kind::Node(Node::Identifier)
                    && <&str>::from(self.written(tree, callee)) == REQUIRE
            }) && parts.next() == Some(at)
        } else {
            false
        };
        if imports { Flag::Raised } else { Flag::Lowered }
    }

    fn start_of(&self, file: &TypeScriptFile<'_>, at: Position) -> Offset {
        Element::from((file.table, at)).span.start
    }

    fn end_of(&self, file: &TypeScriptFile<'_>, at: Position) -> Offset {
        Element::from((file.table, at)).span.end
    }

    fn decoded_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> super::types::DecodedText<'a> {
        let Ok(index) = usize::try_from(u32::from(at)) else {
            return super::types::DecodedText::Absent;
        };
        let Some(token) = index.checked_sub(usize::from(FileSummary::from(file.table).nodes))
        else {
            return super::types::DecodedText::Absent;
        };
        let Ok(token_u32) = u32::try_from(token) else {
            return super::types::DecodedText::Absent;
        };
        let Ok(found) = file
            .decoded
            .places
            .binary_search_by_key(&TokenOrdinal(token_u32), |place| place.token)
        else {
            return super::types::DecodedText::Absent;
        };
        let Some(entry) = file.decoded.places.get(found).copied() else {
            return super::types::DecodedText::Absent;
        };
        let Ok(from) = usize::try_from(u32::from(entry.start)) else {
            return super::types::DecodedText::Absent;
        };
        let Ok(to) = usize::try_from(u32::from(entry.end)) else {
            return super::types::DecodedText::Absent;
        };
        file.decoded
            .texts
            .0
            .get(from..to)
            .map(NameText::from)
            .into()
    }

    fn property_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_>,
        at: Position,
        property: PropertyId,
    ) -> super::types::ElementProperty<'a> {
        match self.lookup.property_of(file.table, at, property) {
            PropertyText::Recorded(value) => super::types::ElementProperty::Recorded(value),
            PropertyText::Unrecorded => super::types::ElementProperty::Unrecorded,
        }
    }

    fn last(&self, file: &TypeScriptFile<'_>, at: Position) -> Position {
        Position::from(
            u32::from(Element::from((file.table, at)).subtree_end)
                .saturating_sub(1)
                .max(u32::from(at)),
        )
    }

    fn positions<'a>(
        &'a self,
        file: &'a TypeScriptFile<'_>,
    ) -> impl Iterator<Item = Position> + 'a {
        (0..usize::from(FileSummary::from(file.table).elements))
            .map(|index| Position::from(u32::try_from(index).unwrap_or(u32::MAX)))
    }

    fn written<'a>(&self, file: &TypeScriptFile<'a>, at: Position) -> NameText<'a> {
        NameText::from(SymbolText::from((
            file.source,
            self.start_of(file, at),
            self.end_of(file, at),
        )))
    }

    fn spelling(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        let text = self.written(file, at);
        self.derived(words, text)
    }

    fn kind_symbol(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        let element = self.kind(file, at);
        self.derived(words, syntax_types::kind_name(element))
    }

    fn parameter_kind(&self, file: &TypeScriptFile<'_>, at: Position) -> ParameterKind {
        match self.kind(file, at) {
            Kind::Node(Node::RestElement) => ParameterKind::VariadicPositional,
            Kind::Node(Node::Identifier)
                if <&str>::from(self.written(file, at))
                    .strip_prefix(RECEIVER)
                    .is_some_and(|rest| {
                        rest.chars().next().is_none_or(|character| {
                            !(character == '_' || character == '$' || character.is_alphanumeric())
                        })
                    }) =>
            {
                ParameterKind::Receiver
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) | Kind::Pattern(_) => {
                ParameterKind::Positional
            }
        }
    }

    fn derived(&self, words: &mut WordSink<'_>, text: NameText<'_>) -> Symbol {
        let id = self
            .dictionaries
            .intern(words.words, TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }

    fn text_of<'a>(
        &self,
        words: &'a WordSink<'_>,
        symbol: Symbol,
    ) -> super::types::InternedText<'a> {
        let bytes = TextBytes::from(&words.words[TextId::from(u32::from(symbol))]);
        match std::str::from_utf8(<&[u8]>::from(bytes)) {
            Ok(spelling) => super::types::InternedText::Valid(NameText::from(spelling)),
            Err(_invalid_utf8) => super::types::InternedText::InvalidUtf8,
        }
    }

    type NumericLiteralRows<'a, Out: RowsServicePort<NumericLiteralRow> + 'a>
        = SyntaxReadingService<&'a Self, (), (), (), (), &'a mut Out>
    where
        Self: 'a;
}

impl<
    D: Dictionaries,
    I,
    V,
    L: TreeLookup,
    N: Decoded + Clone + Send + Sync + 'static,
    Out: RowsServicePort<NumericLiteralRow>,
> NumericLiteralRowsServicePort
    for SyntaxReadingService<&SyntaxReadingService<I, V, D, L, N>, (), (), (), (), &mut Out>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
{
    fn numeric_literal_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NumericWriter.numeric_literal_rows)
        )));
        for at in reader.views.of_kinds(file, &[Kind::Node(Node::Literal)]) {
            let (PropertyText::Recorded(kind), PropertyText::Recorded(value)) = (
                reader.lookup.property_of(file.table, at, NUMERIC_KIND),
                reader.lookup.property_of(file.table, at, NUMERIC_VALUE),
            ) else {
                continue;
            };
            rows.write(NumericLiteralRow {
                id: reader.views.node_cell(file, at),
                kind: reader.views.word(words, kind),
                value: reader.views.word(words, value),
                exact_digits: reader.exactness_of(kind, value, reader.views.written(file, at)),
                file: file.file,
                span: reader.views.span_at(file, at),
            });
        }

        reader.owner.leave(start, &[]);
    }
}

impl<'a, Worker, Out> From<(&'a Worker, &'a mut Out)>
    for SyntaxReadingService<&'a Worker, (), (), (), (), &'a mut Out>
{
    fn from((owner, output): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            owner,
            output,
            decoder: (),
            lookup: (),
            dictionaries: (),
            views: (),
        }
    }
}
