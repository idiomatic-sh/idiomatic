//! When Python evaluates each element of an annotation (a parameter or return annotation, an annotated assignment's annotation):
//! `eager` (with its definition or statement, through 3.13 without the annotations future), `postponed` (stored as a string under
//! the future), `deferred` (stored lazily, 3.14 on), `unevaluated` (a function-local variable annotation, or a non-simple
//! target's under the lazy modes); the mode is `lazy` or `eager`, the root the annotation. An element inside a lambda body, a
//! generator's element or later clauses, or a string annotation's embedded expression has its own evaluation and no row.
//! The language reference's rules (§7.2.2 annotated assignment statements, PEP 563, PEP 649 / 749), written from the file tree.
use super::constants::CLASSES;
use super::interface::{AnnotationEvaluationServicePort, AnnotationTraversalServicePort};
use ryo_language::TableOrdinal;

use super::types::{
    AnnotationScratch, EvalBits, EvaluationRoot, EvaluationRow, FutureAnnotationsFlag,
    PostponeFuture, Target, TargetTiming,
};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeIndexServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::standard_library::types::TargetVersion;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::FieldCode;
use ryo_language::FileColumns;
use ryo_language::FileSummary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;

/// Sentinel position indicating no enclosing annotation root.
const NO_ROOT: Position = Position(u32::MAX);

