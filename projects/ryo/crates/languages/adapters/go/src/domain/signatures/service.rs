//! Implementation of `SignaturesServicePort`.

use super::interface::SignaturesServicePort;
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::go_names::types::Unresolved;
use crate::domain::nodes::types::Node;
use crate::domain::signature_lookup::constants::{PARAMETER, RECEIVER, RESULT, VARIADIC};
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use crate::domain::signature_lookup::types::Callable;
use crate::domain::signature_lookup::types::{Listing, SignatureParam};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::ChildNodes;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Leaf;
use crate::domain::syntax::types::Text;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::FunctionRow;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::ParameterKind;
use ryo_language::ParameterRow;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::SignedCellCount;
/// How many nodes a field holds: all its names, and then their type.
fn held(tree: &WalkedTree<'_>, field: Position) -> Count {
    Count::from(ChildNodes::from((tree.table, field)).count())
}

/// How many names a field declares: all its nodes but the last, unless it has only one, which is a type.
fn named(tree: &WalkedTree<'_>, field: Position) -> Count {
    Count::from(usize::from(held(tree, field)).saturating_sub(1))
}

/// How many places a field takes in its list: one for each name, one for a field with none.
fn width(tree: &WalkedTree<'_>, field: Position) -> Count {
    Count::from(usize::from(named(tree, field)).max(1))
}

/// The place of the parameter `offset` places after the first of a field that starts `before` places into its list.
fn place(before: Count, offset: Count) -> Integer {
    Integer::from(SignedCellCount::from_index(usize::from(before) + usize::from(offset)).0)
}

/// Project rows using the worker's signatures lookup.
#[derive(Clone)]
pub(super) struct SignaturesService<I, R, N> {
    /// Recorder for delivery through the last row.
    instruments: I,
    /// Syntax lookup.
    signatures: R,
    /// Name resolution.
    names: N,
}
impl<I: Instruments, R: SignatureLookupServicePort, N: GoNamesServicePort>
    SignaturesService<I, R, N>
{
    /// Bind once per worker.
    pub(super) const fn new(instruments: I, signatures: R, names: N) -> Self {
        Self {
            instruments,
            signatures,
            names,
        }
    }
    /// Read the parameters for this declaration.
    fn parameters<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        symbols: &'a WalkWords<'_>,
        field: Position,
    ) -> impl Iterator<Item = SignatureParam> + 'a {
        let list = Element::from((tree.table, field)).parent;
        let listed =
            Option::<Listing>::from(self.signatures.listing(tree, list)).zip(
                Option::<Callable>::from(self.signatures.callable(tree, list)),
            );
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
        let before = ChildNodes::from((tree.table, list))
            .take_while(|each| *each != field)
            .fold(Count::from(0_usize), |total, each| {
                Count::from(usize::from(total) + usize::from(width(tree, each)))
            });
        let variadic = Element::from((tree.table, field))
            .children
            .iter()
            .copied()
            .find(|each| Kind::from((tree.table, *each)) == Kind::Node(Node::Ellipsis))
            .is_some()
            || ChildNodes::from((tree.table, field))
                .any(|each| Kind::from((tree.table, each)) == Kind::Node(Node::Ellipsis));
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
                    ChildNodes::from((tree.table, field)).next()?,
                    self.names.unknown(Unresolved::Unnamed),
                )
            } else {
                let element = ChildNodes::from((tree.table, field)).nth(offset)?;
                (
                    element,
                    self.names.named(
                        symbols,
                        Element::from((tree.table, element))
                            .children
                            .iter()
                            .copied()
                            .find(|each| Leaf::from((tree.table, *each)) == Leaf::Token)
                            .map(|each| {
                                NameText::from(Text::from((tree.table, tree.source, each)).0)
                            })?,
                    ),
                )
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
}

impl<I: Instruments, R: SignatureLookupServicePort, N: GoNamesServicePort> SignaturesServicePort
    for SignaturesService<I, R, N>
{
    fn function_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = FunctionRow> + 'a {
        let measurement = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SignatureWriter.function_rows)
        )));
        tree.table[syntax_types::kind_bits(Kind::Node(Node::FuncDecl))]
            .iter()
            .filter_map(move |&at| {
                let _span = &measurement;
                let identifier = self.signatures.signature(tree, at).name?;
                let name = Option::from(self.names.name_of(tree, words, identifier))?;
                Some(FunctionRow {
                    id: self.names.node(tree, at),
                    name,
                    file: tree.file,
                    span: Element::from((tree.table, at)).span,
                })
            })
    }
    fn parameter_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = ParameterRow> + 'a {
        let measurement = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SignatureWriter.parameter_rows)
        )));
        tree.table[syntax_types::kind_bits(Kind::Node(Node::Field))]
            .iter()
            .flat_map(move |&at| self.parameters(tree, words, at))
            .map(move |parameter| {
                let _span = &measurement;
                let refinement = self.names.named(words, NameText::from(parameter.word.0));
                ParameterRow {
                    id: self.names.node(tree, parameter.named),
                    kind: parameter.kind,
                    refinement,
                    name: parameter.name,
                    ordinal: parameter.ordinal,
                    owner: self.names.node(tree, parameter.callable),
                    file: tree.file,
                    span: Element::from((tree.table, parameter.named)).span,
                }
            })
    }
}
