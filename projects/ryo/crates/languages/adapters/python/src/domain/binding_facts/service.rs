//! Rows describing binding events and name resolution in evaluation order.
//! Replay captures identify these operations by their original `BindingWriter.*` point names.

use super::interface::BindingFacts;
use crate::domain::binding_facts::constants as vocabulary;
use crate::domain::lexical_facts::interface::LexicalFacts;
use crate::domain::lookup_path::interface::LookupPath;
use crate::domain::model_flow::interface::FlowIndex as _;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_names::interface::ModelNames;

use crate::domain::model_flow::types::{
    FlowContext, FlowEvent, FlowEventKind, FlowModel, FlowRead, FlowShadow, FlowState, FlowUse,
    LazyRead, OrderedResolutionRow, ScheduleOrder, ShadowForm, UseForm,
};
use crate::domain::model_lexical::constants::MODULE;

use crate::domain::model_lexical::types::{NamespaceKey, NodeClass};

use crate::domain::model_names::types::FactWords;
use crate::domain::model_reaching::types::FlowReadState;
use crate::domain::model_view::types::{ModelInput, ModelPart, ModelRead};
use crate::domain::qualification::constants::NOT_APPLICABLE;
use ryo_language::{
    BindingEventRow, BindingReadRow, BindingResolutionRow, BindingShadowRow, BindingUseRow, Count,
    Dictionary, Integer, LookupScopeRow, Missing, NameText, Position, ReportText, Rows,
};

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

/// `BindingFacts` operations selected for the linked worker.
#[derive(Clone, Debug)]
pub(crate) struct BindingFactsService<V, F, N, L, P, I> {
    /// Access the provider model independently of lexical policy.
    view: V,
    /// Source locations and lexical rows.
    facts: F,
    /// Name dictionary operations.
    names: N,
    /// Lexical model operations.
    lexical: L,
    /// Python namespace traversal.
    paths: P,
    /// Measuring kit supplied by the provider.
    instruments: I,
}

impl<
    V: crate::domain::model_view::interface::ReadModel,
    F: LexicalFacts,
    N: ModelNames,
    L: ModelLexical,
    P: LookupPath,
    I: ryo_language::Instruments,
