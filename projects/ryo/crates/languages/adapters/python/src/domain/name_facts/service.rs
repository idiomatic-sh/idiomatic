//! The `name_facts` service: free functions over the names the parser's nodes write. The dotted name of an expression, what an import binds and names, what a decorator and a class base name, the name an argument hands on, and
//! how a parameter takes its argument.
use super::interface::{CallArgumentServicePort, NameFactsServicePort, NameSyntaxServicePort};
use super::types::{
    ClassBaseOutcome, Decoration, DecorationMatch, ImportedName, ImportedNameMatch,
    NameFactsInputs, ParameterPlace, ParameterPlaceMatch, PassedName, Refinement,
};
use crate::domain::model::types::TextBuffer;
use crate::domain::model_lexical::types::FoundNode;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::name_facts::constants::{
    KEYWORD_ONLY, POSITIONAL_ONLY, POSITIONAL_OR_KEYWORD, VAR_KEYWORD, VAR_POSITIONAL,
};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{NodePosition, Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::EVERYTHING;
use crate::domain::syntax::types::Kind;
use crate::domain::unresolved_names::constants::DOT;
use crate::domain::unresolved_names::types::{Dottedness, Unresolved};
use ruff_python_ast::{AnyNodeRef, ArgOrKeyword, Expr, Parameter};
use ruff_text_size::Ranged as _;
use ryo_language::CallArgument;
use ryo_language::CallArgumentRow;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::ParameterKind;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort as Rows;
use ryo_language::SignedCellCount;
use ryo_language::Symbol;

/// The place of a parameter that takes its argument one way.
const fn place(
    kind: ParameterKind,
    word: Refinement,
    ordinal: Integer,
    callable: Position,
) -> ParameterPlace {
    ParameterPlace {
        kind,
        word,
        ordinal,
        callable,
    }
}

impl<I, Source, O> NameSyntaxServicePort for NameFactsService<I, Source, O> {
    fn dotted(&self, expression: &Expr, dotted_name: &mut TextBuffer) -> Dottedness {
        if let Expr::Name(name) = expression {
            dotted_name.0.push_str(name.id.as_str());
            Dottedness::Dotted
        } else if let Expr::Attribute(attribute) = expression {
            if self.dotted(&attribute.value, dotted_name) == Dottedness::Other {
                return Dottedness::Other;
            }
            dotted_name.0.push_str(DOT);
            dotted_name.0.push_str(attribute.attr.as_str());
            Dottedness::Dotted
        } else {
            Dottedness::Other
        }
    }

    fn base(&self, expression: &Expr, dotted_name: &mut TextBuffer) -> ClassBaseOutcome {
        dotted_name.0.clear();
        let named = if matches!(expression, Expr::Starred(_)) {
            return ClassBaseOutcome::Unresolved(Unresolved::StarBase);
        } else if let Expr::Subscript(subscript) = expression {
            if matches!(&*subscript.slice, Expr::NumberLiteral(_)) {
                Dottedness::Other
            } else {
                self.dotted(&subscript.value, dotted_name)
            }
        } else {
            self.dotted(expression, dotted_name)
        };
        match named {
            Dottedness::Dotted => ClassBaseOutcome::Resolved,
            Dottedness::Other => {
                dotted_name.0.clear();
                ClassBaseOutcome::Unresolved(Unresolved::DynamicBase)
            }
        }
    }

    fn passed<'a>(&self, argument: &'a Expr) -> PassedName<'a> {
        let mut current = argument;
        while let Expr::Starred(starred) = current {
            current = &starred.value;
        }
        if let Expr::Name(name) = current {
            PassedName::Named(NameText::from(name.id.as_str()))
        } else {
            PassedName::NotSimpleName
        }
    }
}

/// Projects name facts with the worker's node reader and instruments.
#[derive(Debug)]
pub(super) struct NameFactsService<I, Source, O = ()> {
    /// Selected inputs or a borrow of the worker owning them.
    arguments: Source,
    /// Worker-selected recorder.
    instruments: I,
    /// Bound row destination for the requested projection.
    rows: O,
}

impl<Voc: NameBatchServicePort, I: Instruments, G> NameFactsService<I, NameFactsInputs<G, Voc>> {
    /// Bind the projection at worker construction.
    pub(super) const fn new(spelling: Voc, nodes: G, instruments: I) -> Self {
        Self {
            arguments: NameFactsInputs { spelling, nodes },
            instruments,
            rows: (),
        }
    }
}

