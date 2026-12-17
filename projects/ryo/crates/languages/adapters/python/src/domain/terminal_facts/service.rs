//! The `terminal_facts` service: a fold over the parser's own statements. How a function's body ends is a fold of how
//! each of its statements ends; a statement's ending is read from its own clauses, and a function or a class defined inside
//! ends nothing of the body around it, so each statement of a file is read once.
use super::interface::{
    StatementFlowServicePort, TerminalFactsServicePort, TerminalRowsServicePort,
};
use super::types::TerminalFactsInputs;
use super::types::{AlternativeCoverage, Ending};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::terminal_flow::constants::{
    CONDITIONAL_RETURN, IMPLICIT, RAISE, RETURN_OR_RAISE,
};
use crate::domain::terminal_flow::interface::TerminalFlowServicePort;

use crate::domain::terminal_flow::types::{Breaks, TerminalOutcome, WildcardPattern};
use ruff_python_ast::{AnyNodeRef, ExceptHandler, Pattern, Stmt, StmtFunctionDef, StmtTry};
use ryo_language::Dictionary;
use ryo_language::FunctionTerminalRow;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::RowsServicePort as Rows;

/// Whether a pattern takes every subject: a capture, a wildcard, or alternatives that each do.
fn takes_all(pattern: &Pattern) -> WildcardPattern {
    WildcardPattern(if let Pattern::MatchAs(named) = pattern {
        named
            .pattern
            .as_deref()
            .is_none_or(|inner| takes_all(inner).0)
    } else if let Pattern::MatchOr(either) = pattern {
        !either.patterns.is_empty() && either.patterns.iter().all(|each| takes_all(each).0)
    } else {
        false
    })
}

/// Whether the body of a loop always leaves it by a `break` of its own, before any `return` or `raise`.
fn always_breaks(statements: &[Stmt]) -> Breaks {
    Breaks(
        statements
            .iter()
            .find(|statement| {
                matches!(statement, Stmt::Break(_) | Stmt::Return(_) | Stmt::Raise(_))
            })
            .is_some_and(|first| matches!(first, Stmt::Break(_))),
    )
}

/// The `terminal_facts` concept's implementation.
#[derive(Debug)]
pub(super) struct TerminalFactsService<I, Source, O = ()> {
    /// Selected inputs or a borrow of the worker owning them.
    statements: Source,
    /// Worker-selected recorder.
    instruments: I,
    /// Bound row destination for the requested projection.
    rows: O,
}
impl<Voc: NameBatchServicePort, I: Instruments, G: NodeServicePort, T: TerminalFlowServicePort>
    TerminalFactsService<I, TerminalFactsInputs<G, Voc, T>>
{
    /// Bind one writer to the linked provider.
    #[must_use = "returns the bound writer"]
    pub(super) const fn new(spelling: Voc, nodes: G, flow: T, instruments: I) -> Self {
        Self {
            statements: TerminalFactsInputs {
                spelling,
                nodes,
                flow,
            },
            instruments,
            rows: (),
        }
    }
}

impl<Voc: NameBatchServicePort, I: Instruments, G: NodeServicePort, T: TerminalFlowServicePort>
    TerminalFactsServicePort for TerminalFactsService<I, TerminalFactsInputs<G, Voc, T>>
{
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Output<'a, O: Rows<FunctionTerminalRow> + 'a>
        = TerminalFactsService<&'a I, &'a Self, &'a mut O>
    where
        Self: 'a;
    fn outcome(&self, function: &StmtFunctionDef) -> NameText<'static> {
        NameText::from(match self.run_ending(&function.body).terminal {
            TerminalOutcome::None | TerminalOutcome::Implicit => IMPLICIT,
            TerminalOutcome::Raise => RAISE,
            TerminalOutcome::Return | TerminalOutcome::RaiseOrReturn => RETURN_OR_RAISE,
            TerminalOutcome::ConditionalReturn => CONDITIONAL_RETURN,
        })
    }
}
impl<'a, I: Instruments, Worker: TerminalFactsServicePort<Recorder = I>, O>
    From<(&'a Worker, &'a mut O)> for TerminalFactsService<&'a I, &'a Worker, &'a mut O>
{
    fn from((worker, rows): (&'a Worker, &'a mut O)) -> Self {
        Self {
            statements: worker,
            instruments: worker.instruments(),
            rows,
        }
    }
}

