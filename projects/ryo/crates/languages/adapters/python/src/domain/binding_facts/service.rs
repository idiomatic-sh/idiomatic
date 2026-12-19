//! Write binding relations from the semantic model. Each writes every row of its relation; the per-file view is whatever implements `SemanticsAccess`.
//!
//! The rows are facts of the language: every event, every read with every definition that can reach it, every namespace
//! its name is looked up in and, for `binding-resolution`, the event in effect in each of those namespaces when the file's
//! schedule runs in order.
use super::interface::BindingFactsServicePort;
use super::interface::BindingProjectionServicePort;
use super::types::BindingFactsInputs;

use crate::domain::binding_facts::constants as vocabulary;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::lookup_path::interface::{
    LookupPathServicePort, ScopeProjectionServicePort as _, ScopeStepsServicePort as _,
};
use crate::domain::model_flow::types::{
    FlowContext, FlowEvent, FlowEventKind, FlowModel, FlowRead, FlowShadow, FlowState, FlowUse,
    LazyRead, OrderedResolutionRow, ScheduleOrder, ShadowForm, UseForm,
};
use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_lexical::types::{NamespaceKey, NodeClass};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FactWords;
use crate::domain::model_reaching::types::FlowReadState;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::model_view::types::{ModelPart, ModelRead};
use crate::domain::qualification::constants::NOT_APPLICABLE;
use ryo_language::BindingEventRow;
use ryo_language::BindingReadRow;
use ryo_language::BindingResolutionRow;
use ryo_language::BindingShadowRow;
use ryo_language::BindingUseRow;
use ryo_language::Count;
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::LookupScopeRow;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::author::types::SyntaxCompleteness;
use std::sync::Arc;

/// Worker-bound binding facts.
pub(super) struct BindingFactsService<I, Source, File = (), Out = ()> {
    /// Selected worker policies or the worker borrowed for a single read.
    bindings: Source,
    /// File selected by the current request.
    file: File,
    /// Output of the projected relation.
    rows: Out,
    /// Recorder selected by the provider.
    instruments: I,
}

impl<
    Voc: NameBatchServicePort,
    I: Instruments,
    M: ModelViewServicePort,
    L: ModelLexicalServicePort,
    P: LexicalFactsServicePort,
    T: LookupPathServicePort,
