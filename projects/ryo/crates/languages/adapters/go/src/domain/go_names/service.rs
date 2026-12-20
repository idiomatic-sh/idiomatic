//! Interpret Go names and project their relation rows.

use super::constants::{BLANK, DOT};
use super::interface::GoNamesServicePort;
use super::types::{
    Blankness, Callee, Dottedness, NameAdjacency, Placement, ResolvedSymbol, Unresolved,
};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{DottedBuffer, WalkWords, WalkedTree};
use crate::domain::literals::interface::LiteralsServicePort;
use crate::domain::literals::types::{DecodedString, StringOccurrence, Unquoted, Written};
use crate::domain::nodes::types::Node;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::ChildNodes;
use crate::domain::syntax::types::ChildTokens;
use crate::domain::syntax::types::Text;
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::tokens::constants::{BLOCK_COMMENT_CLOSE, BLOCK_COMMENT_OPEN, LINE_COMMENT};
use crate::domain::tokens::types::Token;
use ryo_language::CallArgumentRow;
use ryo_language::Element;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::SignedCellCount;
use ryo_language::StaticCallRow;
use ryo_language::StaticImportRow;
use ryo_language::StringLiteralRow;
use ryo_language::Symbol;
use ryo_language::TermsServicePort as Terms;
use ryo_language::TextBytes;
use ryo_language::UnknownReason;
/// The node an expression is a selection or an instantiation of: its operand.
fn operand(tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
    ChildNodes::from((tree.table, at)).next()
}

/// The identifier a selection selects: its last node.
fn selected(tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
    ChildNodes::from((tree.table, at))
        .last()
        .filter(|each| Kind::from((tree.table, *each)) == Kind::Node(Node::Ident))
}

/// The first token among the children of the element at `of`.
fn first_token(tree: &WalkedTree<'_>, of: Position) -> Option<Position> {
    Element::from((tree.table, of))
        .children
        .iter()
        .copied()
        .find(|each| Leaf::from((tree.table, *each)) == Leaf::Token)
}

/// Adds the dotted name the expression at `at` writes to the reusable buffer.
fn push_dotted(tree: &WalkedTree<'_>, name: &mut DottedBuffer, at: Position) {
    match Kind::from((tree.table, at)) {
        Kind::Node(Node::Ident) => {
            if let Some(tok) = first_token(tree, at) {
                name.0
                    .push_str(Text::from((tree.table, tree.source, tok)).0);
            }
        }
        Kind::Node(Node::SelectorExpr) => {
            if let Some(value) = operand(tree, at) {
                push_dotted(tree, name, value);
            }
            name.0.push_str(DOT);
            if let Some(selection) = selected(tree, at) {
                push_dotted(tree, name, selection);
            }
        }
        Kind::Node(Node::IndexListExpr) => {
            if let Some(value) = operand(tree, at) {
                push_dotted(tree, name, value);
            }
        }
        Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => {}
    }
}

/// The base of a type: a pointer, a parenthesized type and the type arguments of a generic one are stripped.
fn base(tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
    let mut at = at;
    while matches!(
        Kind::from((tree.table, at)),
        Kind::Node(Node::StarExpr | Node::ParenExpr | Node::IndexExpr | Node::IndexListExpr)
    ) {
        at = ChildNodes::from((tree.table, at)).next()?;
    }
    Some(at)
}

/// Whether nothing but blank space is written before the element at `at` on its line.
fn placement(tree: &WalkedTree<'_>, at: Position) -> Placement {
    let start = usize::try_from(u32::from(Element::from((tree.table, at)).span.start))
        .unwrap_or(usize::MAX);
    let source = <&[u8]>::from(tree.source);
    let before = source.get(..start).unwrap_or_default();
    let line = before
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(before, |newline| {
            before.get(newline + 1..).unwrap_or_default()
        });
    if line.iter().all(u8::is_ascii_whitespace) {
        Placement::LineStart
    } else {
        Placement::AfterCode
    }
}

/// Whether `next` starts on the line after the one `last` ends on, with only blank space between them.
fn adjacency(tree: &WalkedTree<'_>, last: Position, next: Position) -> NameAdjacency {
    let from = usize::try_from(u32::from(Element::from((tree.table, last)).span.end))
        .unwrap_or(usize::MAX);
    let to = usize::try_from(u32::from(Element::from((tree.table, next)).span.start))
        .unwrap_or(usize::MAX);
    let source = <&[u8]>::from(tree.source);
    let gap = source.get(from..to).unwrap_or_default();
    if gap.iter().all(u8::is_ascii_whitespace) && gap.split(|byte| *byte == b'\n').count() == 2 {
        NameAdjacency::NextLine
    } else {
        NameAdjacency::Apart
    }
}

