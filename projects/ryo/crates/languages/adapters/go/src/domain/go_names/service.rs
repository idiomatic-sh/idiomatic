//! Interpret Go names and project their relation rows.
use super::constants::{BLANK, DOT};
use super::interface::GoNamesServicePort;
use super::types::{Blankness, Callee, Dottedness, NameAdjacency, Placement, Unresolved};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{DottedBuffer, WalkWords, WalkedTree};
use crate::domain::literals::interface::LiteralsServicePort;
use crate::domain::literals::types::{DecodedString, StringOccurrence, Unquoted, Written};
use crate::domain::nodes::types::Node;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::syntax::{service as syntax, types as syntax_types};
use crate::domain::tokens::constants::{BLOCK_COMMENT_CLOSE, BLOCK_COMMENT_OPEN, LINE_COMMENT};
use crate::domain::tokens::types::Token;
use ryo_language::{
    CallArgumentRow, Dictionaries, Flag, Instruments, Integer, NameText, PointName, Position,
    StaticCallRow, StaticImportRow, StringLiteralRow, Symbol, Terms, TextBytes, UnknownReason,
};

/// The node an expression is a selection or an instantiation of: its operand.
fn operand(tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
    syntax::nodes(tree, at).next()
}

/// The identifier a selection selects: its last node.
fn selected(tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
    syntax::nodes(tree, at)
        .last()
        .filter(|each| syntax::kind(tree, *each) == Kind::Node(Node::Ident))
}

/// The first token among the children of the element at `of`.
fn first_token(tree: &WalkedTree<'_>, of: Position) -> Option<Position> {
    syntax::children(tree, of).find(|each| syntax::is_token(tree, *each) == Leaf::Token)
}

