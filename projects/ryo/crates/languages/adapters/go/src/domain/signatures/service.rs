//! Implementation of `Signatures`.

use super::constants::{PARAMETER, RECEIVER, RESULT, VARIADIC};
use super::interface::Signatures;
use super::types::{Callable, Listing, Signature, SignatureParam};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNames;
use crate::domain::go_names::types::Unresolved;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::ReadSyntax as _;
use crate::domain::syntax::interface::ReadWords as _;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;
use ryo_language::TreeRead as _;
use ryo_language::{Count, Integer, ParameterKind, Position};

/// Provider-bound Signatures operations.
#[derive(Clone, Debug)]
pub(crate) struct SignaturesService<I, N, C> {
    /// Node identifiers for relation rows.
    cells: C,
    /// Selected instruments for this provider.
    instruments: I,
    /// Resolve function names and unnamed parameters.
    parameter_names: N,
}

impl<C: ryo_language::Cells, I: ryo_language::Instruments, N: GoNames> SignaturesService<I, N, C> {
    /// Bind the worker instruments and readers at provider construction.
    pub(crate) const fn new(instruments: I, parameter_names: N, cells: C) -> Self {
        Self {
            cells,
            instruments,
            parameter_names,
        }
    }
}

/// Whether the list at `list` is written between brackets: the type parameters of a function or a type.
fn bracketed(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    list: Position,
) -> Option<Position> {
    tree.children(list)
        .next()
        .filter(|first| tree.kind(*first) == Kind::Token(Token::Lbrack))
}

/// The parts of the function type at `function_type`.
fn of_type(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    function_type: Position,
) -> Signature {
    let named = tree
        .nodes(function_type)
        .any(|each| tree.kind(each) == Kind::Node(Node::Ident));
    let mut found = Signature::default();
    let mut passed = false;
    for each in tree.nodes(function_type) {
        if tree.kind(each) == Kind::Node(Node::Ident) {
            found.name = Some(each);
            passed = true;
            continue;
        }
        if tree.kind(each) == Kind::Node(Node::FieldList) {
            if named && !passed {
                found.receiver = Some(each);
            } else if bracketed(tree, each).is_some() {
                found.type_parameters = Some(each);
            } else if found.parameters.is_none() {
                found.parameters = Some(each);
            } else {
                found.results = Some(each);
            }
        }
    }
    found
}

/// How many nodes a field holds: all its names, and then their type.
fn held(tree: &WalkedTree<'_, impl ryo_language::Instruments>, field: Position) -> Count {
    Count::from(tree.nodes(field).count())
}

/// How many names a field declares: all its nodes but the last, unless it has only one, which is a type.
fn named(tree: &WalkedTree<'_, impl ryo_language::Instruments>, field: Position) -> Count {
    Count::from(usize::from(held(tree, field)).saturating_sub(1))
}

/// How many places a field takes in its list: one for each name, one for a field with none.
fn width(tree: &WalkedTree<'_, impl ryo_language::Instruments>, field: Position) -> Count {
    Count::from(usize::from(named(tree, field)).max(1))
}

/// The place of the parameter `offset` places after the first of a field that starts `before` places into its list.
fn place(before: Count, offset: Count) -> Integer {
    Integer::from(i64::try_from(usize::from(before) + usize::from(offset)).unwrap_or(i64::MAX))
}