> BindingFactsService<I, BindingFactsInputs<M, L, P, T, Voc>>
{
    /// Bind the selected collaborators and recorder for this worker.
    pub(super) const fn new(
        view: Arc<M>,
        spelling: Voc,
        lexical: L,
        facts: Arc<P>,
        lookup: Arc<T>,
        instruments: I,
    ) -> Self {
        Self {
            instruments,
            bindings: BindingFactsInputs {
                view,
                spelling,
                lexical,
                facts,
                lookup,
            },
            file: (),
            rows: (),
        }
    }

    /// The row of one event.
    fn event_row(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        known: &mut FactWords,
        event: &FlowEvent,
    ) -> BindingEventRow {
        BindingEventRow {
            occurrence: self.bindings.facts.node(read, event.at),
            name: self.bindings.spelling.name_word(
                &read.model.names,
                words,
                &mut known.names,
                event.name,
            ),
            scope: self.bindings.facts.node(read, event.scope),
            phase: self.bindings.facts.node(read, event.phase),
            kind: self.bindings.spelling.fixed_word(
                words,
                &mut known.fixed,
                self.event_word(event.kind),
            ),
            ordinal: event.ordinal,
            file: read.file,
            span: self.bindings.facts.span_at(read, event.at),
            lexical: self.bindings.facts.node(read, event.lexical),
        }
    }

    /// The row of one definition that can reach a read.
    fn use_row(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        known: &mut FactWords,
        each: &FlowUse,
    ) -> BindingUseRow {
        let certainty = match each.form {
            UseForm::Unique => vocabulary::UNIQUE,
            UseForm::Alternative => vocabulary::ALTERNATIVE,
        };
        BindingUseRow {
            reference: self.bindings.facts.node(read, each.at),
            binding: self.bindings.facts.node(read, each.binding),
            scope: self.bindings.facts.node(read, each.scope),
            phase: self.bindings.facts.node(read, each.phase),
            context: self.bindings.spelling.fixed_word(
                words,
                &mut known.fixed,
                self.bindings.lookup.context_word(each.context),
            ),
            certainty: self.bindings.spelling.fixed_word(
                words,
                &mut known.fixed,
                NameText::from(certainty),
            ),
            file: read.file,
            span: self.bindings.facts.span_at(read, each.at),
        }
    }

    /// Whether a node is a type parameter.
    fn type_parameter(&self, read: ModelRead<'_>, at: Position) -> Flag {
        if matches!(
            self.bindings.lexical.entry(&read.model.lexical.class, at),
            NodeClass::TypeVar | NodeClass::TypeVarTuple | NodeClass::ParamSpec
        ) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether the read at `at` is in a type parameter's bound or default: evaluated after the whole schedule (PEP 695).
    fn lazy_read(&self, read: ModelRead<'_>, at: Position) -> Flag {
        let mut child = at;
        while child != MODULE {
            let above = self.bindings.lexical.parent_of(read.tree, child);
            if above == child {
                return Flag::Lowered;
            }
            if self.type_parameter(read, above) == Flag::Raised {
                return Flag::Raised;
            }
            child = above;
        }
        Flag::Lowered
    }

    /// Pushes the rows of one read or deletion: for each namespace on its lookup path that holds an event of its name, the latest
    /// one of the schedule so far; a type parameter of the name is its own row.
    fn resolution_rows_of(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        known: &mut FactWords,
        order: &mut ScheduleOrder,
        ordinal: Integer,
        each: &FlowRead,
    ) {
        let reference = self.bindings.facts.node(read, each.at);
        let context = self.bindings.spelling.fixed_word(
            words,
            &mut known.fixed,
            self.bindings.lookup.context_word(each.context),
        );
        let span = self.bindings.facts.span_at(read, each.at);
        let events = &read.model.flow.events;
        let ScheduleOrder { latest, rows, .. } = order;
        T::Steps::from((self.bindings.lookup.as_ref(), |scope, depth| {
            if self.type_parameter(read, scope) == Flag::Raised {
                let id = self.bindings.facts.node(read, scope);
                let kind = self.bindings.spelling.fixed_word(
                    words,
                    &mut known.fixed,
                    self.event_word(FlowEventKind::Bind),
                );
                rows.push(OrderedResolutionRow {
                    ordinal,
                    row: BindingResolutionRow {
                        reference,
                        event: id,
                        kind,
                        scope: id,
                        lexical: id,
                        depth,
                        ordinal: Integer::from(0_i64),
                        context,
                        file: read.file,
                        span,
                    },
                });
            } else if let Some(found) = latest
                .get(&NamespaceKey {
                    scope,
                    name: each.name,
                })
                .and_then(|at| events.get(usize::from(*at)))
            {
                let kind = self.bindings.spelling.fixed_word(
                    words,
                    &mut known.fixed,
                    self.event_word(found.kind),
                );
                rows.push(OrderedResolutionRow {
                    ordinal,
                    row: BindingResolutionRow {
                        reference,
                        event: self.bindings.facts.node(read, found.at),
                        kind,
                        scope: self.bindings.facts.node(read, scope),
                        lexical: self.bindings.facts.node(read, found.lexical),
                        depth,
                        ordinal: found.ordinal,
                        context,
                        file: read.file,
                        span,
                    },
                });
            } else {
                // The namespace holds no event of the name so far: no row.
            }
        }))
        .stepped(read, each);
    }

    /// Seeds `order.latest` with the earliest `global` / `nonlocal` declaration per lexical namespace.
    fn seed_declared_events(flow: &FlowModel, order: &mut ScheduleOrder) {
        for (at, event) in flow.events.iter().enumerate() {
            if matches!(event.kind, FlowEventKind::Global | FlowEventKind::Nonlocal)
                && event.lexical != event.scope
            {
                let _first = order
                    .latest
                    .entry(NamespaceKey {
                        scope: event.lexical,
                        name: event.name,
                    })
                    .or_insert(Count::from(at));
            }
        }
    }

    /// Preserve evaluation order while substituting the reaching bindings of deferred reads.
    fn order_resolutions(&self, read: ModelRead<'_>, words: &mut Dictionary) {
        let mut known = read.model.words.borrow_mut();
        let mut order = read.model.schedule_order.borrow_mut();
        order.latest.clear();
        order.lazy.clear();
        order.rows.clear();
        let flow = &read.model.flow;
        Self::seed_declared_events(flow, &mut order);
        let mut cursor = 0_usize;
        for (at, event) in flow.events.iter().enumerate() {
            let key = NamespaceKey {
                scope: event.scope,
                name: event.name,
            };
            match event.kind {
                FlowEventKind::Read | FlowEventKind::Delete => {
                    let mut found = None;
                    while let Some(candidate) = flow.reads.get(cursor) {
                        cursor = cursor.saturating_add(1);
                        if candidate.at == event.at {
                            found = Some(*candidate);
                            break;
                        }
                    }
                    let fallback = if event.kind == FlowEventKind::Delete {
                        FlowContext::Deletion
                    } else {
                        FlowContext::Value
                    };
                    let each = FlowRead {
                        at: event.at,
                        name: event.name,
                        scope: self
                            .bindings
                            .lexical
                            .scope_at(&read.model.lexical, event.at),
                        phase: event.phase,
                        context: found.map_or(fallback, |it| it.context),
                        state: found.map_or(FlowReadState::Uncertain, |it| it.state),
                    };
                    if event.kind == FlowEventKind::Read
                        && self.lazy_read(read, event.at) == Flag::Raised
                    {
                        order.lazy.push(LazyRead {
                            ordinal: Count::from(at),
                            read: each,
                        });
                    } else {
                        self.resolution_rows_of(
                            read,
                            words,
                            &mut known,
                            &mut order,
                            event.ordinal,
                            &each,
                        );
                    }
                    if event.kind == FlowEventKind::Delete {
                        let _previous = order.latest.insert(key, Count::from(at));
                    }
                }
                FlowEventKind::Bind | FlowEventKind::Annotation | FlowEventKind::Cleanup => {
                    let _previous = order.latest.insert(key, Count::from(at));
                }
                FlowEventKind::Global | FlowEventKind::Nonlocal => {
                    let _previous = order.latest.insert(key, Count::from(at));
                    if event.lexical != event.scope {
                        let _declaring = order.latest.insert(
                            NamespaceKey {
                                scope: event.lexical,
                                name: event.name,
                            },
                            Count::from(at),
                        );
                    }
                }
                FlowEventKind::Wildcard => {}
            }
        }
        if !order.lazy.is_empty() {
            let lazy = std::mem::take(&mut order.lazy);
            for item in &lazy {
                let ordinal = flow
                    .events
                    .get(usize::from(item.ordinal))
                    .map_or(Integer::from(0_i64), |event| event.ordinal);
                self.resolution_rows_of(read, words, &mut known, &mut order, ordinal, &item.read);
            }
            order.lazy = lazy;
            order
                .rows
                .sort_by_key(|entry| (i64::from(entry.ordinal), i64::from(entry.row.depth)));
        }
    }
}

impl<
    Voc: NameBatchServicePort,
    I: Instruments,
    M: ModelViewServicePort,
    L: ModelLexicalServicePort,
    P: LexicalFactsServicePort,
    T: LookupPathServicePort,
> BindingFactsServicePort for BindingFactsService<I, BindingFactsInputs<M, L, P, T, Voc>>
{
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Projection<'a, 'f, Out>
        = BindingFactsService<&'a I, &'a Self, &'a mut PythonFile<'f>, &'a mut Out>
    where
        Self: 'a,
        'f: 'a,
        Out: 'a;

    fn event_word(&self, kind: FlowEventKind) -> NameText<'static> {
        NameText::from(match kind {
            FlowEventKind::Wildcard => vocabulary::WILDCARD,
            FlowEventKind::Read => vocabulary::READ,
            FlowEventKind::Bind => vocabulary::BIND,
            FlowEventKind::Annotation => crate::domain::syntax::constants::ANNOTATION_SEED,
            FlowEventKind::Delete => vocabulary::DELETE,
            FlowEventKind::Cleanup => vocabulary::CLEANUP,
            FlowEventKind::Global => vocabulary::GLOBAL,
            FlowEventKind::Nonlocal => vocabulary::NONLOCAL,
        })
    }

    fn state_word(&self, state: FlowReadState) -> NameText<'static> {
        NameText::from(match state {
            FlowReadState::Unique => vocabulary::UNIQUE_DECLARATION,
            FlowReadState::Alternatives => vocabulary::ALTERNATIVE_DECLARATIONS,
            FlowReadState::PossiblyUnbound => vocabulary::POSSIBLY_UNBOUND,
            FlowReadState::Unbound => vocabulary::UNBOUND,
            FlowReadState::Builtin(_) => vocabulary::BUILTIN,
            FlowReadState::DeclarationOrBuiltin(_) => vocabulary::DECLARATION_OR_BUILTIN,
            FlowReadState::Uncertain => vocabulary::UNCERTAIN,
        })
    }

    fn flow_read<'v>(&self, read: ModelRead<'v>) -> Result<ModelRead<'v>, ReportText<'static>> {
        if read.model.flow.state == FlowState::Incomplete
            || read.syntax == SyntaxCompleteness::Incomplete
        {
            return Err(ReportText::from(vocabulary::INCOMPLETE));
        }
        Ok(read)
    }

    fn read_row(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        known: &mut FactWords,
        each: &FlowRead,
    ) -> BindingReadRow {
        let since = match each.state {
            FlowReadState::Builtin(since) | FlowReadState::DeclarationOrBuiltin(since) => since,
            FlowReadState::Unique
            | FlowReadState::Alternatives
            | FlowReadState::PossiblyUnbound
            | FlowReadState::Unbound
            | FlowReadState::Uncertain => NOT_APPLICABLE,
        };
        BindingReadRow {
            reference: self.bindings.facts.node(read, each.at),
            name: self.bindings.spelling.name_word(
                &read.model.names,
                words,
                &mut known.names,
                each.name,
            ),
            scope: self.bindings.facts.node(read, each.scope),
            phase: self.bindings.facts.node(read, each.phase),
            context: self.bindings.spelling.fixed_word(
                words,
                &mut known.fixed,
                self.bindings.lookup.context_word(each.context),
            ),
            state: self.bindings.spelling.fixed_word(
                words,
                &mut known.fixed,
                self.state_word(each.state),
            ),
            since_major: Integer::from(since.major.0),
            since_minor: Integer::from(since.minor.0),
            file: read.file,
            span: self.bindings.facts.span_at(read, each.at),
        }
    }

    fn shadow_row(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        known: &mut FactWords,
        each: &FlowShadow,
    ) -> BindingShadowRow {
        let relationship = match each.form {
            ShadowForm::Lexical => vocabulary::LEXICAL,
            ShadowForm::Replacement => vocabulary::REPLACEMENT,
        };
        BindingShadowRow {
            binding: self.bindings.facts.node(read, each.binding),
            previous: self.bindings.facts.node(read, each.previous),
            scope: self.bindings.facts.node(read, each.scope),
            previous_scope: self.bindings.facts.node(read, each.previous_scope),
            phase: self.bindings.facts.node(read, each.phase),
            relationship: self.bindings.spelling.fixed_word(
                words,
                &mut known.fixed,
                NameText::from(relationship),
            ),
            file: read.file,
        }
    }
}