/// Adds the dotted name the expression at `at` writes to the reusable buffer.
fn push_dotted(tree: &WalkedTree<'_>, name: &mut DottedBuffer, at: Position) {
    match syntax::kind(tree, at) {
        Kind::Node(Node::Ident) => {
            if let Some(tok) = first_token(tree, at) {
                name.0.push_str(syntax::written(tree, tok).0);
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
        syntax::kind(tree, at),
        Kind::Node(Node::StarExpr | Node::ParenExpr | Node::IndexExpr | Node::IndexListExpr)
    ) {
        at = syntax::nodes(tree, at).next()?;
    }
    Some(at)
}

/// Whether nothing but blank space is written before the element at `at` on its line.
fn placement(tree: &WalkedTree<'_>, at: Position) -> Placement {
    let start = usize::try_from(u32::from(syntax::start_at(tree, at))).unwrap_or(usize::MAX);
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
    let from = usize::try_from(u32::from(syntax::end_at(tree, last))).unwrap_or(usize::MAX);
    let to = usize::try_from(u32::from(syntax::start_at(tree, next))).unwrap_or(usize::MAX);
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
            match syntax::kind(tree, current) {
                Kind::Node(Node::Ident) => {
                    return self
                        .name_of(tree, symbols, current)
                        .unwrap_or(Symbol::NO_SYMBOL);
                }
                Kind::Node(Node::ParenExpr | Node::StarExpr) => {}
                Kind::Node(Node::UnaryExpr)
                    if syntax::token(tree, current, Token::And).is_some() => {}
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => return Symbol::NO_SYMBOL,
            }
            match syntax::nodes(tree, current).next() {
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
        if syntax::kind(tree, syntax::parent(tree, at)) == Kind::Node(Node::ImportSpec) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Distinguish conversions from named and dynamic calls.
    fn callee_of(&self, tree: &WalkedTree<'_>, callee: Position) -> Callee {
        if matches!(
            syntax::kind(tree, callee),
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
        let path = syntax::nodes(tree, at).last()?;
        let decoded = self
            .tokens
            .string_token(tree, path)
            .map(|tok| Written(syntax::written(tree, tok).0))
            .and_then(|literal| self.decoder.unquoted(literal));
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
            match syntax::kind(tree, at) {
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
    ) -> Option<Symbol> {
        if self.dottedness(tree, at) == Dottedness::Other {
            return None;
        }
        if syntax::kind(tree, at) == Kind::Node(Node::Ident) {
            return syntax::first_token_text(tree, at).map(|text| self.named(symbols, text));
        }
        let mut name = symbols.dotted.borrow_mut();
        name.0.clear();
        push_dotted(tree, &mut name, at);
        Some(self.named(symbols, NameText::from(name.0.as_str())))
    }

    fn import_binding(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> Symbol {
        let mut written_nodes = syntax::nodes(tree, at);
        let (first, second) = (written_nodes.next(), written_nodes.next());
        match (first, second) {
            (Some(alias), Some(_)) => {
                if syntax::child(tree, alias, Kind::Token(Token::Period)).is_some() {
                    self.unknown(Unresolved::DotImport)
                } else {
                    syntax::first_token_text(tree, alias).map_or_else(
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
    ) -> Option<Symbol> {
        (syntax::kind(tree, ident) == Kind::Node(Node::Ident))
            .then(|| syntax::first_token_text(tree, ident).map(|text| self.named(symbols, text)))
            .flatten()
    }

    fn blankness(&self, tree: &WalkedTree<'_>, ident: Position) -> Blankness {
        if syntax::written(tree, ident).0 == BLANK {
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
    ) -> Option<Symbol> {
        let at = base(tree, at)?;
        if syntax::kind(tree, at) == Kind::Node(Node::SelectorExpr) {
            let each = syntax::nodes(tree, at).last()?;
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
    ) -> Option<Symbol> {
        let at = base(tree, at)?;
        self.dotted(tree, symbols, at)
    }

    fn comment_text(&self, tree: &WalkedTree<'_>, symbols: &WalkWords<'_>, at: Position) -> Symbol {
        let text = syntax::written(tree, at).0;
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
        for next in syntax::children(tree, syntax::parent(tree, at))
            .skip_while(|each| *each != at)
            .skip(1)
        {
            if syntax::kind(tree, next) == Kind::Extra(Extra::Whitespace) {
                continue;
            }
            if adjacency(tree, last, next) == NameAdjacency::Apart {
                return Flag::Lowered;
            }
            match syntax::kind(tree, next) {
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
                    occurrence: syntax::node_cell(tree, at),
                    owner: self.scopes.owner(tree, at),
                    binding: self.import_binding(tree, words, at),
                    target,
                    file: tree.file,
                    span: syntax::span_of(tree, at),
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
                let callee = syntax::nodes(tree, at).next()?;
                let target = match self.callee_of(tree, callee) {
                    Callee::Named => self.dotted(tree, words, callee)?,
                    Callee::Dynamic => self.unknown(Unresolved::DynamicCallee),
                    Callee::Conversion => return None,
                };
                Some(StaticCallRow {
                    occurrence: syntax::node_cell(tree, at),
                    owner: self.scopes.owner(tree, at),
                    target,
                    file: tree.file,
                    span: syntax::span_of(tree, callee),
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
                syntax::nodes(tree, at)
                    .next()
                    .is_some_and(|callee| self.callee_of(tree, callee) != Callee::Conversion)
            })
            .flat_map(move |&at| {
                syntax::nodes(tree, at)
                    .skip(1)
                    .enumerate()
                    .map(move |(position, argument)| CallArgumentRow {
                        call: syntax::node_cell(tree, at),
                        position: Integer::from(i64::try_from(position).unwrap_or(i64::MAX)),
                        expression: syntax::node_cell(tree, argument),
                        passes: self.passed(tree, words, argument),
                        file: tree.file,
                        span: syntax::span_of(tree, argument),
                    })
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
                let token = self.tokens.string_token(tree, at)?;
                Some(StringOccurrence {
                    at,
                    literal: Written(syntax::written(tree, token).0),
                })
            });
        self.decoder
            .decode_strings(strings)
            .map(move |DecodedString { at, text }| {
                let _span = &measurement;
                StringLiteralRow {
                    occurrence: syntax::node_cell(tree, at),
                    owner: self.scopes.owner(tree, at),
                    value: self.string_or_unknown(words, text),
                    file: tree.file,
                    span: syntax::span_of(tree, at),
                    import: Self::specifier(tree, at),
                }
            })
    }
}