/// Worker-bound reader for Go names.
#[derive(Clone, Debug)]
pub(super) struct GoNamesService<I, N, T, D, C, W> {
    /// Worker-selected enclosing scope reader.
    scopes: C,
    /// Recorder selected at worker construction.
    instruments: I,
    /// Intern the spelling selected by the reader.
    dictionaries: W,
    /// Worker-selected unknown symbol encoding.
    terms: N,
    /// Selected string reader shared by imports and literals.
    tokens: T,
    /// Decoder bound at worker construction.
    decoder: D,
}
impl<I: Instruments, N, T, D, C, W> GoNamesService<I, N, T, D, C, W> {
    /// Bind this reader once for the worker.
    pub(super) const fn new(
        instruments: I,
        dictionaries: W,
        terms: N,
        tokens: T,
        decoder: D,
        scopes: C,
    ) -> Self {
        Self {
            scopes,
            instruments,
            dictionaries,
            terms,
            tokens,
            decoder,
        }
    }
}
impl<
    I: Instruments,
    N: Terms,
    T: StringTokenServicePort,
    D: LiteralsServicePort,
    C: ScopeLookupServicePort,
    W: Dictionaries,
> GoNamesService<I, N, T, D, C, W>
{
    /// Resolve the identifier passed by an argument, peeling parentheses and indirection.
    fn passed(&self, tree: &WalkedTree<'_>, symbols: &WalkWords<'_>, argument: Position) -> Symbol {
        let mut current = argument;
        loop {
            match Kind::from((tree.table, current)) {
                Kind::Node(Node::Ident) => {
                    return Option::from(self.name_of(tree, symbols, current))
                        .unwrap_or(Symbol::NO_SYMBOL);
                }
                Kind::Node(Node::ParenExpr | Node::StarExpr) => {}
                Kind::Node(Node::UnaryExpr)
                    if ChildTokens::from((tree.table, current))
                        .find(|each| each.token == Token::And)
                        .map(|each| each.at)
                        .is_some() => {}
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => return Symbol::NO_SYMBOL,
            }
            match ChildNodes::from((tree.table, current)).next() {
                Some(inner) => current = inner,
                None => return Symbol::NO_SYMBOL,
            }
        }
    }
    /// Intern decoded text or record a non-text literal.
    fn string_or_unknown(&self, symbols: &WalkWords<'_>, decoded: Option<Unquoted<'_>>) -> Symbol {
        decoded.map_or_else(
            || self.unknown(Unresolved::NotText),
            |decoded| self.named(symbols, NameText::from(decoded.0.as_ref())),
        )
    }

    /// Identify strings declaring an import path.
    fn specifier(tree: &WalkedTree<'_>, at: Position) -> Flag {
        if Kind::from((tree.table, Element::from((tree.table, at)).parent))
            == Kind::Node(Node::ImportSpec)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Distinguish conversions from named and dynamic calls.
    fn callee_of(&self, tree: &WalkedTree<'_>, callee: Position) -> Callee {
        if matches!(
            Kind::from((tree.table, callee)),
            Kind::Node(
                Node::ArrayType
                    | Node::MapType
                    | Node::ChanType
                    | Node::FuncType
                    | Node::StructType
                    | Node::InterfaceType,
            )
        ) {
            Callee::Conversion
        } else if self.dottedness(tree, callee) == Dottedness::Dotted {
            Callee::Named
        } else {
            Callee::Dynamic
        }
    }

    /// Resolve an import's target through the selected token reader.
    fn import_target(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> Option<Symbol> {
        let path = ChildNodes::from((tree.table, at)).last()?;
        let decoded = Option::from(self.tokens.string_token(tree, path))
            .map(|tok| Written(Text::from((tree.table, tree.source, tok)).0))
            .and_then(|literal| Option::from(self.decoder.unquoted(literal)));
        Some(self.string_or_unknown(symbols, decoded))
    }
}
impl<
    I: Instruments,
    N: Terms,
    T: StringTokenServicePort,
    D: LiteralsServicePort,
    C: ScopeLookupServicePort,
    W: Dictionaries,
> GoNamesServicePort for GoNamesService<I, N, T, D, C, W>
{
    fn node(&self, tree: &WalkedTree<'_>, at: Position) -> NodeId {
        self.scopes.node(tree, at)
    }
    fn unknown(&self, reason: Unresolved) -> Symbol {
        let code = match reason {
            Unresolved::DynamicCallee => 32_u8,
            Unresolved::DeclaredByPackage => 33_u8,
            Unresolved::DotImport => 34_u8,
            Unresolved::NotText => 35_u8,
            Unresolved::Unnamed => 36_u8,
            Unresolved::AmbiguousKey => 37_u8,
        };
        self.terms.unknown_symbol(UnknownReason::from(code))
    }

    fn dottedness(&self, tree: &WalkedTree<'_>, at: Position) -> Dottedness {
        let mut at = at;
        loop {
            match Kind::from((tree.table, at)) {
                Kind::Node(Node::Ident) => return Dottedness::Dotted,
                Kind::Node(Node::SelectorExpr) if selected(tree, at).is_some() => {
                    match operand(tree, at) {
                        Some(value) => at = value,
                        None => return Dottedness::Other,
                    }
                }
                Kind::Node(Node::IndexListExpr) => match operand(tree, at) {
                    Some(value) => at = value,
                    None => return Dottedness::Other,
                },
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => return Dottedness::Other,
            }
        }
    }

    fn dotted(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> ResolvedSymbol {
        if self.dottedness(tree, at) == Dottedness::Other {
            return ResolvedSymbol::Absent;
        }
        if Kind::from((tree.table, at)) == Kind::Node(Node::Ident) {
            return Element::from((tree.table, at))
                .children
                .iter()
                .copied()
                .find(|each| Leaf::from((tree.table, *each)) == Leaf::Token)
                .map(|each| NameText::from(Text::from((tree.table, tree.source, each)).0))
                .map(|text| self.named(symbols, text))
                .into();
        }
        let mut name = symbols.dotted.borrow_mut();
        name.0.clear();
        push_dotted(tree, &mut name, at);
        ResolvedSymbol::Present(self.named(symbols, NameText::from(name.0.as_str())))
    }

    fn import_binding(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> Symbol {
        let mut written_nodes = ChildNodes::from((tree.table, at));
        let (first, second) = (written_nodes.next(), written_nodes.next());
        match (first, second) {
            (Some(alias), Some(_)) => {
                if Element::from((tree.table, alias))
                    .children
                    .iter()
                    .copied()
                    .find(|each| Kind::from((tree.table, *each)) == Kind::Token(Token::Period))
                    .is_some()
                {
                    self.unknown(Unresolved::DotImport)
                } else {
                    Element::from((tree.table, alias))
                        .children
                        .iter()
                        .copied()
                        .find(|each| Leaf::from((tree.table, *each)) == Leaf::Token)
                        .map(|each| NameText::from(Text::from((tree.table, tree.source, each)).0))
                        .map_or_else(
                            || self.unknown(Unresolved::DeclaredByPackage),
                            |text| self.named(symbols, text),
                        )
                }
            }
            _ => self.unknown(Unresolved::DeclaredByPackage),
        }
    }

    fn name_of(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        ident: Position,
    ) -> ResolvedSymbol {
        (Kind::from((tree.table, ident)) == Kind::Node(Node::Ident))
            .then(|| {
                Element::from((tree.table, ident))
                    .children
                    .iter()
                    .copied()
                    .find(|each| Leaf::from((tree.table, *each)) == Leaf::Token)
                    .map(|each| NameText::from(Text::from((tree.table, tree.source, each)).0))
                    .map(|text| self.named(symbols, text))
            })
            .flatten()
            .into()
    }

    fn blankness(&self, tree: &WalkedTree<'_>, ident: Position) -> Blankness {
        if Text::from((tree.table, tree.source, ident)).0 == BLANK {
            Blankness::Blank
        } else {
            Blankness::Named
        }
    }

    fn embedded_name(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> ResolvedSymbol {
        let Some(at) = base(tree, at) else {
            return ResolvedSymbol::Absent;
        };
        if Kind::from((tree.table, at)) == Kind::Node(Node::SelectorExpr) {
            let Some(each) = ChildNodes::from((tree.table, at)).last() else {
                return ResolvedSymbol::Absent;
            };
            self.name_of(tree, symbols, each)
        } else {
            self.name_of(tree, symbols, at)
        }
    }

    fn base_of(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> ResolvedSymbol {
        let Some(at) = base(tree, at) else {
            return ResolvedSymbol::Absent;
        };
        self.dotted(tree, symbols, at)
    }

    fn comment_text(&self, tree: &WalkedTree<'_>, symbols: &WalkWords<'_>, at: Position) -> Symbol {
        let text = Text::from((tree.table, tree.source, at)).0;
        let inner = text.strip_prefix(LINE_COMMENT).unwrap_or_else(|| {
            text.strip_prefix(BLOCK_COMMENT_OPEN).map_or(text, |rest| {
                rest.strip_suffix(BLOCK_COMMENT_CLOSE).unwrap_or(rest)
            })
        });
        self.named(symbols, NameText::from(inner))
    }

    fn documentation(&self, tree: &WalkedTree<'_>, at: Position) -> Flag {
        if placement(tree, at) == Placement::AfterCode {
            return Flag::Lowered;
        }
        let mut last = at;
        for next in Element::from((tree.table, Element::from((tree.table, at)).parent))
            .children
            .iter()
            .copied()
            .skip_while(|each| *each != at)
            .skip(1)
        {
            if Kind::from((tree.table, next)) == Kind::Extra(Extra::Whitespace) {
                continue;
            }
            if adjacency(tree, last, next) == NameAdjacency::Apart {
                return Flag::Lowered;
            }
            match Kind::from((tree.table, next)) {
                Kind::Token(Token::Comment) => last = next,
                Kind::Node(
                    Node::FuncDecl
                    | Node::GenDecl
                    | Node::TypeSpec
                    | Node::ValueSpec
                    | Node::ImportSpec
                    | Node::Field,
                )
                | Kind::Token(Token::Package) => return Flag::Raised,
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => return Flag::Lowered,
            }
        }
        Flag::Lowered
    }

    fn named(&self, symbols: &WalkWords<'_>, text: NameText<'_>) -> Symbol {
        Symbol::from(u32::from(self.dictionaries.intern(
            &mut symbols.dictionary.borrow_mut(),
            TextBytes::from(<&str>::from(text).as_bytes()),
        )))
    }

    fn static_import_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = StaticImportRow> + 'a {
        let measurement = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NameWriter.static_import_rows)
        )));
        tree.table[syntax_types::kind_bits(Kind::Node(Node::ImportSpec))]
            .iter()
            .filter_map(move |&at| {
                let _span = &measurement;
                let target = self.import_target(tree, words, at)?;
                Some(StaticImportRow {
                    occurrence: self.scopes.node(tree, at),
                    owner: self.scopes.owner(tree, at),
                    binding: self.import_binding(tree, words, at),
                    target,
                    file: tree.file,
                    span: Element::from((tree.table, at)).span,
                })
            })
    }
    fn static_call_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = StaticCallRow> + 'a {
        let measurement = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NameWriter.static_call_rows)
        )));
        tree.table[syntax_types::kind_bits(Kind::Node(Node::CallExpr))]
            .iter()
            .filter_map(move |&at| {
                let _span = &measurement;
                let callee = ChildNodes::from((tree.table, at)).next()?;
                let target = match self.callee_of(tree, callee) {
                    Callee::Named => Option::from(self.dotted(tree, words, callee))?,
                    Callee::Dynamic => self.unknown(Unresolved::DynamicCallee),
                    Callee::Conversion => return None,
                };
                Some(StaticCallRow {
                    occurrence: self.scopes.node(tree, at),
                    owner: self.scopes.owner(tree, at),
                    target,
                    file: tree.file,
                    span: Element::from((tree.table, callee)).span,
                })
            })
    }
    fn call_argument_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = CallArgumentRow> + 'a {
        let measurement = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NameWriter.call_argument_rows)
        )));
        tree.table[syntax_types::kind_bits(Kind::Node(Node::CallExpr))]
            .iter()
            .filter(move |&&at| {
                let _span = &measurement;
                ChildNodes::from((tree.table, at))
                    .next()
                    .is_some_and(|callee| self.callee_of(tree, callee) != Callee::Conversion)
            })
            .flat_map(move |&at| {
                ChildNodes::from((tree.table, at)).skip(1).enumerate().map(
                    move |(position, argument)| CallArgumentRow {
                        call: self.scopes.node(tree, at),
                        position: Integer::from(SignedCellCount::from_index(position).0),
                        expression: self.scopes.node(tree, argument),
                        passes: self.passed(tree, words, argument),
                        file: tree.file,
                        span: Element::from((tree.table, argument)).span,
                    },
                )
            })
    }
    fn string_literal_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = StringLiteralRow> + 'a {
        let measurement = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NameWriter.string_literal_rows)
        )));
        let strings = tree.table[syntax_types::kind_bits(Kind::Node(Node::BasicLit))]
            .iter()
            .filter_map(move |&at| {
                let token = Option::from(self.tokens.string_token(tree, at))?;
                Some(StringOccurrence {
                    at,
                    literal: Written(Text::from((tree.table, tree.source, token)).0),
                })
            });
        self.decoder
            .decode_strings(strings)
            .map(move |DecodedString { at, text }| {
                let _span = &measurement;
                StringLiteralRow {
                    occurrence: self.scopes.node(tree, at),
                    owner: self.scopes.owner(tree, at),
                    value: self.string_or_unknown(words, text),
                    file: tree.file,
                    span: Element::from((tree.table, at)).span,
                    import: Self::specifier(tree, at),
                }
            })
    }
}