impl<Voc: NameBatchServicePort, I: Instruments, G: NodeServicePort> NameFactsServicePort
    for NameFactsService<I, NameFactsInputs<G, Voc>>
{
    fn imported<'b>(
        &self,
        file: &SyntaxFile<'_>,
        id: Position,
        names: &'b mut TextBuffer,
    ) -> ImportedNameMatch<'b> {
        let FoundNode::Present(AnyNodeRef::Alias(alias)) = self.arguments.nodes.node_at(file, id)
        else {
            return ImportedNameMatch::NotImportAlias;
        };
        let from = match self
            .arguments
            .nodes
            .node_at(file, Element::from((file.table, id)).parent)
        {
            FoundNode::Present(AnyNodeRef::StmtImportFrom(statement)) => Some(statement),
            FoundNode::Present(_) | FoundNode::Absent => None,
        };
        let wildcard = alias.name.as_str() == EVERYTHING;
        names.0.clear();
        if wildcard {
            // `*` binds whatever the module exports: no name is written.
        } else if let Some(asname) = &alias.asname {
            names.0.push_str(asname.as_str());
        } else if from.is_some() {
            names.0.push_str(alias.name.as_str());
        } else {
            names
                .0
                .push_str(alias.name.as_str().split('.').next().unwrap_or_default());
        }
        let split = names.0.len();
        if let Some(statement) = from {
            for _ in 0..statement.level {
                names.0.push_str(DOT);
            }
            if let Some(module) = &statement.module {
                names.0.push_str(module.as_str());
                if !wildcard {
                    names.0.push_str(DOT);
                }
            }
        }
        if !wildcard {
            names.0.push_str(alias.name.as_str());
        }
        let Some((binding, target)) = names.0.split_at_checked(split) else {
            return ImportedNameMatch::NotImportAlias;
        };
        ImportedNameMatch::Imported(ImportedName {
            binding: (!wildcard).then_some(NameText::from(binding)),
            target: NameText::from(target),
        })
    }

    fn decoration<'b>(
        &self,
        file: &SyntaxFile<'_>,
        id: Position,
        names: &'b mut TextBuffer,
    ) -> DecorationMatch<'b> {
        let FoundNode::Present(AnyNodeRef::Decorator(decorator)) =
            self.arguments.nodes.node_at(file, id)
        else {
            return DecorationMatch::NotDecorator;
        };
        names.0.clear();
        let called = if let Expr::Call(call) = &decorator.expression {
            Some(call)
        } else {
            None
        };
        let target = called.map_or(&decorator.expression, |call| call.func.as_ref());
        let known = self.dotted(target, names) == Dottedness::Dotted;
        if !known {
            names.0.clear();
        }
        let split = names.0.len();
        if let Some(call) = called {
            // The argument list spans its parentheses: the arguments are what is between them.
            let open = Offset::from(call.arguments.start().to_u32().saturating_add(1));
            let close = Offset::from(call.arguments.end().to_u32().saturating_sub(1));
            if close >= open {
                names.0.push_str(<&str>::from(
                    self.arguments.nodes.text_between(file, open, close),
                ));
            }
        }
        let Some((name, arguments)) = names.0.split_at_checked(split) else {
            return DecorationMatch::NotDecorator;
        };
        DecorationMatch::Decorated(Decoration {
            target: known.then_some(NameText::from(name)),
            arguments: NameText::from(arguments),
        })
    }

    fn parameter_place(&self, file: &SyntaxFile<'_>, id: Position) -> ParameterPlaceMatch {
        let mut holder = Element::from((file.table, id)).parent;
        if matches!(
            self.arguments.nodes.node_at(file, holder),
            FoundNode::Present(AnyNodeRef::ParameterWithDefault(_))
        ) {
            holder = Element::from((file.table, holder)).parent;
        }
        let FoundNode::Present(AnyNodeRef::Parameters(parameters)) =
            self.arguments.nodes.node_at(file, holder)
        else {
            return ParameterPlaceMatch::NotParameter;
        };
        let callable = Element::from((file.table, holder)).parent;
        let is = |parameter: &Parameter| {
            self.arguments.nodes.id_of(parameter) == NodePosition::Present(id)
        };
        let mut ordinal = 0_i64;
        for each in &parameters.posonlyargs {
            if is(&each.parameter) {
                return ParameterPlaceMatch::Placed(place(
                    ParameterKind::Positional,
                    Refinement(POSITIONAL_ONLY),
                    Integer::from(ordinal),
                    callable,
                ));
            }
            ordinal += 1;
        }
        for each in &parameters.args {
            if is(&each.parameter) {
                let kind = ParameterKind::PositionalOrKeyword;
                return ParameterPlaceMatch::Placed(place(
                    kind,
                    Refinement(POSITIONAL_OR_KEYWORD),
                    Integer::from(ordinal),
                    callable,
                ));
            }
            ordinal += 1;
        }
        if let Some(each) = &parameters.vararg {
            if is(each) {
                let kind = ParameterKind::VariadicPositional;
                return ParameterPlaceMatch::Placed(place(
                    kind,
                    Refinement(VAR_POSITIONAL),
                    Integer::from(ordinal),
                    callable,
                ));
            }
            ordinal += 1;
        }
        for each in &parameters.kwonlyargs {
            if is(&each.parameter) {
                return ParameterPlaceMatch::Placed(place(
                    ParameterKind::KeywordOnly,
                    Refinement(KEYWORD_ONLY),
                    Integer::from(ordinal),
                    callable,
                ));
            }
            ordinal += 1;
        }
        ParameterPlaceMatch::from(
            parameters
                .kwarg
                .as_deref()
                .filter(|each| is(each))
                .map(|_| {
                    place(
                        ParameterKind::VariadicKeyword,
                        Refinement(VAR_KEYWORD),
                        Integer::from(ordinal),
                        callable,
                    )
                }),
        )
    }

    fn decorator_ordinal(&self, file: &SyntaxFile<'_>, id: Position) -> Integer {
        let decorators = match self
            .arguments
            .nodes
            .node_at(file, Element::from((file.table, id)).parent)
        {
            FoundNode::Present(AnyNodeRef::StmtFunctionDef(function)) => {
                function.decorator_list.as_slice()
            }
            FoundNode::Present(AnyNodeRef::StmtClassDef(class)) => class.decorator_list.as_slice(),
            FoundNode::Present(_) | FoundNode::Absent => &[],
        };
        let ordinal = decorators
            .iter()
            .position(|each| self.arguments.nodes.id_of(each) == NodePosition::Present(id))
            .unwrap_or(0);
        Integer::from(SignedCellCount::from_index(ordinal).0)
    }

    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Arguments<'a, O: Rows<CallArgumentRow> + 'a>
        = NameFactsService<&'a I, &'a Self, &'a mut O>
    where
        Self: 'a;
}
impl<'a, I: Instruments, Worker: NameFactsServicePort<Recorder = I>, O>
    From<(&'a Worker, &'a mut O)> for NameFactsService<&'a I, &'a Worker, &'a mut O>
{
    fn from((worker, rows): (&'a Worker, &'a mut O)) -> Self {
        Self {
            arguments: worker,
            instruments: worker.instruments(),
            rows,
        }
    }
}

