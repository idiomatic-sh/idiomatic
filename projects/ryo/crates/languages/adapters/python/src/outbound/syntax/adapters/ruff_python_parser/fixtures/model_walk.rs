//! A walk for the tests of the semantic model and its fillers: the file parsed with the library and its nodes walked in source
//! order into a node table (nodes only: the model reads no token), with the library's node of each id. The production walk is
//! the provider's `node` concept; this one exists so the model is tested without it.

use crate::domain::standard_library::types::TargetVersion;
use crate::domain::syntax::constants::{
    MODULE_FUTURE_ANNOTATIONS, MODULE_FUTURE_ANNOTATIONS_DISABLED,
    MODULE_FUTURE_ANNOTATIONS_ENABLED,
};
use crate::domain::syntax::service::{kind_bits, kinds};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::adapters::ruff_python_parser::future::service::{
    FutureImportsCheck as _, FutureImportsService,
};
use crate::outbound::syntax::adapters::ruff_python_parser::options::service::{
    ModuleOptions as _, OptionsService,
};
use crate::outbound::syntax::adapters::ruff_python_parser::schemas::concrete_node_kind;
use crate::outbound::syntax::adapters::ruff_python_parser::types::Strings;
use crate::outbound::syntax::types::PythonSourceKind;
use crate::settings::parser_settings::value::PythonParserSettings;
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, TraversalSignal};
use ruff_python_ast::{AnyNodeRef, HasNodeIndex as _, Mod, NodeIndex};
use ruff_python_parser::parse_unchecked;
use ruff_text_size::Ranged as _;
use ryo_language::{
    Count, FieldCode, FileTree, FileTreeWriter, NameText, Offset, SyntaxAcceptance, TreeWrite as _,
    finished, writer,
};

/// The walk: every node the library's source-order visit enters, numbered as it opens.
struct Walker<'b, 't, 'a> {
    /// The table's builder.
    builder: &'b mut FileTreeWriter<'t, QuietKit>,
    /// The library's node of each id so far.
    nodes: Vec<AnyNodeRef<'a>>,
    /// What the module's future-annotations property says.
    future: NameText<'static>,
}

impl<'a> SourceOrderVisitor<'a> for Walker<'_, '_, 'a> {
    fn enter_node(&mut self, node: AnyNodeRef<'a>) -> TraversalSignal {
        let id = u32::try_from(self.nodes.len()).unwrap_or(u32::MAX);
        node.node_index().set(NodeIndex::from(id));
        self.builder.enter_node(
            kind_bits(concrete_node_kind(node, Strings::Formatted)),
            FieldCode::from(0_u16),
            Offset::from(node.start().to_u32()),
        );
        if matches!(node, AnyNodeRef::ModModule(_)) {
            self.builder
                .node_property(MODULE_FUTURE_ANNOTATIONS, self.future);
            self.builder.node_property(
                crate::domain::syntax::constants::MODULE_ANNOTATION_TIMING,
                NameText::from(
                    if <&str>::from(self.future) == MODULE_FUTURE_ANNOTATIONS_ENABLED {
                        crate::domain::syntax::constants::MODULE_ANNOTATIONS_DEFERRED
                    } else {
                        crate::domain::syntax::constants::MODULE_ANNOTATIONS_IMMEDIATE
                    },
                ),
            );
        }
        self.nodes.push(node);
        TraversalSignal::Traverse
    }

    fn leave_node(&mut self, node: AnyNodeRef<'a>) {
        self.builder.leave_node(Offset::from(node.end().to_u32()));
    }
}

/// Syntax tree used by model tests.
type ModelTree = FileTree<QuietKit>;

/// Parses `source` under `settings`, walks it into `table`, and lends the finished table, the library's node of each node id
/// and the settings' language target to `visit`.
pub(crate) fn walked(
    table: &mut ModelTree,
    source: &str,
    settings: PythonParserSettings,
    visit: &mut dyn FnMut(&ModelTree, &[AnyNodeRef<'_>], TargetVersion),
) {
    let parsed = parse_unchecked(
        source,
        OptionsService::new(settings, QuietKit).module_options(PythonSourceKind::Python),
    );
    let module = parsed.syntax();
    let enabled = match module {
        Mod::Module(body) => {
            FutureImportsService::new(QuietKit)
                .directives(body)
                .annotations
                .0
        }
        Mod::Expression(_) => false,
    };
    let future = NameText::from(if enabled {
        MODULE_FUTURE_ANNOTATIONS_ENABLED
    } else {
        MODULE_FUTURE_ANNOTATIONS_DISABLED
    });
    let mut table_builder = writer(table, Count::from(kinds().count()));
    table_builder.set_syntax_acceptance(if parsed.errors().is_empty() {
        SyntaxAcceptance::Accepted
    } else {
        SyntaxAcceptance::Rejected
    });
    let mut walker = Walker {
        builder: &mut table_builder,
        nodes: Vec::new(),
        future,
    };
    let root = AnyNodeRef::from(module);
    if walker.enter_node(root).is_traverse() {
        match module {
            Mod::Module(body) => walker.visit_body(&body.body),
            Mod::Expression(body) => walker.visit_expr(&body.body),
        }
    }
    walker.leave_node(root);
    let nodes = walker.nodes;
    visit(
        finished(&mut table_builder),
        &nodes,
        TargetVersion::from(settings.target_version()),
    );
}
