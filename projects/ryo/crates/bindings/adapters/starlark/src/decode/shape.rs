//! Iterative decoder for nested `Shape`, `ContextEdge`, and `LineEdge` anchor trees.

use crate::constants;
use crate::decode::atoms::codec as atoms;
use crate::decode::atoms::schema::DecodedLineEdgeAxis;
use crate::decode::tests_spec as specs;
use crate::errors;
use crate::types::{StarlarkItemCount, WireTag};
use ryo::query::{
    CaptureBinding, ContextAxis, ContextEdge, ContextPath, EdgeSeal, ElementAnchor, FileAnchor,
    FileTest, KindSelection, LexicalTest, LineAnchor, LineEdge, LineEdgeAxis, LineScope,
    NodeAnchor, NodeTest, QueryEdgeKeySpec, Shape, TokenAnchor,
};
use ryo_bindings::BindingError;
use starlark::values::Value;
use starlark::values::dict::DictRef;

/// Target destination for a decoded `LineAnchor` (top-level `Shape` vs nested `LineEdge` target).
#[derive(Clone, Copy)]
enum LineTarget {
    /// Push wrapped as `Shape::Line` onto `shapes`.
    AsShape,
    /// Push directly onto `line_anchors` for an enclosing `LineEdge`.
    AsLineAnchor,
}

/// Structural anchor flavor sharing `(kinds, tests, bind, edge_count)`.
#[derive(Clone, Copy)]
enum StructuralAnchorKind {
    /// Grammar production node (`Shape::Node`).
    Node,
    /// Union of grammar nodes and tokens (`Shape::Element`).
    Element,
}