impl<I: Instruments, G: NodeServicePort, V: NameBatchServicePort, O: Rows<CallArgumentRow>>
    CallArgumentServicePort
    for NameFactsService<&I, &NameFactsService<I, NameFactsInputs<G, V>>, &mut O>
{
    fn call_argument_rows(&mut self, syntax: &SyntaxFile<'_>, words: &mut Dictionary) {
        /// One row of the relation.
        type Row = <CallArgument as RelationsItem>::Row;
        let worker = self.arguments;
        let inputs = &worker.arguments;
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(CallArgumentWriter.call_argument_rows)
        )));
        for Numbered { id, node } in inputs
            .nodes
            .semantic_nodes_of_kind(syntax, Kind::Node(Node::Call))
        {
            let AnyNodeRef::ExprCall(call) = node else {
                continue;
            };
            for (position, argument) in call.arguments.iter_source_order().enumerate() {
                let expression = match argument {
                    ArgOrKeyword::Arg(expression) => expression,
                    ArgOrKeyword::Keyword(keyword) => &keyword.value,
                };
                let NodePosition::Present(place) = inputs.nodes.id_of(expression) else {
                    continue;
                };
                let at = inputs.nodes.table_id(syntax.tree.segments, place);
                self.rows.write(Row {
                    call: inputs.nodes.node_cell(syntax, id),
                    position: Integer::from(SignedCellCount::from_index(position).0),
                    expression: inputs.nodes.node_cell(syntax, at),
                    passes: match self.passed(expression) {
                        PassedName::Named(name) => inputs.spelling.word(words, name),
                        PassedName::NotSimpleName => Symbol::NO_SYMBOL,
                    },
                    file: syntax.file,
                    span: inputs.nodes.span_at(syntax, at),
                });
            }
        }

        self.instruments.leave(mark, &[]);
    }
}