impl<C: ryo_language::Cells, I: ryo_language::Instruments, N: GoNames> Signatures
    for SignaturesService<I, N, C>
{
    fn signature(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        function: Position,
    ) -> Signature {
        let Some(function_type) = tree
            .nodes(function)
            .find(|each| tree.kind(*each) == Kind::Node(Node::FuncType))
        else {
            return Signature::default();
        };
        let mut found = of_type(tree, function_type);
        found.body = tree.child(function, Kind::Node(Node::BlockStmt));
        found
    }

    fn listing(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        list: Position,
    ) -> Option<Listing> {
        let holder = tree.parent(list);
        match tree.kind(holder) {
            Kind::Node(Node::StructType) => Some(Listing::Members),
            Kind::Node(Node::InterfaceType) => Some(Listing::Methods),
            Kind::Node(Node::TypeSpec) => Some(Listing::TypeParameters),
            Kind::Node(Node::FuncType) => {
                let parts = of_type(tree, holder);
                [
                    (parts.receiver, Listing::Receiver),
                    (parts.type_parameters, Listing::TypeParameters),
                    (parts.parameters, Listing::Parameters),
                    (parts.results, Listing::Results),
                ]
                .into_iter()
                .find(|(place, _)| *place == Some(list))
                .map(|(_, listing)| listing)
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
        }
    }

    fn callable(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        list: Position,
    ) -> Option<Callable> {
        let function_type = tree.parent(list);
        if tree.kind(function_type) != Kind::Node(Node::FuncType) {
            return None;
        }
        let holder = tree.parent(function_type);
        match tree.kind(holder) {
            Kind::Node(Node::FuncDecl | Node::FuncLit) => Some(Callable { callable: holder }),
            Kind::Node(Node::Field)
                if self.listing(tree, tree.parent(holder)) == Some(Listing::Methods) =>
            {
                Some(Callable { callable: holder })
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
        }
    }

    fn parameters<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &'a WalkWords<'_, impl ryo_language::Instruments>,
        field: Position,
    ) -> impl Iterator<Item = SignatureParam> + 'a {
        let list = tree.parent(field);
        let listed = self.listing(tree, list).zip(self.callable(tree, list));
        let declared = named(tree, field);
        let declared_len = usize::from(declared);
        let rows = match listed.map(|(listing, _)| listing) {
            Some(Listing::Results) => declared,
            Some(Listing::Receiver | Listing::Parameters) if declared_len > 0 => declared,
            Some(Listing::Receiver | Listing::Parameters) => {
                Count::from(usize::from(held(tree, field)).min(1))
            }
            Some(Listing::Members | Listing::Methods | Listing::TypeParameters) | None => {
                Count::from(0_usize)
            }
        };
        let before = tree
            .nodes(list)
            .take_while(|each| *each != field)
            .fold(Count::from(0_usize), |total, each| {
                Count::from(usize::from(total) + usize::from(width(tree, each)))
            });
        let variadic = tree.child(field, Kind::Node(Node::Ellipsis)).is_some()
            || tree
                .nodes(field)
                .any(|each| tree.kind(each) == Kind::Node(Node::Ellipsis));
        (0..usize::from(rows)).filter_map(move |offset| {
            let (listing, callable) = listed?;
            let (kind, word) = match listing {
                Listing::Receiver => (ParameterKind::Receiver, RECEIVER),
                Listing::Results => (ParameterKind::Result, RESULT),
                Listing::Parameters if variadic => (ParameterKind::VariadicPositional, VARIADIC),
                Listing::Parameters => (ParameterKind::Positional, PARAMETER),
                Listing::Members | Listing::Methods | Listing::TypeParameters => return None,
            };
            let (element, name) = if declared_len == 0 {
                (
                    tree.nodes(field).next()?,
                    self.parameter_names.unknown(Unresolved::Unnamed),
                )
            } else {
                let element = tree.nodes(field).nth(offset)?;
                (element, tree.first_token_text(symbols, element)?)
            };
            Some(SignatureParam {
                kind,
                word,
                named: element,
                name,
                ordinal: place(before, Count::from(offset)),
                callable: callable.callable,
            })
        })
    }

    fn function_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::FunctionRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SignatureWriter.function_rows)
            )));
        for &at in tree
            .table
            .ids_of_kind(kind_bits(Kind::Node(Node::FuncDecl)))
        {
            let Some(identifier) = self.signature(tree, at).name else {
                continue;
            };
            let Some(name) = self.parameter_names.name_of(tree, words, identifier) else {
                continue;
            };
            rows.write(ryo_language::FunctionRow {
                id: self.cells.node_id(tree.file, at),
                name,
                file: tree.file,
                span: tree.span_of(at),
            });
        }
        self.instruments.leave(start, &[]);
    }
    fn parameter_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ParameterRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SignatureWriter.parameter_rows)
            )));
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Node(Node::Field))) {
            for parameter in self.parameters(tree, words, at) {
                let refinement = words.word(NameText::from(parameter.word.0));
                rows.write(ryo_language::ParameterRow {
                    id: self.cells.node_id(tree.file, parameter.named),
                    kind: parameter.kind,
                    refinement,
                    name: parameter.name,
                    ordinal: parameter.ordinal,
                    owner: self.cells.node_id(tree.file, parameter.callable),
                    file: tree.file,
                    span: tree.span_of(parameter.named),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}
