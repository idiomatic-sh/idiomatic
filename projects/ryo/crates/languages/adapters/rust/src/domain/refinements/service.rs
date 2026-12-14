//! Resolve the Rust spelling of a declaration on the selected worker.

use super::interface::RefinementsServicePort;
use super::types::Declared;

/// What a declaration is in Rust's own words: text that leaves the engine.
#[must_use = "discarding the returned value drops computed data"]
fn refinement_name(declared: Declared) -> ryo_language::NameText<'static> {
    ryo_language::NameText::from(match declared {
        Declared::Function => "function",
        Declared::Struct => "struct",
        Declared::Enum => "enum",
        Declared::Trait => "trait",
        Declared::Variable => "variable",
        Declared::Const => "const",
        Declared::Static => "static",
        Declared::Module => "module",
        Declared::TypeAlias => "type-alias",
        Declared::Union => "union",
        Declared::MacroRules => "macro-rules",
        Declared::Macro => "macro",
        Declared::Method => "method",
        Declared::AssociatedFunction => "associated-function",
        Declared::Variant => "variant",
        Declared::Field => "field",
        Declared::TupleField => "tuple-field",
        Declared::TypeParameter => "type-parameter",
        Declared::LifetimeParameter => "lifetime-parameter",
        Declared::ConstParameter => "const-parameter",
        Declared::Use => "use",
        Declared::ExternCrate => "extern-crate",
        Declared::Implementation => "impl",
        Declared::Label => "label",
    })
}

/// Resolve each declaration through its writer's worker.
#[derive(Clone, Debug)]
pub(super) struct RefinementsService<I> {
    /// The worker selected at the composition root.
    instruments: I,
}

impl<I: ryo_language::Instruments> RefinementsService<I> {
    /// Bind the recorder once at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> RefinementsServicePort for RefinementsService<I> {
    type Instruments = I;

    #[inline]
    fn refinement_name(&self, declared: Declared) -> ryo_language::NameText<'static> {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RefinementsService.refinement_name)
            )),
            || refinement_name(declared),
        )
    }
}