> BindingFactsService<V, F, N, L, P, I>
{
    /// Bind the worker's readers and recording kit at link time.
    #[must_use = "returns the worker selected for this provider"]
    pub(crate) const fn new(
        view: V,
        facts: F,
        names: N,
        lexical: L,
        paths: P,
        instruments: I,
    ) -> Self {
        Self {
            view,
            facts,
            names,
            lexical,
            paths,
            instruments,
        }
    }

    /// The row of one event.
    fn event_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FactWords,
        event: &FlowEvent,
    ) -> BindingEventRow {
        BindingEventRow {
            occurrence: self.facts.node(read, event.at),
            name: self
                .names
                .name_word(&read.model.names, words, &mut known.names, event.name),
            scope: self.facts.node(read, event.scope),
            phase: self.facts.node(read, event.phase),
            kind: self
                .names
                .fixed_word(words, &mut known.fixed, self.event_word(event.kind)),
            ordinal: event.ordinal,
            file: read.file,
            span: self.facts.span_at(read, event.at),
            lexical: self.facts.node(read, event.lexical),
        }
    }

    /// The row of one definition that can reach a read.
    fn use_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FactWords,
        each: &FlowUse,
    ) -> BindingUseRow {
        let certainty = match each.form {
            UseForm::Unique => vocabulary::UNIQUE,
            UseForm::Alternative => vocabulary::ALTERNATIVE,
        };
        BindingUseRow {
            reference: self.facts.node(read, each.at),
            binding: self.facts.node(read, each.binding),
            scope: self.facts.node(read, each.scope),
            phase: self.facts.node(read, each.phase),
            context: self.names.fixed_word(
                words,
                &mut known.fixed,
                self.paths.context_word(each.context),
            ),
            certainty: self
                .names
                .fixed_word(words, &mut known.fixed, NameText::from(certainty)),
            file: read.file,
            span: self.facts.span_at(read, each.at),
        }
    }

    /// Whether a node is a type parameter.
    fn type_parameter(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ryo_language::Flag {
        if matches!(
            self.lexical.entry(&read.model.lexical.class, at),
            NodeClass::TypeVar | NodeClass::TypeVarTuple | NodeClass::ParamSpec
        ) {
            ryo_language::Flag::Raised
        } else {
            ryo_language::Flag::Lowered
        }
    }

    /// Whether the read at `at` is in a type parameter's bound or default: evaluated after the whole schedule (PEP 695).
    fn lazy_read(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ryo_language::Flag {
        let mut child = at;
        while child != MODULE {
            let above = self.lexical.parent_of(read.tree, child);
            if above == child {
                return ryo_language::Flag::Lowered;
            }
            if self.type_parameter(read, above) == ryo_language::Flag::Raised {
                return ryo_language::Flag::Raised;
            }
            child = above;
        }
        ryo_language::Flag::Lowered
    }

    /// Pushes the rows of one read or deletion: for each namespace on its lookup path that holds an event of its name, the latest
    /// one of the schedule so far; a type parameter of the name is its own row.
    fn resolution_rows_of(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FactWords,
        order: &mut ScheduleOrder,
        ordinal: Integer,
        each: &FlowRead,
    ) {
        let reference = self.facts.node(read, each.at);
        let context = self.names.fixed_word(
            words,
            &mut known.fixed,
            self.paths.context_word(each.context),
        );
        let span = self.facts.span_at(read, each.at);
        let events = &read.model.flow.events;
        let ScheduleOrder { latest, rows, .. } = order;
        self.paths.stepped(read, each, &mut |scope, depth| {
            if self.type_parameter(read, scope) == ryo_language::Flag::Raised {
                let id = self.facts.node(read, scope);
                let kind = self.names.fixed_word(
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
                        ordinal: ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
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
                let kind =
                    self.names
                        .fixed_word(words, &mut known.fixed, self.event_word(found.kind));
                rows.push(OrderedResolutionRow {
                    ordinal,
                    row: BindingResolutionRow {
                        reference,
                        event: self.facts.node(read, found.at),
                        kind,
                        scope: self.facts.node(read, scope),
                        lexical: self.facts.node(read, found.lexical),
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
        });
    }

    /// Preserve evaluation order while substituting the reaching bindings of deferred reads.
    fn write_resolutions(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<BindingResolutionRow>,
    ) {
        let mut known = read.model.words.borrow_mut();
        let mut order = read.model.schedule_order.borrow_mut();
        order.latest.clear();
        order.lazy.clear();
        order.rows.clear();
        let flow = &read.model.flow;
        seed_declared_events(flow, &mut order);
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
                        scope: self.lexical.scope_at(&read.model.lexical, event.at),
                        phase: event.phase,
                        context: found.map_or(fallback, |it| it.context),
                        state: found.map_or(FlowReadState::Uncertain, |it| it.state),
                    };
                    if event.kind == FlowEventKind::Read
                        && self.lazy_read(read, event.at) == ryo_language::Flag::Raised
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
                let ordinal = flow.events.get(usize::from(item.ordinal)).map_or(
                    ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
                    |event| event.ordinal,
                );
                self.resolution_rows_of(read, words, &mut known, &mut order, ordinal, &item.read);
            }
            order.lazy = lazy;
            order
                .rows
                .sort_by_key(|entry| (i64::from(entry.ordinal), i64::from(entry.row.depth)));
        }
        for entry in &order.rows {
            rows.write(entry.row);
        }
    }
}
impl<
    V: crate::domain::model_view::interface::ReadModel,
    F: LexicalFacts,
    N: ModelNames,
    L: ModelLexical,
    P: LookupPath,
    I: ryo_language::Instruments,
> BindingFacts for BindingFactsService<V, F, N, L, P, I>
{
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

    fn flow_read<'v, K, Row>(
        &self,
        read: ModelRead<'v, K>,
        rows: &mut impl Rows<Row>,
    ) -> Option<ModelRead<'v, K>>
    where
        K: ryo_language::Instruments,
    {
        if read.model.flow.state == FlowState::Incomplete
            || read.syntax == ryo_language::SyntaxCompleteness::Incomplete
        {
            rows.partial(ReportText::from(vocabulary::INCOMPLETE), Missing::Any);
            return None;
        }
        Some(read)
    }

    fn lookup_scope_rows_at(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        reference: Position,
        rows: &mut impl Rows<LookupScopeRow>,
    ) {
        let mut known = read.model.words.borrow_mut();
        for at in read.model.flow.references_of(reference) {
            if let Some(each) = read.model.flow.reads.get(usize::from(at)) {
                self.paths.path_rows(read, words, &mut known, each, rows);
            }
        }
    }

    fn read_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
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
            reference: self.facts.node(read, each.at),
            name: self
                .names
                .name_word(&read.model.names, words, &mut known.names, each.name),
            scope: self.facts.node(read, each.scope),
            phase: self.facts.node(read, each.phase),
            context: self.names.fixed_word(
                words,
                &mut known.fixed,
                self.paths.context_word(each.context),
            ),
            state: self
                .names
                .fixed_word(words, &mut known.fixed, self.state_word(each.state)),
            since_major: since.major,
            since_minor: since.minor,
            file: read.file,
            span: self.facts.span_at(read, each.at),
        }
    }

    fn shadow_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FactWords,
        each: &FlowShadow,
    ) -> BindingShadowRow {
        let relationship = match each.form {
            ShadowForm::Lexical => vocabulary::LEXICAL,
            ShadowForm::Replacement => vocabulary::REPLACEMENT,
        };
        BindingShadowRow {
            binding: self.facts.node(read, each.binding),
            previous: self.facts.node(read, each.previous),
            scope: self.facts.node(read, each.scope),
            previous_scope: self.facts.node(read, each.previous_scope),
            phase: self.facts.node(read, each.phase),
            relationship: self.names.fixed_word(
                words,
                &mut known.fixed,
                NameText::from(relationship),
            ),
            file: read.file,
        }
    }
}