/// Whether `kind` denotes a Python function definition.
#[inline]
const fn is_function(kind: Kind) -> Flag {
    if matches!(kind, Kind::Node(Node::FunctionDef | Node::AsyncFunctionDef)) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Strictly enclosing parent of `pos`, or `None` at the root.
#[inline]
fn parent_of(tree: &FileColumns, pos: Position) -> Option<Position> {
    let parent = Element::from((tree, pos)).parent;
    (u32::from(pos) != 0_u32 && parent != pos).then_some(parent)
}

/// The `annotation_evaluation` concept's implementation.
#[derive(Debug)]
pub(super) struct AnnotationEvaluationService<I, G, S = ()> {
    /// Working buffers borrowed only while traversing a file.
    storage: S,
    /// Syntax node access selected by the provider.
    nodes: G,
    /// Kit selected by the provider.
    instruments: I,
}
impl<I: Instruments, G: NodeIndexServicePort> AnnotationEvaluationService<I, G> {
    /// Bind one writer to the linked provider.
    #[must_use = "returns the bound writer"]
    pub(super) const fn new(nodes: G, instruments: I) -> Self {
        Self {
            nodes,
            instruments,
            storage: (),
        }
    }
}
impl<I: Instruments, G: NodeIndexServicePort>
    AnnotationEvaluationService<&I, &G, &mut AnnotationScratch>
{
    /// Returns whether `pos` is strictly below `count`.
    #[inline]
    fn within(&self, pos: Position, count: Count) -> Flag {
        if usize::from(self.nodes.index_of(pos)) < usize::from(count) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Marks parameter and return annotations on `arg` / `function-def` nodes.
    fn mark_signature_annotations(
        &mut self,
        tree: &FileColumns,
        target: Target,
        pos: Position,
        kind: Kind,
        count: Count,
    ) {
        let ann_field = self.nodes.field_code(Field::Annotation);
        let ret_field = self.nodes.field_code(Field::Returns);
        for &child in Element::from((tree, pos)).children {
            if self.within(child, count) != Flag::Raised {
                continue;
            }
            let field = Element::from((tree, child)).field;
            let signature = if kind == Kind::Node(Node::Arg) {
                field == ann_field && {
                    let mut cursor = parent_of(tree, pos);
                    while let Some(ancestor) = cursor {
                        if is_function(syntax_types::kind_of(Element::from((tree, ancestor)).kind))
                            == Flag::Raised
                        {
                            break;
                        }
                        cursor = parent_of(tree, ancestor);
                    }
                    cursor.is_some()
                }
            } else {
                field == ret_field
            };
            if signature {
                let mut bits = 0_u8;
                if target.future == PostponeFuture::Disabled
                    && target.timing == TargetTiming::Immediate
                {
                    bits |= 1_u8;
                }
                if target.future == PostponeFuture::Enabled {
                    bits |= 2_u8;
                }
                if target.future == PostponeFuture::Disabled
                    && target.timing == TargetTiming::Native
                {
                    bits |= 4_u8;
                }
                if let Some(slot) = self
                    .storage
                    .class
                    .get_mut(usize::from(self.nodes.index_of(child)))
                {
                    let prev = slot.unwrap_or(EvalBits(0_u8));
                    *slot = Some(EvalBits(prev.0 | bits));
                }
            }
        }
    }

    /// Marks variable annotations on `ann-assign` statements.
    fn mark_ann_assign(&mut self, tree: &FileColumns, target: Target, pos: Position, count: Count) {
        let target_field = self.nodes.field_code(Field::Target);
        let ann_field = self.nodes.field_code(Field::Annotation);
        let mut scope = parent_of(tree, pos);
        while let Some(ancestor) = scope {
            let sk = syntax_types::kind_of(Element::from((tree, ancestor)).kind);
            if matches!(sk, Kind::Node(Node::Module | Node::ClassDef | Node::Lambda))
                || is_function(sk) == Flag::Raised
            {
                break;
            }
            scope = parent_of(tree, ancestor);
        }
        let scope_kind =
            scope.map(|ancestor| syntax_types::kind_of(Element::from((tree, ancestor)).kind));
        let local = scope_kind
            .is_some_and(|sk| sk == Kind::Node(Node::Lambda) || is_function(sk) == Flag::Raised);
        let outer =
            scope_kind.is_some_and(|sk| matches!(sk, Kind::Node(Node::Module | Node::ClassDef)));
        let statement = Element::from((tree, pos));
        let simple = statement.children.iter().copied().any(|child| {
            if self.within(child, count) != Flag::Raised {
                return false;
            }
            let element = Element::from((tree, child));
            element.field == target_field
                && syntax_types::kind_of(element.kind) == Kind::Node(Node::Name)
                && element.span.start == statement.span.start
        });
        let lazy_mode = target.future == PostponeFuture::Enabled
            || (target.future == PostponeFuture::Disabled && target.timing == TargetTiming::Native);
        for &child in statement.children {
            if self.within(child, count) != Flag::Raised
                || Element::from((tree, child)).field != ann_field
            {
                continue;
            }
            let mut bits = 0_u8;
            if outer {
                if target.future == PostponeFuture::Disabled
                    && target.timing == TargetTiming::Immediate
                {
                    bits |= 1_u8;
                }
                if simple {
                    if target.future == PostponeFuture::Enabled {
                        bits |= 2_u8;
                    }
                    if target.future == PostponeFuture::Disabled
                        && target.timing == TargetTiming::Native
                    {
                        bits |= 4_u8;
                    }
                } else if lazy_mode {
                    bits |= 8_u8;
                } else {
                    // Eager non-simple targets are already covered by bit 1 when immediate.
                }
            }
            if local && target.future != PostponeFuture::Unknown {
                if lazy_mode {
                    bits |= 8_u8;
                } else {
                    bits |= 16_u8;
                }
            }
            if let Some(slot) = self
                .storage
                .class
                .get_mut(usize::from(self.nodes.index_of(child)))
            {
                let prev = slot.unwrap_or(EvalBits(0_u8));
                *slot = Some(EvalBits(prev.0 | bits));
            }
        }
    }
    /// Marks annotation roots and excluded subtrees in `scratch`.
    fn mark_roots_and_bodies(&mut self, tree: &FileColumns, target: Target, count: Count) {
        let nodes = self.nodes;
        let total = usize::from(count);
        self.storage.class.clear();
        self.storage.class.resize(total, None);
        self.storage.bodies.clear();

        let body_field = self.nodes.field_code(Field::Body);
        let elt_field = self.nodes.field_code(Field::Elt);
        let gens_field = self.nodes.field_code(Field::Generators);
        let iter_field = self.nodes.field_code(Field::Iter);

        let limit = TableOrdinal::from_index(total).0;
        for raw in 0..limit {
            let pos = Position::from(raw);
            let element = Element::from((tree, pos));
            let kind = syntax_types::kind_of(element.kind);
            if kind == Kind::Node(Node::Arg) || is_function(kind) == Flag::Raised {
                self.mark_signature_annotations(tree, target, pos, kind, count);
            } else if kind == Kind::Node(Node::AnnAssign) {
                self.mark_ann_assign(tree, target, pos, count);
            } else if kind == Kind::Node(Node::Lambda) {
                self.storage
                    .bodies
                    .extend(element.children.iter().copied().filter(|&child| {
                        usize::from(nodes.index_of(child)) < total
                            && Element::from((tree, child)).field == body_field
                    }));
            } else if kind == Kind::Node(Node::GeneratorExp) {
                self.storage
                    .bodies
                    .extend(element.children.iter().copied().filter(|&child| {
                        usize::from(nodes.index_of(child)) < total
                            && Element::from((tree, child)).field == elt_field
                    }));
                self.storage.clauses.clear();
                self.storage
                    .clauses
                    .extend(element.children.iter().copied().filter(|&child| {
                        usize::from(nodes.index_of(child)) < total
                            && Element::from((tree, child)).field == gens_field
                    }));
                let first = self
                    .storage
                    .clauses
                    .iter()
                    .map(|&clause| Element::from((tree, clause)).span.start)
                    .min();
                for &clause in &self.storage.clauses {
                    let clause_element = Element::from((tree, clause));
                    let clause_start = clause_element.span.start;
                    for &sub in clause_element.children {
                        if usize::from(nodes.index_of(sub)) < total
                            && !(Some(clause_start) == first
                                && Element::from((tree, sub)).field == iter_field)
                        {
                            self.storage.bodies.push(sub);
                        }
                    }
                }
            } else {
                // Other nodes neither root annotations nor create excluded evaluation subtrees.
            }
        }
    }

    /// Finds and caches the nearest enclosing annotation root for `element` using `scratch`.
    fn resolve_nearest_root(&mut self, tree: &FileColumns, element: Position) -> Position {
        let AnnotationScratch {
            class,
            nearest,
            done,
            chain,
            ..
        } = &mut *self.storage;
        chain.clear();
        let mut cursor = parent_of(tree, element);
        let found = match cursor {
            None => NO_ROOT,
            Some(ancestor)
                if class
                    .get(usize::from(self.nodes.index_of(ancestor)))
                    .is_some_and(Option::is_some) =>
            {
                ancestor
            }
            Some(ancestor)
                if done
                    .get(usize::from(self.nodes.index_of(ancestor)))
                    .copied()
                    == Some(Flag::Raised) =>
            {
                nearest
                    .get(usize::from(self.nodes.index_of(ancestor)))
                    .copied()
                    .unwrap_or(NO_ROOT)
            }
            Some(_) => loop {
                let Some(ancestor) = cursor else {
                    break NO_ROOT;
                };
                let anc_idx = usize::from(self.nodes.index_of(ancestor));
                if class.get(anc_idx).is_some_and(Option::is_some) {
                    break ancestor;
                }
                if done.get(anc_idx).copied() == Some(Flag::Raised) {
                    break nearest.get(anc_idx).copied().unwrap_or(NO_ROOT);
                }
                chain.push(ancestor);
                cursor = parent_of(tree, ancestor);
            },
        };
        for &ancestor in chain.iter() {
            let anc_idx = usize::from(self.nodes.index_of(ancestor));
            if let Some(slot) = nearest.get_mut(anc_idx) {
                *slot = found;
            }
            if let Some(flag) = done.get_mut(anc_idx) {
                *flag = Flag::Raised;
            }
        }
        let element_idx = usize::from(self.nodes.index_of(element));
        if let Some(slot) = nearest.get_mut(element_idx) {
            *slot = found;
        }
        if let Some(flag) = done.get_mut(element_idx) {
            *flag = Flag::Raised;
        }
        found
    }

    /// Prepare the traversal and return its exclusive upper bound.
    fn prepare(
        &mut self,
        tree: &FileColumns,
        target: Target,
        embedded: impl IntoIterator<Item = Position>,
    ) -> Count {
        if target.future == PostponeFuture::Unknown {
            return Count::from(0_usize);
        }
        let count = FileSummary::from(tree).elements;
        let total = usize::from(count);
        self.mark_roots_and_bodies(tree, target, count);
        let scratch = &mut *self.storage;
        scratch.bodies.extend(embedded);
        if scratch.class.iter().flatten().all(|bits| bits.0 == 0_u8) {
            return Count::from(0_usize);
        }

        // A previous consumer may have stopped mid-iteration. Reset every
        // traversal cache before yielding any positions for the new file.
        scratch.excluded.clear();
        scratch.excluded.resize(total, Flag::Lowered);
        for &body in &scratch.bodies {
            if let Some(flag) = scratch
                .excluded
                .get_mut(usize::from(self.nodes.index_of(body)))
            {
                *flag = Flag::Raised;
            }
        }
        scratch.nearest.clear();
        scratch.nearest.resize(total, NO_ROOT);
        scratch.done.clear();
        scratch.done.resize(total, Flag::Lowered);

        count
    }
}

impl<I: Instruments, G: NodeIndexServicePort> AnnotationEvaluationServicePort
    for AnnotationEvaluationService<I, G>
{
    fn has_annotation(&self, tree: &FileColumns) -> Flag {
        let ann_code: FieldCode = self.nodes.field_code(Field::Annotation);
        let ret_code: FieldCode = self.nodes.field_code(Field::Returns);
        if !tree[ann_code].is_empty() || !tree[ret_code].is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn target(&self, future: FutureAnnotationsFlag, version: TargetVersion) -> Target {
        let future_state = match future {
            FutureAnnotationsFlag::Reported(Flag::Raised) => PostponeFuture::Enabled,
            FutureAnnotationsFlag::Reported(Flag::Lowered) => PostponeFuture::Disabled,
            FutureAnnotationsFlag::Unreported => PostponeFuture::Unknown,
        };
        let timing = if version.major.0 == 3_i64 && version.minor.0 >= 14_i64 {
            TargetTiming::Native
        } else if version.major.0 == 3_i64 {
            TargetTiming::Immediate
        } else {
            TargetTiming::Other
        };
        Target {
            future: future_state,
            timing,
        }
    }

    type Recorder = I;
    type Index = G;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    fn nodes(&self) -> &G {
        &self.nodes
    }
    type Traversal<'a>
        = AnnotationEvaluationService<&'a I, &'a G, &'a mut AnnotationScratch>
    where
        Self: 'a;
}
impl<
    'a,
    I: Instruments,
    G: NodeIndexServicePort,
    M: AnnotationEvaluationServicePort<Recorder = I, Index = G>,
> From<(&'a M, &'a mut AnnotationScratch)>
    for AnnotationEvaluationService<&'a I, &'a G, &'a mut AnnotationScratch>
{
    fn from((worker, storage): (&'a M, &'a mut AnnotationScratch)) -> Self {
        Self {
            nodes: worker.nodes(),
            instruments: worker.instruments(),
            storage,
        }
    }
}
impl<I: Instruments, G: NodeIndexServicePort> AnnotationTraversalServicePort
    for AnnotationEvaluationService<&I, &G, &mut AnnotationScratch>
{
    fn rows(
        mut self,
        tree: &FileColumns,
        target: Target,
        embedded: impl IntoIterator<Item = Position>,
    ) -> impl Iterator<Item = EvaluationRow> {
        let mark = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(AnnotationEvaluationService.rows)
        )));
        let count = self.prepare(tree, target, embedded);
        let limit = TableOrdinal::from_index(usize::from(count)).0;
        (0..limit).flat_map(move |raw| {
            // Keep the span open until the consumer releases the iterator.
            let _span = &mark;
            let element = Position::from(raw);
            let element_idx = usize::from(self.nodes.index_of(element));
            let found = self.resolve_nearest_root(tree, element);
            let scratch = &mut *self.storage;
            if parent_of(tree, element).is_some_and(|above| {
                scratch
                    .excluded
                    .get(usize::from(self.nodes.index_of(above)))
                    .copied()
                    == Some(Flag::Raised)
            }) && let Some(flag) = scratch.excluded.get_mut(element_idx)
            {
                *flag = Flag::Raised;
            }
            let mut roots = [None, None];
            if scratch.excluded.get(element_idx).copied() != Some(Flag::Raised) {
                if found != NO_ROOT {
                    roots[0] = scratch
                        .class
                        .get(usize::from(self.nodes.index_of(found)))
                        .copied()
                        .flatten()
                        .map(|bits| EvaluationRoot { root: found, bits });
                }
                roots[1] = scratch
                    .class
                    .get(element_idx)
                    .copied()
                    .flatten()
                    .map(|bits| EvaluationRoot {
                        root: element,
                        bits,
                    });
            }
            roots
                .into_iter()
                .flatten()
                .flat_map(move |EvaluationRoot { root, bits }| {
                    CLASSES
                        .iter()
                        .enumerate()
                        .filter_map(move |(bit_index, names)| {
                            (bits.0 & (1_u8 << bit_index) != 0_u8).then_some(EvaluationRow {
                                id: element,
                                root,
                                evaluation: names.evaluation,
                                mode: names.mode,
                            })
                        })
                })
        })
    }
}