impl<
    Out,
    Voc: NameBatchServicePort,
    I: Instruments,
    M: ModelViewServicePort,
    L: ModelLexicalServicePort,
    P: LexicalFactsServicePort,
    T: LookupPathServicePort,
> BindingProjectionServicePort<Out>
    for BindingFactsService<
        &I,
        &BindingFactsService<I, BindingFactsInputs<M, L, P, T, Voc>>,
        &mut PythonFile<'_>,
        &mut Out,
    >
{
    fn binding_event_rows(self, words: &mut Dictionary)
    where
        Out: Rows<BindingEventRow>,
    {
        let Self {
            bindings: service,
            file,
            rows,
            instruments,
        } = self;
        let mark = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BindingWriter.binding_event_rows)
        )));
        if let Ok(read) = service
            .flow_read(service.bindings.view.read(file, ModelPart::Flow))
            .map_err(|report| rows.partial(report, Missing::Any))
        {
            let mut known = read.model.words.borrow_mut();
            for event in &read.model.flow.events {
                rows.write(service.event_row(read, words, &mut known, event));
            }
        }
        instruments.leave(mark, &[]);
    }
    fn binding_read_rows(self, words: &mut Dictionary)
    where
        Out: Rows<BindingReadRow>,
    {
        let Self {
            bindings: service,
            file,
            rows,
            instruments,
        } = self;
        let mark = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BindingWriter.binding_read_rows)
        )));
        if let Ok(read) = service
            .flow_read(service.bindings.view.read(file, ModelPart::Flow))
            .map_err(|report| rows.partial(report, Missing::Any))
        {
            let mut known = read.model.words.borrow_mut();
            for each in &read.model.flow.reads {
                rows.write(service.read_row(read, words, &mut known, each));
            }
        }
        instruments.leave(mark, &[]);
    }
    fn binding_use_rows(self, words: &mut Dictionary)
    where
        Out: Rows<BindingUseRow>,
    {
        let Self {
            bindings: service,
            file,
            rows,
            instruments,
        } = self;
        let mark = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BindingWriter.binding_use_rows)
        )));
        if let Ok(read) = service
            .flow_read(service.bindings.view.read(file, ModelPart::Flow))
            .map_err(|report| rows.partial(report, Missing::Any))
        {
            let mut known = read.model.words.borrow_mut();
            for each in &read.model.flow.uses {
                rows.write(service.use_row(read, words, &mut known, each));
            }
        }
        instruments.leave(mark, &[]);
    }
    fn binding_shadow_rows(self, words: &mut Dictionary)
    where
        Out: Rows<BindingShadowRow>,
    {
        let Self {
            bindings: service,
            file,
            rows,
            instruments,
        } = self;
        let mark = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BindingWriter.binding_shadow_rows)
        )));
        if let Ok(read) = service
            .flow_read(service.bindings.view.read(file, ModelPart::Flow))
            .map_err(|report| rows.partial(report, Missing::Any))
        {
            let mut known = read.model.words.borrow_mut();
            for each in &read.model.flow.shadows {
                rows.write(service.shadow_row(read, words, &mut known, each));
            }
        }
        instruments.leave(mark, &[]);
    }
    fn lookup_scope_rows(self, words: &mut Dictionary)
    where
        Out: Rows<LookupScopeRow>,
    {
        let Self {
            bindings: service,
            file,
            rows,
            instruments,
        } = self;
        let mark = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BindingWriter.lookup_scope_rows)
        )));
        if let Ok(read) = service
            .flow_read(service.bindings.view.read(file, ModelPart::Flow))
            .map_err(|report| rows.partial(report, Missing::Any))
        {
            T::Projection::from((service.bindings.lookup.as_ref(), rows)).paths(read, words);
        }
        instruments.leave(mark, &[]);
    }
    fn binding_resolution_rows(self, words: &mut Dictionary)
    where
        Out: Rows<BindingResolutionRow>,
    {
        let Self {
            bindings: service,
            file,
            rows,
            instruments,
        } = self;
        let mark = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BindingWriter.binding_resolution_rows)
        )));
        if let Ok(read) = service
            .flow_read(service.bindings.view.read(file, ModelPart::Flow))
            .map_err(|report| rows.partial(report, Missing::Any))
        {
            service.order_resolutions(read, words);
            for entry in &read.model.schedule_order.borrow().rows {
                rows.write(entry.row);
            }
        }
        instruments.leave(mark, &[]);
    }
}

impl<'a, I: Instruments, S: BindingFactsServicePort<Recorder = I>, V, O>
    From<(&'a S, &'a mut V, &'a mut O)>
    for BindingFactsService<&'a I, &'a S, &'a mut V, &'a mut O>
{
    fn from((bindings, file, rows): (&'a S, &'a mut V, &'a mut O)) -> Self {
        Self {
            instruments: bindings.instruments(),
            bindings,
            file,
            rows,
        }
    }
}