impl<
    V: crate::domain::model_view::interface::ReadModel,
    F: LexicalFacts,
    N: ModelNames,
    L: ModelLexical,
    P: LookupPath,
    I: ryo_language::Instruments,
> super::interface::WriteBindingFacts for BindingFactsService<V, F, N, L, P, I>
{
    fn binding_event_rows<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<BindingEventRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BindingWriter.binding_event_rows)
            )));
        if let Some(read) = self.flow_read(self.view.read(input, ModelPart::Flow), rows) {
            let mut known = read.model.words.borrow_mut();
            for event in &read.model.flow.events {
                rows.write(self.event_row(read, words, &mut known, event));
            }
        }
        self.instruments.leave(mark, &[]);
    }
    fn binding_read_rows<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<BindingReadRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BindingWriter.binding_read_rows)
            )));
        if let Some(read) = self.flow_read(self.view.read(input, ModelPart::Flow), rows) {
            let mut known = read.model.words.borrow_mut();
            for each in &read.model.flow.reads {
                rows.write(self.read_row(read, words, &mut known, each));
            }
        }
        self.instruments.leave(mark, &[]);
    }
    fn binding_use_rows<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<BindingUseRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BindingWriter.binding_use_rows)
            )));
        if let Some(read) = self.flow_read(self.view.read(input, ModelPart::Flow), rows) {
            let mut known = read.model.words.borrow_mut();
            for each in &read.model.flow.uses {
                rows.write(self.use_row(read, words, &mut known, each));
            }
        }
        self.instruments.leave(mark, &[]);
    }
    fn binding_shadow_rows<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<BindingShadowRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BindingWriter.binding_shadow_rows)
            )));
        if let Some(read) = self.flow_read(self.view.read(input, ModelPart::Flow), rows) {
            let mut known = read.model.words.borrow_mut();
            for each in &read.model.flow.shadows {
                rows.write(self.shadow_row(read, words, &mut known, each));
            }
        }
        self.instruments.leave(mark, &[]);
    }
    fn lookup_scope_rows<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<LookupScopeRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BindingWriter.lookup_scope_rows)
            )));
        if let Some(read) = self.flow_read(self.view.read(input, ModelPart::Flow), rows) {
            self.paths.paths(read, words, rows);
        }
        self.instruments.leave(mark, &[]);
    }
    fn binding_resolution_rows<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<BindingResolutionRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BindingWriter.binding_resolution_rows)
            )));
        if let Some(read) = self.flow_read(self.view.read(input, ModelPart::Flow), rows) {
            self.write_resolutions(read, words, rows);
        }
        self.instruments.leave(mark, &[]);
    }
}