/// Explicit stack frame for iterative `Shape` / `ContextEdge` / `LineEdge` decoding.
enum ShapeTask<'v> {
    /// Decode one Starlark anchor dict into a `Shape`.
    DecodeShape(Value<'v>),
    /// Decode one Starlark `line_anchor` dict directly into a `LineAnchor`.
    DecodeLineAnchor(Value<'v>),
    /// Decode one Starlark `edge` dict into a `ContextEdge`.
    DecodeContextEdge(Value<'v>),
    /// Decode one Starlark `line_edge` dict into a `LineEdge`.
    DecodeLineEdge(Value<'v>),
    /// Assemble `Shape::Node` or `Shape::Element`.
    BuildStructural {
        /// Node vs Element discriminator.
        flavor: StructuralAnchorKind,
        /// Allowed syntax kinds.
        kinds: KindSelection,
        /// Inline structural tests.
        tests: Vec<NodeTest>,
        /// Optional capture binding.
        bind: CaptureBinding,
        /// Number of child context edges to attach.
        edge_count: StarlarkItemCount,
    },
    /// Assemble `Shape::Token` from completed context edges.
    BuildToken {
        /// Allowed token kinds.
        kinds: KindSelection,
        /// Inline lexical tests.
        tests: Vec<LexicalTest>,
        /// Optional capture binding.
        bind: CaptureBinding,
        /// Number of child context edges to attach.
        edge_count: StarlarkItemCount,
    },
    /// Assemble `LineAnchor` from completed line edges.
    BuildLine {
        /// Spatial AST scope.
        scope: LineScope,
        /// Inline lexical tests.
        tests: Vec<LexicalTest>,
        /// Optional capture binding.
        bind: CaptureBinding,
        /// Number of child line edges to attach.
        edge_count: StarlarkItemCount,
        /// Destination stack (`Shape::Line` vs `LineAnchor`).
        dest: LineTarget,
    },
    /// Assemble `Shape::File` from completed context edges.
    BuildFile {
        /// Inline whole-file text tests.
        tests: Vec<FileTest>,
        /// Optional capture binding.
        bind: CaptureBinding,
        /// Number of child context edges to attach.
        edge_count: StarlarkItemCount,
    },
    /// Assemble one `ContextEdge` from the top completed target `Shape`.
    BuildContextEdge {
        /// Navigation axis.
        axis: ContextAxis,
        /// Traversal path modifier.
        path: ContextPath,
        /// Quantifier seal.
        seal: EdgeSeal,
        /// Optional explicit sibling key.
        key: QueryEdgeKeySpec,
    },
    /// Assemble one `LineEdge` from the top completed target `LineAnchor`.
    BuildLineEdge {
        /// Preceding or following line axis.
        axis: LineEdgeAxis,
        /// Quantifier seal.
        seal: EdgeSeal,
    },
}

/// Stateful iterative worklist decoding nested anchor shapes and correlated edges.
struct ShapeDecoder<'v> {
    /// Pending decode and assembly frames.
    work: Vec<ShapeTask<'v>>,
    /// Completed `Shape` stack.
    shapes: Vec<Shape>,
    /// Completed `LineAnchor` stack for `LineEdge` targets.
    line_anchors: Vec<LineAnchor>,
    /// Completed `ContextEdge` stack.
    context_edges: Vec<ContextEdge>,
    /// Completed `LineEdge` stack.
    line_edges: Vec<LineEdge>,
}

impl<'v> ShapeDecoder<'v> {
    /// Seed a new decoder with one root `Shape` Starlark value.
    fn new(root: Value<'v>) -> Self {
        let mut work = Vec::with_capacity(8);
        work.push(ShapeTask::DecodeShape(root));
        Self {
            work,
            shapes: Vec::with_capacity(8),
            line_anchors: Vec::with_capacity(4),
            context_edges: Vec::with_capacity(8),
            line_edges: Vec::with_capacity(4),
        }
    }

    /// Pop the top completed `Shape` or fail closed on underflow.
    fn pop_shape(&mut self) -> Result<Shape, BindingError> {
        match self.shapes.pop() {
            Some(shape) => Ok(shape),
            None => Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE)),
        }
    }

    /// Pop the top completed `LineAnchor` or fail closed on underflow.
    fn pop_line_anchor(&mut self) -> Result<LineAnchor, BindingError> {
        match self.line_anchors.pop() {
            Some(anchor) => Ok(anchor),
            None => Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE)),
        }
    }

    /// Split off the top `count` context edges preserving forward order.
    fn take_context_edges(
        &mut self,
        count: StarlarkItemCount,
    ) -> Result<Vec<ContextEdge>, BindingError> {
        let Some(split_at) = self.context_edges.len().checked_sub(count.0) else {
            return Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE));
        };
        Ok(self.context_edges.split_off(split_at))
    }

    /// Split off the top `count` line edges preserving forward order.
    fn take_line_edges(&mut self, count: StarlarkItemCount) -> Result<Vec<LineEdge>, BindingError> {
        let Some(split_at) = self.line_edges.len().checked_sub(count.0) else {
            return Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE));
        };
        Ok(self.line_edges.split_off(split_at))
    }

    /// Queue a `LineAnchor` build task and its child `LineEdge` decodes.
    fn push_line_anchor(
        &mut self,
        dict: &DictRef<'v>,
        dest: LineTarget,
    ) -> Result<(), BindingError> {
        let ctx = constants::CTX_SHAPE;
        let scope = atoms::decode_line_scope(dict)?;
        let bind = atoms::decode_capture_binding(dict, ctx)?;
        let tests =
            specs::decode_lexical_tests(atoms::field_value(dict, constants::KEY_TESTS, ctx)?)?;
        let edges = atoms::require_list(atoms::field_value(dict, constants::KEY_EDGES, ctx)?, ctx)?;
        self.work.push(ShapeTask::BuildLine {
            scope,
            tests,
            bind,
            edge_count: StarlarkItemCount(edges.len()),
            dest,
        });
        self.work.extend(
            edges
                .content()
                .iter()
                .rev()
                .copied()
                .map(ShapeTask::DecodeLineEdge),
        );
        Ok(())
    }

    /// Expand one Starlark anchor dict onto the work stack.
    fn step_decode_shape(&mut self, val: Value<'v>) -> Result<(), BindingError> {
        let ctx = constants::CTX_SHAPE;
        let dict = atoms::require_dict(val, ctx)?;
        let tag = atoms::require_tag(&dict, ctx)?;
        match WireTag(tag.0) {
            constants::TAG_NODE | constants::TAG_ELEMENT => {
                let flavor = if WireTag(tag.0) == constants::TAG_NODE {
                    StructuralAnchorKind::Node
                } else {
                    StructuralAnchorKind::Element
                };
                let kinds = atoms::decode_kind_selection(
                    atoms::field_value(&dict, constants::KEY_KINDS, ctx)?,
                    ctx,
                )?;
                let bind = atoms::decode_capture_binding(&dict, ctx)?;
                let tests = specs::decode_node_tests(atoms::field_value(
                    &dict,
                    constants::KEY_TESTS,
                    ctx,
                )?)?;
                let edges = atoms::require_list(
                    atoms::field_value(&dict, constants::KEY_EDGES, ctx)?,
                    ctx,
                )?;
                self.work.push(ShapeTask::BuildStructural {
                    flavor,
                    kinds,
                    tests,
                    bind,
                    edge_count: StarlarkItemCount(edges.len()),
                });
                self.work.extend(
                    edges
                        .content()
                        .iter()
                        .rev()
                        .copied()
                        .map(ShapeTask::DecodeContextEdge),
                );
            }
            constants::TAG_TOKEN => {
                let kinds = atoms::decode_kind_selection(
                    atoms::field_value(&dict, constants::KEY_KINDS, ctx)?,
                    ctx,
                )?;
                let bind = atoms::decode_capture_binding(&dict, ctx)?;
                let tests = specs::decode_lexical_tests(atoms::field_value(
                    &dict,
                    constants::KEY_TESTS,
                    ctx,
                )?)?;
                let edges = atoms::require_list(
                    atoms::field_value(&dict, constants::KEY_EDGES, ctx)?,
                    ctx,
                )?;
                self.work.push(ShapeTask::BuildToken {
                    kinds,
                    tests,
                    bind,
                    edge_count: StarlarkItemCount(edges.len()),
                });
                self.work.extend(
                    edges
                        .content()
                        .iter()
                        .rev()
                        .copied()
                        .map(ShapeTask::DecodeContextEdge),
                );
            }
            constants::TAG_LINE => self.push_line_anchor(&dict, LineTarget::AsShape)?,
            constants::TAG_FILE => {
                let bind = atoms::decode_capture_binding(&dict, ctx)?;
                let tests = specs::decode_file_tests(atoms::field_value(
                    &dict,
                    constants::KEY_TESTS,
                    ctx,
                )?)?;
                let edges = atoms::require_list(
                    atoms::field_value(&dict, constants::KEY_EDGES, ctx)?,
                    ctx,
                )?;
                self.work.push(ShapeTask::BuildFile {
                    tests,
                    bind,
                    edge_count: StarlarkItemCount(edges.len()),
                });
                self.work.extend(
                    edges
                        .content()
                        .iter()
                        .rev()
                        .copied()
                        .map(ShapeTask::DecodeContextEdge),
                );
            }
            _ => return Err(errors::unexpected_text(ctx, tag)),
        }
        Ok(())
    }

    /// Execute one assembly task once its children have finished decoding.
    fn step_build(&mut self, task: ShapeTask<'v>) -> Result<(), BindingError> {
        match task {
            ShapeTask::BuildStructural {
                flavor,
                kinds,
                tests,
                bind,
                edge_count,
            } => {
                let edges = self.take_context_edges(edge_count)?;
                let shape = match flavor {
                    StructuralAnchorKind::Node => Shape::Node(Box::new(NodeAnchor {
                        node_kinds: kinds,
                        node_tests: tests,
                        node_edges: edges,
                        node_bind: bind,
                    })),
                    StructuralAnchorKind::Element => Shape::Element(Box::new(ElementAnchor {
                        element_kinds: kinds,
                        element_tests: tests,
                        element_edges: edges,
                        element_bind: bind,
                    })),
                };
                self.shapes.push(shape);
            }
            ShapeTask::BuildToken {
                kinds,
                tests,
                bind,
                edge_count,
            } => {
                let edges = self.take_context_edges(edge_count)?;
                self.shapes.push(Shape::Token(Box::new(TokenAnchor {
                    token_kinds: kinds,
                    token_tests: tests,
                    token_edges: edges,
                    token_bind: bind,
                })));
            }
            ShapeTask::BuildLine {
                scope,
                tests,
                bind,
                edge_count,
                dest,
            } => {
                let edges = self.take_line_edges(edge_count)?;
                let anchor = LineAnchor {
                    scope,
                    tests,
                    edges,
                    bind,
                };
                match dest {
                    LineTarget::AsShape => self.shapes.push(Shape::Line(Box::new(anchor))),
                    LineTarget::AsLineAnchor => self.line_anchors.push(anchor),
                }
            }
            ShapeTask::BuildFile {
                tests,
                bind,
                edge_count,
            } => {
                let edges = self.take_context_edges(edge_count)?;
                self.shapes
                    .push(Shape::File(Box::new(FileAnchor { tests, edges, bind })));
            }
            ShapeTask::BuildContextEdge {
                axis,
                path,
                seal,
                key,
            } => {
                let target = self.pop_shape()?;
                self.context_edges.push(ContextEdge {
                    axis,
                    path,
                    seal,
                    key,
                    target,
                });
            }
            ShapeTask::BuildLineEdge { axis, seal } => {
                let target = Box::new(self.pop_line_anchor()?);
                self.line_edges.push(LineEdge { axis, seal, target });
            }
            ShapeTask::DecodeShape(_)
            | ShapeTask::DecodeLineAnchor(_)
            | ShapeTask::DecodeContextEdge(_)
            | ShapeTask::DecodeLineEdge(_) => {
                return Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE));
            }
        }
        Ok(())
    }

    /// Execute the iterative worklist until the root `Shape` is assembled.
    fn run(mut self) -> Result<Shape, BindingError> {
        while let Some(task) = self.work.pop() {
            match task {
                ShapeTask::DecodeShape(val) => self.step_decode_shape(val)?,
                ShapeTask::DecodeLineAnchor(val) => {
                    let dict = atoms::require_dict(val, constants::CTX_LINE_EDGE)?;
                    let tag = atoms::require_tag(&dict, constants::CTX_LINE_EDGE)?;
                    if tag.0 != constants::TAG_LINE.0 {
                        return Err(errors::invalid_export(constants::ERR_LINE_EDGE_TARGET));
                    }
                    self.push_line_anchor(&dict, LineTarget::AsLineAnchor)?;
                }
                ShapeTask::DecodeContextEdge(val) => {
                    let ctx = constants::CTX_EDGE;
                    let dict = atoms::require_dict(val, ctx)?;
                    atoms::expect_tag(&dict, constants::TAG_EDGE, ctx)?;
                    let axis = atoms::decode_context_axis(&dict)?;
                    let path = specs::decode_context_path(&dict)?;
                    let seal = atoms::decode_edge_seal(atoms::field_value(
                        &dict,
                        constants::KEY_SEAL,
                        ctx,
                    )?)?;
                    let key = specs::decode_edge_key(&dict)?;
                    let target = atoms::field_value(&dict, constants::KEY_TARGET, ctx)?;
                    self.work.push(ShapeTask::BuildContextEdge {
                        axis,
                        path,
                        seal,
                        key,
                    });
                    self.work.push(ShapeTask::DecodeShape(target));
                }
                ShapeTask::DecodeLineEdge(val) => {
                    let ctx = constants::CTX_LINE_EDGE;
                    let dict = atoms::require_dict(val, ctx)?;
                    atoms::expect_tag(&dict, constants::TAG_LINE_EDGE, ctx)?;
                    let axis = DecodedLineEdgeAxis::try_from(atoms::field_text(
                        &dict,
                        constants::KEY_AXIS,
                        ctx,
                    )?)?
                    .0;
                    let seal = atoms::decode_edge_seal(atoms::field_value(
                        &dict,
                        constants::KEY_SEAL,
                        ctx,
                    )?)?;
                    let target = atoms::field_value(&dict, constants::KEY_TARGET, ctx)?;
                    self.work.push(ShapeTask::BuildLineEdge { axis, seal });
                    self.work.push(ShapeTask::DecodeLineAnchor(target));
                }
                build_task @ (ShapeTask::BuildStructural { .. }
                | ShapeTask::BuildToken { .. }
                | ShapeTask::BuildLine { .. }
                | ShapeTask::BuildFile { .. }
                | ShapeTask::BuildContextEdge { .. }
                | ShapeTask::BuildLineEdge { .. }) => self.step_build(build_task)?,
            }
        }
        let result = self.pop_shape()?;
        if !self.shapes.is_empty()
            || !self.line_anchors.is_empty()
            || !self.context_edges.is_empty()
            || !self.line_edges.is_empty()
        {
            return Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE));
        }
        Ok(result)
    }
}

/// Iteratively decode one `Shape` from a prelude-constructed Starlark anchor dict.
pub(crate) fn decode_shape(val: Value<'_>) -> Result<Shape, BindingError> {
    ShapeDecoder::new(val).run()
}