impl<
    I: Instruments,
    G: NodeServicePort,
    V: NameBatchServicePort,
    T: TerminalFlowServicePort,
    O: Rows<FunctionTerminalRow>,
> TerminalRowsServicePort
    for TerminalFactsService<&I, &TerminalFactsService<I, TerminalFactsInputs<G, V, T>>, &mut O>
{
    fn rows(&mut self, file: &SyntaxFile<'_>, words: &mut Dictionary, memo: &mut FixedWords) {
        let worker = self.statements;
        let inputs = &worker.statements;
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(TerminalFactsService.rows)
        )));
        for kind in [Node::FunctionDef, Node::AsyncFunctionDef] {
            for Numbered { id, node } in inputs.nodes.nodes_of_kind(file, Kind::Node(kind)) {
                let AnyNodeRef::StmtFunctionDef(function) = node else {
                    continue;
                };
                self.rows.write(FunctionTerminalRow {
                    id: inputs.nodes.node_cell(file, id),
                    outcome: inputs
                        .spelling
                        .fixed_word(words, memo, worker.outcome(function)),
                    file: file.file,
                    span: inputs.nodes.span_at(file, id),
                });
            }
        }
        self.instruments.leave(mark, &[]);
    }
}

impl<I, G, V, T: TerminalFlowServicePort> StatementFlowServicePort
    for TerminalFactsService<I, TerminalFactsInputs<G, V, T>>
{
    /// How a run of statements ends: the sequence of its statements' outcomes, implicit when none ends it, and whether a `break`
    /// leaves the loop around it before a `return` or a `raise` stands in its way.
    fn run_ending(&self, statements: &[Stmt]) -> Ending {
        let mut terminal = TerminalOutcome::None;
        let mut breaks = Breaks(false);
        let mut returned_or_raised = false;
        for statement in statements {
            let each = self.ending(statement);
            terminal = self.statements.flow.and_then(terminal, each.terminal);
            // A later return or raise cannot cancel a break that was already reachable.
            returned_or_raised |= matches!(statement, Stmt::Return(_) | Stmt::Raise(_));
            breaks.0 |= !returned_or_raised && each.breaks.0;
        }
        Ending {
            terminal: if terminal == TerminalOutcome::None {
                TerminalOutcome::Implicit
            } else {
                terminal
            },
            breaks,
        }
    }

    /// What alternatives end as: their joined outcome when one of them always runs, a conditional return when one of them returns,
    /// nothing otherwise.
    fn settled(&self, coverage: AlternativeCoverage, joined: TerminalOutcome) -> TerminalOutcome {
        if coverage == AlternativeCoverage::Exhaustive {
            joined
        } else if self.statements.flow.has_return(joined).0 {
            TerminalOutcome::ConditionalReturn
        } else {
            TerminalOutcome::None
        }
    }

    /// How a `try` statement ends.
    fn try_ending(&self, statement: &StmtTry) -> Ending {
        let body = self.run_ending(&statement.body);
        let mut handlers = TerminalOutcome::None;
        let mut breaks = body.breaks.0;
        for ExceptHandler::ExceptHandler(handler) in &statement.handlers {
            let each = self.run_ending(&handler.body);
            handlers = self.statements.flow.branch(handlers, each.terminal);
            breaks |= each.breaks.0;
        }
        let orelse = self.run_ending(&statement.orelse);
        let finally = self.run_ending(&statement.finalbody);
        let mut terminal = TerminalOutcome::None;
        if self.statements.flow.has_return(body.terminal).0 {
            terminal = self
                .statements
                .flow
                .and_then(terminal, TerminalOutcome::ConditionalReturn);
        }
        terminal = self.statements.flow.and_then(terminal, finally.terminal);
        if statement.orelse.is_empty() {
            if self.statements.flow.has_return(handlers).0 {
                terminal = self
                    .statements
                    .flow
                    .and_then(terminal, TerminalOutcome::ConditionalReturn);
            }
        } else {
            terminal = self.statements.flow.and_then(
                terminal,
                self.statements.flow.branch(handlers, orelse.terminal),
            );
        }
        Ending {
            terminal,
            breaks: Breaks(breaks || orelse.breaks.0 || finally.breaks.0),
        }
    }

    /// How a loop with this body and this `else` ends.
    fn loop_ending(&self, body: &[Stmt], orelse: &[Stmt]) -> Ending {
        if always_breaks(body).0 {
            return Ending::default();
        }
        let inside = self.run_ending(body);
        let after = self.run_ending(orelse);
        let terminal = if inside.breaks.0 {
            inside.terminal
        } else {
            self.statements
                .flow
                .and_then(inside.terminal, after.terminal)
        };
        Ending {
            terminal,
            breaks: Breaks(!self.statements.flow.has_return(inside.terminal).0 && after.breaks.0),
        }
    }

    /// How one statement ends. A definition ends nothing of the body it stands in.
    fn ending(&self, statement: &Stmt) -> Ending {
        match statement {
            Stmt::Break(_) => Ending {
                terminal: TerminalOutcome::None,
                breaks: Breaks(true),
            },
            Stmt::Return(_) => Ending {
                terminal: TerminalOutcome::RaiseOrReturn,
                breaks: Breaks(false),
            },
            Stmt::Raise(_) => Ending {
                terminal: TerminalOutcome::Raise,
                breaks: Breaks(false),
            },
            Stmt::If(conditional) => {
                let first = self.run_ending(&conditional.body);
                let (mut joined, mut breaks) = (first.terminal, first.breaks.0);
                let mut coverage = AlternativeCoverage::Partial;
                for clause in &conditional.elif_else_clauses {
                    let each = self.run_ending(&clause.body);
                    if clause.test.is_none() {
                        coverage = AlternativeCoverage::Exhaustive;
                    }
                    joined = self.statements.flow.branch(joined, each.terminal);
                    breaks |= each.breaks.0;
                }
                Ending {
                    terminal: self.settled(coverage, joined),
                    breaks: Breaks(breaks),
                }
            }
            Stmt::Match(matching) => {
                let (mut joined, mut breaks) = (TerminalOutcome::None, false);
                let mut coverage = AlternativeCoverage::Partial;
                for case in &matching.cases {
                    let each = self.run_ending(&case.body);
                    joined = self.statements.flow.branch(joined, each.terminal);
                    if case.guard.is_none() && takes_all(&case.pattern).0 {
                        coverage = AlternativeCoverage::Exhaustive;
                    }
                    breaks |= each.breaks.0;
                }
                Ending {
                    terminal: self.settled(coverage, joined),
                    breaks: Breaks(breaks),
                }
            }
            Stmt::For(looping) => self.loop_ending(&looping.body, &looping.orelse),
            Stmt::While(looping) => self.loop_ending(&looping.body, &looping.orelse),
            Stmt::With(with) => self.run_ending(&with.body),
            Stmt::Try(attempt) => self.try_ending(attempt),
            Stmt::FunctionDef(_)
            | Stmt::ClassDef(_)
            | Stmt::Delete(_)
            | Stmt::TypeAlias(_)
            | Stmt::Assign(_)
            | Stmt::AugAssign(_)
            | Stmt::AnnAssign(_)
            | Stmt::Assert(_)
            | Stmt::Import(_)
            | Stmt::ImportFrom(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Expr(_)
            | Stmt::Pass(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => Ending::default(),
        }
    }
}
