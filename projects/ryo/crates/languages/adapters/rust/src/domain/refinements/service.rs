//! Resolve the Rust spelling of a declaration on the selected worker.
use super::interface::RefinementsServicePort;
use super::types::Declared;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;

/// What a declaration is in Rust's own words: text that leaves the engine.
#[must_use = "discarding the returned value drops computed data"]
fn refinement_name(declared: Declared) -> NameText<'static> {
    NameText::from(match declared {
        Declared::Function => super::constants::FUNCTION,
        Declared::Struct => super::constants::STRUCT,
        Declared::Enum => super::constants::ENUM,
        Declared::Trait => super::constants::TRAIT,
        Declared::Variable => super::constants::VARIABLE,
        Declared::Const => super::constants::CONST,
        Declared::Static => super::constants::STATIC,
        Declared::Module => super::constants::MODULE,
        Declared::TypeAlias => super::constants::TYPE_ALIAS,
        Declared::Union => super::constants::UNION,
        Declared::MacroRules => super::constants::MACRO_RULES,
        Declared::Macro => super::constants::MACRO,
        Declared::Method => super::constants::METHOD,
        Declared::AssociatedFunction => super::constants::ASSOCIATED_FUNCTION,
        Declared::Variant => super::constants::VARIANT,
        Declared::Field => super::constants::FIELD,
        Declared::TupleField => super::constants::TUPLE_FIELD,
        Declared::TypeParameter => super::constants::TYPE_PARAMETER,
        Declared::LifetimeParameter => super::constants::LIFETIME_PARAMETER,
        Declared::ConstParameter => super::constants::CONST_PARAMETER,
        Declared::Use => super::constants::USE,
        Declared::ExternCrate => super::constants::EXTERN_CRATE,
        Declared::Implementation => super::constants::IMPLEMENTATION,
        Declared::Label => super::constants::LABEL,
    })
}

/// Resolve each declaration through its writer's worker.
#[derive(Clone, Debug)]
pub(super) struct RefinementsService<I> {
    /// The worker selected at the composition root.
    instruments: I,
}

impl<I: Instruments> RefinementsService<I> {
    /// Bind the recorder once at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> RefinementsServicePort for RefinementsService<I> {
    type Instruments = I;

    #[inline]
    fn refinement_name(&self, declared: Declared) -> NameText<'static> {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RefinementsService.refinement_name)
            )),
            || refinement_name(declared),
        )
    }
}
