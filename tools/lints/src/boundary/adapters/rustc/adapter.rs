use clippy_config::types::{DisallowedPath, create_disallowed_map};
use clippy_utils::diagnostics::span_lint;
use clippy_utils::paths::PathNS;
use rustc_data_structures::fx::{FxHashMap, FxHashSet};
use rustc_hir::def::DefKind;
use rustc_hir::def_id::{DefId, DefIdMap, LocalDefId};
use rustc_hir::{ImplItem, ImplItemKind, Item, ItemKind, PrimTy, TraitItem, TraitItemKind};
use rustc_lint::{LateContext, LateLintPass};
use rustc_middle::ty::{self, Ty, TyCtxt, TypeVisitableExt, TypingEnv};
use rustc_span::{Span, sym};
use serde::Deserialize as _;
use serde::de::IntoDeserializer as _;

use crate::boundary::types::{BoundarySite, REPRESENTATIONS};

const INTERFACE_MODULE: &str = "interface";
/// The suffixes of a trait that crosses a boundary: the retired `Interface` of the crates not yet moved, and the `Port` and `UseCase` of the parts.
const INTERFACE_SUFFIXES: [&str; 3] = ["Interface", "Port", "UseCase"];

rustc_session::declare_lint! {
    pub NOMINAL_BOUNDARY_TYPE,
    Forbid,
    "a compiler-resolved interface boundary exposes a configured representation type"
}
rustc_session::declare_lint! {
    pub UNPROVEN_BOUNDARY_TYPE,
    Forbid,
    "a concrete interface implementation has an unproven boundary type"
}

pub(crate) struct BoundaryRustcAdapter {
    definitions: DefIdMap<(&'static str, &'static DisallowedPath)>,
    primitives: FxHashMap<PrimTy, (&'static str, &'static DisallowedPath)>,
}

rustc_session::impl_lint_pass!(BoundaryRustcAdapter => [NOMINAL_BOUNDARY_TYPE, UNPROVEN_BOUNDARY_TYPE]);

impl BoundaryRustcAdapter {
    pub(crate) fn new(context: TyCtxt<'_>) -> Self {
        let names = [
            NOMINAL_BOUNDARY_TYPE.name_lower(),
            UNPROVEN_BOUNDARY_TYPE.name_lower(),
        ];
        if context
            .sess
            .opts
            .lint_cap
            .is_some_and(|level| !level.is_error())
            || context.sess.opts.lint_opts.iter().any(|(name, level)| {
                names.contains(&name.replace('-', "_"))
                    && *level != rustc_session::lint::Level::Forbid
            })
        {
            context
                .sess
                .dcx()
                .err("nominal checking requires unweakened native lint levels");
        }
        let policy: Vec<DisallowedPath> = REPRESENTATIONS
            .iter()
            .filter_map(|path| {
                DisallowedPath::deserialize(path.into_deserializer())
                    .map_err(|error: serde::de::value::Error| {
                        context.sess.dcx().err(format!(
                            "nominal policy entry `{path}` is malformed: {error}"
                        ));
                    })
                    .ok()
            })
            .collect();
        let policy: &'static [DisallowedPath] = Vec::leak(policy);
        let (definitions, primitives) = create_disallowed_map(
            context,
            policy,
            PathNS::Type,
            |kind| matches!(kind, DefKind::Struct | DefKind::Enum | DefKind::Union),
            "type",
            true,
        );
        for entry in policy {
            if !definitions
                .items()
                .any(|(_, (name, _))| *name == entry.path())
                && !primitives.values().any(|(name, _)| *name == entry.path())
            {
                context.sess.dcx().err(format!(
                    "nominal policy entry `{}` must resolve to a primitive or nominal type definition in this crate",
                    entry.path()
                ));
            }
        }
        Self {
            definitions,
            primitives,
        }
    }

    pub(crate) fn selected(context: TyCtxt<'_>, owner: DefId) -> bool {
        context.def_kind(owner) == DefKind::Trait
            && context.def_kind(context.parent(owner)) == DefKind::Mod
            && context.item_name(context.parent(owner)).as_str() == INTERFACE_MODULE
            && INTERFACE_SUFFIXES
                .iter()
                .any(|suffix| context.item_name(owner).as_str().ends_with(suffix))
    }

    fn implementation(context: TyCtxt<'_>, owner: LocalDefId) -> bool {
        matches!(context.def_kind(owner), DefKind::Impl { of_trait: true })
            && Self::selected(
                context,
                context
                    .impl_trait_ref(owner)
                    .instantiate_identity()
                    .skip_norm_wip()
                    .def_id,
            )
    }

    fn signature<'tcx>(
        &self,
        context: &LateContext<'tcx>,
        owner: LocalDefId,
        span: Span,
        site: BoundarySite,
    ) {
        let signature = context.tcx.instantiate_bound_regions_with_erased(
            context
                .tcx
                .fn_sig(owner)
                .instantiate_identity()
                .skip_norm_wip(),
        );
        let inputs = if context.tcx.associated_item(owner).is_method() {
            &signature.inputs()[1..]
        } else {
            signature.inputs()
        };
        for value in inputs
            .iter()
            .copied()
            .chain(std::iter::once(signature.output()))
        {
            self.check(context, owner, span, value, site);
        }
    }

    fn impl_self_ty<'tcx>(context: TyCtxt<'tcx>, owner: LocalDefId) -> Option<Ty<'tcx>> {
        let implementation = context.impl_of_assoc(owner.to_def_id())?;
        let self_ty = context
            .type_of(implementation)
            .instantiate_identity()
            .skip_norm_wip();
        context
            .try_normalize_erasing_regions(
                TypingEnv::non_body_analysis(context, implementation),
                ty::Unnormalized::new_wip(self_ty),
            )
            .ok()
    }

    fn is_impl_trait_param<'tcx>(context: TyCtxt<'tcx>, owner: DefId, value: Ty<'tcx>) -> bool {
        let implementation = match context.def_kind(owner) {
            DefKind::Impl { of_trait: true } => owner,
            _ => match context.impl_of_assoc(owner) {
                Some(imp) if matches!(context.def_kind(imp), DefKind::Impl { of_trait: true }) => {
                    imp
                }
                _ => return false,
            },
        };
        let trait_ref = context
            .impl_trait_ref(implementation)
            .instantiate_identity()
            .skip_norm_wip();
        if !Self::selected_nominal_trait(context, trait_ref.def_id) {
            return false;
        }
        trait_ref
            .args
            .types()
            .skip(1)
            .any(|argument| argument == value)
    }

    fn selected_nominal_trait(context: TyCtxt<'_>, trait_id: DefId) -> bool {
        Self::selected(context, trait_id) && !context.trait_def(trait_id).has_auto_impl
    }

    fn is_method_param(context: TyCtxt<'_>, owner: DefId, parameter: ty::ParamTy) -> bool {
        context.impl_of_assoc(owner).is_some()
            && parameter.index
                >= u32::try_from(context.generics_of(owner).parent_count).unwrap_or(u32::MAX)
    }

    fn nominal_type<'tcx>(
        &self,
        context: TyCtxt<'tcx>,
        owner: DefId,
        value: Ty<'tcx>,
        site: BoundarySite,
        visiting: &mut FxHashSet<DefId>,
        visiting_params: &mut FxHashSet<(DefId, Ty<'tcx>)>,
    ) -> bool {
        let Ok(value) = context.try_normalize_erasing_regions(
            TypingEnv::non_body_analysis(context, owner),
            ty::Unnormalized::new_wip(value),
        ) else {
            return false;
        };
        match value.kind() {
            ty::Adt(definition, arguments) => {
                !self.definitions.contains_key(&definition.did())
                    && (matches!(site, BoundarySite::Receiver)
                        || owner.as_local().is_some_and(|local| {
                            matches!(site, BoundarySite::Implementation)
                                && Self::impl_self_ty(context, local) == Some(value)
                        })
                        || arguments.types().all(|argument| {
                            self.nominal_type(
                                context,
                                owner,
                                argument,
                                site,
                                visiting,
                                visiting_params,
                            )
                        }))
            }
            ty::Ref(_, element, _) => match element.kind() {
                ty::Slice(inner) => {
                    self.nominal_type(context, owner, *inner, site, visiting, visiting_params)
                }
                _ => self.nominal_type(context, owner, *element, site, visiting, visiting_params),
            },
            ty::Tuple(elements) => {
                !matches!(site, BoundarySite::Receiver)
                    && elements.iter().all(|element| {
                        self.nominal_type(context, owner, element, site, visiting, visiting_params)
                    })
            }
            ty::Never => !matches!(site, BoundarySite::Receiver),
            ty::Param(parameter) => {
                (matches!(site, BoundarySite::Implementation)
                    && (Self::is_method_param(context, owner, *parameter)
                        || Self::is_impl_trait_param(context, owner, value)))
                    || self.nominal_param(context, owner, value, site, visiting, visiting_params)
            }
            ty::Alias(
                alias @ ty::AliasTy {
                    kind: ty::Projection { def_id },
                    ..
                },
            ) if !matches!(site, BoundarySite::Receiver)
                && !context.is_impl_trait_in_trait(*def_id)
                && context
                    .trait_of_assoc(*def_id)
                    .is_some_and(|trait_id| Self::selected(context, trait_id)) =>
            {
                alias.args.types().all(|argument| {
                    self.nominal_type(context, owner, argument, site, visiting, visiting_params)
                })
            }
            _ => false,
        }
    }

    fn nominal_param<'tcx>(
        &self,
        context: TyCtxt<'tcx>,
        owner: DefId,
        value: Ty<'tcx>,
        site: BoundarySite,
        visiting: &mut FxHashSet<DefId>,
        visiting_params: &mut FxHashSet<(DefId, Ty<'tcx>)>,
    ) -> bool {
        if !visiting_params.insert((owner, value)) {
            return false;
        }
        let sized = value.is_sized(context, TypingEnv::non_body_analysis(context, owner));
        let bounds = context.param_env(owner).caller_bounds();
        let deref_trait = context.lang_items().deref_trait();
        let deref_target = context.lang_items().deref_target();
        let fn_once_trait = context.lang_items().fn_once_trait();
        let fn_once_output = context.lang_items().fn_once_output();
        let result = bounds.iter().any(|clause| {
            let Some(bound) = clause.as_trait_clause() else {
                return false;
            };
            let bound = context.instantiate_bound_regions_with_erased(bound);
            let trait_id = bound.trait_ref.def_id;
            if bound.polarity != ty::PredicatePolarity::Positive
                || context.erase_and_anonymize_regions(bound.trait_ref.self_ty()) != value
            {
                return false;
            }
            // A selected non-auto interface trait enforces nominal receivers on every impl.
            if Self::selected_nominal_trait(context, trait_id) {
                return true;
            }
            // Smart pointers dereferencing to a proven-nominal target (`Deref<Target = Port>`):
            // `String` derefs to `str` and `Vec<T>` derefs to `[T]`, both rejected by `nominal_type`.
            if !matches!(site, BoundarySite::Receiver) && Some(trait_id) == deref_trait {
                return bounds.iter().any(|candidate| {
                    let ty::ClauseKind::Projection(projection) =
                        context.instantiate_bound_regions_with_erased(candidate.kind())
                    else {
                        return false;
                    };
                    Some(projection.projection_term.def_id()) == deref_target
                        && context.erase_and_anonymize_regions(projection.projection_term.self_ty())
                            == value
                        && projection.term.as_type().is_some_and(|target| {
                            self.nominal_type(
                                context,
                                owner,
                                target,
                                site,
                                visiting,
                                visiting_params,
                            )
                        })
                });
            }
            // Callable bounds (`FnOnce`/`FnMut`/`Fn`) whose input tuple and output type are both
            // proven nominal: none of the 27 disallowed representation types implement `FnOnce`.
            if Some(trait_id) == fn_once_trait {
                let Some(args_tuple) = bound.trait_ref.args.types().nth(1) else {
                    return false;
                };
                let args_ok = self.nominal_type(
                    context,
                    owner,
                    args_tuple,
                    BoundarySite::Implementation,
                    visiting,
                    visiting_params,
                );
                return args_ok
                    && bounds.iter().any(|candidate| {
                        let ty::ClauseKind::Projection(projection) =
                            context.instantiate_bound_regions_with_erased(candidate.kind())
                        else {
                            return false;
                        };
                        Some(projection.projection_term.def_id()) == fn_once_output
                            && context
                                .erase_and_anonymize_regions(projection.projection_term.self_ty())
                                == value
                            && projection.term.as_type().is_some_and(|output| {
                                self.nominal_type(
                                    context,
                                    owner,
                                    output,
                                    BoundarySite::Implementation,
                                    visiting,
                                    visiting_params,
                                )
                            })
                    });
            }
            // Orphan rules close downstream implementations for single-parameter
            // non-std traits; inspect every visible impl, including blankets that
            // could admit primitives or disallowed representations.
            if !sized
                || context.trait_def(trait_id).has_auto_impl
                || context.generics_of(trait_id).count() != 1
                || (!trait_id.is_local()
                    && matches!(
                        context.crate_name(trait_id.krate).as_str(),
                        "core" | "alloc" | "std"
                    ))
                || !visiting.insert(trait_id)
            {
                return false;
            }
            let implementations = context.trait_impls_of(trait_id);
            let nominal = implementations
                .blanket_impls()
                .iter()
                .chain(implementations.non_blanket_impls().values().flatten())
                .all(|&implementation| {
                    let impl_ty = context
                        .type_of(implementation)
                        .instantiate_identity()
                        .skip_norm_wip();
                    self.nominal_type(
                        context,
                        implementation,
                        impl_ty,
                        site,
                        visiting,
                        visiting_params,
                    )
                });
            visiting.remove(&trait_id);
            nominal
        });
        visiting_params.remove(&(owner, value));
        result
    }

    fn check_opaque<'tcx>(
        &self,
        context: &LateContext<'tcx>,
        owner: LocalDefId,
        span: Span,
        value: Ty<'tcx>,
        def_id: DefId,
        args: ty::GenericArgsRef<'tcx>,
        site: BoundarySite,
        visiting_opaques: &mut FxHashSet<DefId>,
    ) {
        if !visiting_opaques.insert(def_id) {
            return;
        }
        let fn_once_trait = context.tcx.lang_items().fn_once_trait();
        let fn_once_output = context.tcx.lang_items().fn_once_output();
        let mut has_selected_bound = false;
        let mut has_iterator_bound = false;
        let mut has_iterator_item = false;
        let mut has_fn_once_bound = false;
        let mut has_fn_once_output = false;
        for clause in context
            .tcx
            .item_bounds(def_id)
            .instantiate(context.tcx, args)
            .skip_norm_wip()
        {
            match context
                .tcx
                .instantiate_bound_regions_with_erased(clause.kind())
            {
                ty::ClauseKind::Trait(predicate)
                    if predicate.polarity == ty::PredicatePolarity::Positive
                        && context
                            .tcx
                            .erase_and_anonymize_regions(predicate.trait_ref.self_ty())
                            == value =>
                {
                    let trait_id = predicate.trait_ref.def_id;
                    if Self::selected_nominal_trait(context.tcx, trait_id) {
                        has_selected_bound = true;
                    }
                    if context.tcx.is_diagnostic_item(sym::Iterator, trait_id) {
                        has_iterator_bound = true;
                    }
                    if Some(trait_id) == fn_once_trait {
                        has_fn_once_bound = true;
                    }
                    for argument in predicate.trait_ref.args.types().skip(1) {
                        self.check_inner(context, owner, span, argument, site, visiting_opaques);
                    }
                }
                ty::ClauseKind::Projection(projection)
                    if context
                        .tcx
                        .erase_and_anonymize_regions(projection.projection_term.self_ty())
                        == value =>
                {
                    let assoc_def_id = projection.projection_term.def_id();
                    if context
                        .tcx
                        .trait_of_assoc(assoc_def_id)
                        .is_some_and(|trait_id| {
                            context.tcx.is_diagnostic_item(sym::Iterator, trait_id)
                        })
                    {
                        has_iterator_item = true;
                    }
                    if Some(assoc_def_id) == fn_once_output {
                        has_fn_once_output = true;
                    }
                    for argument in projection.projection_term.args.types().skip(1) {
                        self.check_inner(context, owner, span, argument, site, visiting_opaques);
                    }
                    if let Some(element) = projection.term.as_type() {
                        self.check_inner(context, owner, span, element, site, visiting_opaques);
                    }
                }
                _ => {}
            }
        }
        visiting_opaques.remove(&def_id);
        let proven_nominal = has_selected_bound
            || (has_iterator_bound && has_iterator_item)
            || (has_fn_once_bound && has_fn_once_output);
        if !proven_nominal {
            span_lint(
                context,
                UNPROVEN_BOUNDARY_TYPE,
                span,
                format!("cannot establish a nominal implementation boundary for `{value}`"),
            );
        }
    }

    fn check<'tcx>(
        &self,
        context: &LateContext<'tcx>,
        owner: LocalDefId,
        span: Span,
        value: Ty<'tcx>,
        site: BoundarySite,
    ) {
        self.check_inner(context, owner, span, value, site, &mut FxHashSet::default());
    }

    fn check_inner<'tcx>(
        &self,
        context: &LateContext<'tcx>,
        owner: LocalDefId,
        span: Span,
        value: Ty<'tcx>,
        site: BoundarySite,
        visiting_opaques: &mut FxHashSet<DefId>,
    ) {
        let environment = TypingEnv::non_body_analysis(context.tcx, owner);
        let Ok(value) = context
            .tcx
            .try_normalize_erasing_regions(environment, ty::Unnormalized::new_wip(value))
        else {
            span_lint(
                context,
                UNPROVEN_BOUNDARY_TYPE,
                span,
                "compiler normalization could not establish the interface boundary type",
            );
            return;
        };
        let primitive = match value.kind() {
            ty::Bool => Some(PrimTy::Bool),
            ty::Char => Some(PrimTy::Char),
            ty::Str => Some(PrimTy::Str),
            ty::Int(kind) => Some(PrimTy::Int(*kind)),
            ty::Uint(kind) => Some(PrimTy::Uint(*kind)),
            ty::Float(kind) => Some(PrimTy::Float(*kind)),
            _ => None,
        };
        if let Some(primitive) = primitive {
            if let Some((name, _)) = self.primitives.get(&primitive) {
                span_lint(
                    context,
                    NOMINAL_BOUNDARY_TYPE,
                    span,
                    format!("interface boundary resolves to disallowed type `{name}`"),
                );
            }
            return;
        }
        match value.kind() {
            ty::Adt(definition, arguments) => {
                if let Some((name, _)) = self.definitions.get(&definition.did()) {
                    span_lint(
                        context,
                        NOMINAL_BOUNDARY_TYPE,
                        span,
                        format!("interface boundary resolves to disallowed type `{name}`"),
                    );
                } else if !matches!(site, BoundarySite::Receiver)
                    && !(matches!(site, BoundarySite::Implementation)
                        && Self::impl_self_ty(context.tcx, owner) == Some(value))
                {
                    for argument in arguments.types() {
                        self.check_inner(context, owner, span, argument, site, visiting_opaques);
                    }
                }
            }
            ty::Ref(_, element, _)
            | ty::RawPtr(element, _)
            | ty::Array(element, _)
            | ty::Slice(element) => {
                self.check_inner(context, owner, span, *element, site, visiting_opaques);
            }
            ty::Tuple(elements) => {
                for element in *elements {
                    self.check_inner(context, owner, span, element, site, visiting_opaques);
                }
            }
            ty::FnPtr(..) => {
                let signature = context
                    .tcx
                    .instantiate_bound_regions_with_erased(value.fn_sig(context.tcx));
                for element in signature.inputs_and_output {
                    self.check_inner(context, owner, span, element, site, visiting_opaques);
                }
            }
            ty::Dynamic(predicates, _) => {
                for predicate in predicates.iter() {
                    match context.tcx.instantiate_bound_regions_with_erased(predicate) {
                        ty::ExistentialPredicate::Trait(reference) => {
                            for argument in reference.args.types() {
                                self.check_inner(
                                    context,
                                    owner,
                                    span,
                                    argument,
                                    site,
                                    visiting_opaques,
                                );
                            }
                        }
                        ty::ExistentialPredicate::Projection(projection) => {
                            if let Some(element) = projection.term.as_type() {
                                self.check_inner(
                                    context,
                                    owner,
                                    span,
                                    element,
                                    site,
                                    visiting_opaques,
                                );
                            }
                        }
                        ty::ExistentialPredicate::AutoTrait(_) => {}
                    }
                }
            }
            ty::Never => {}
            ty::Param(_) if matches!(site, BoundarySite::Declaration) => {}
            // A parameter the implementing method declares itself repeats the
            // interface's own declaration: the boundary is the interface's, proven
            // there. An implementation-level parameter must carry a proven-nominal
            // bound (e.g., a selected port trait or an orphan-closed nominal trait).
            ty::Param(parameter)
                if matches!(site, BoundarySite::Implementation)
                    && (Self::is_method_param(context.tcx, owner.to_def_id(), *parameter)
                        || Self::is_impl_trait_param(context.tcx, owner.to_def_id(), value)
                        || self.nominal_param(
                            context.tcx,
                            owner.to_def_id(),
                            value,
                            site,
                            &mut FxHashSet::default(),
                            &mut FxHashSet::default(),
                        )) => {}
            ty::Param(_)
                if matches!(site, BoundarySite::Receiver)
                    && self.nominal_param(
                        context.tcx,
                        owner.to_def_id(),
                        value,
                        site,
                        &mut FxHashSet::default(),
                        &mut FxHashSet::default(),
                    ) => {}
            ty::Alias(alias)
                if !matches!(site, BoundarySite::Receiver)
                    && matches!(
                        alias.kind,
                        ty::Opaque { .. }
                            | ty::Projection { .. }
                                if matches!(alias.kind, ty::Opaque { .. })
                                    || context.tcx.is_impl_trait_in_trait(alias.kind.def_id())
                    ) =>
            {
                self.check_opaque(
                    context,
                    owner,
                    span,
                    value,
                    alias.kind.def_id(),
                    alias.args,
                    site,
                    visiting_opaques,
                );
            }
            ty::Alias(ty::AliasTy {
                kind: ty::Projection { def_id },
                ..
            }) if matches!(site, BoundarySite::Declaration)
                && value.has_param()
                && !context.tcx.is_impl_trait_in_trait(*def_id) => {}
            // On an implementation, an associated type projection is proven nominal
            // when it projects from a selected interface trait (whose impls are all
            // checked) or repeats a method-level generic projection from the trait
            // declaration, with all projection arguments checked recursively.
            ty::Alias(
                alias @ ty::AliasTy {
                    kind: ty::Projection { def_id },
                    ..
                },
            ) if matches!(site, BoundarySite::Implementation)
                && !context.tcx.is_impl_trait_in_trait(*def_id)
                && (context
                    .tcx
                    .trait_of_assoc(*def_id)
                    .is_some_and(|trait_id| Self::selected(context.tcx, trait_id))
                    || {
                        let parent_count =
                            u32::try_from(context.tcx.generics_of(owner).parent_count)
                                .unwrap_or(u32::MAX);
                        alias.args.types().any(|argument| {
                            argument.walk().any(|generic| {
                                matches!(
                                    generic.kind(),
                                    ty::GenericArgKind::Type(ty)
                                        if matches!(ty.kind(), ty::Param(param) if param.index >= parent_count)
                                )
                            })
                        })
                    }) =>
            {
                for argument in alias.args.types() {
                    self.check_inner(context, owner, span, argument, site, visiting_opaques);
                }
            }
            _ => span_lint(
                context,
                UNPROVEN_BOUNDARY_TYPE,
                span,
                format!("cannot establish a nominal implementation boundary for `{value}`"),
            ),
        }
    }
}

impl<'tcx> LateLintPass<'tcx> for BoundaryRustcAdapter {
    fn check_trait_item(&mut self, context: &LateContext<'tcx>, item: &'tcx TraitItem<'tcx>) {
        let owner = item.owner_id.def_id;
        if !Self::selected(context.tcx, context.tcx.parent(owner.to_def_id())) {
            return;
        }
        match item.kind {
            TraitItemKind::Fn(..) => {
                self.signature(context, owner, item.span, BoundarySite::Declaration)
            }
            TraitItemKind::Const(..) => self.check(
                context,
                owner,
                item.span,
                context
                    .tcx
                    .type_of(owner)
                    .instantiate_identity()
                    .skip_norm_wip(),
                BoundarySite::Declaration,
            ),
            TraitItemKind::Type(..) => {}
        }
    }

    fn check_item(&mut self, context: &LateContext<'tcx>, item: &'tcx Item<'tcx>) {
        if matches!(item.kind, ItemKind::Impl(..))
            && Self::implementation(context.tcx, item.owner_id.def_id)
        {
            self.check(
                context,
                item.owner_id.def_id,
                item.span,
                context
                    .tcx
                    .type_of(item.owner_id.def_id)
                    .instantiate_identity()
                    .skip_norm_wip(),
                BoundarySite::Receiver,
            );
        }
    }

    fn check_impl_item(&mut self, context: &LateContext<'tcx>, item: &'tcx ImplItem<'tcx>) {
        let owner = item.owner_id.def_id;
        let implementation = context
            .tcx
            .impl_of_assoc(owner.to_def_id())
            .expect("impl item owner");
        if !Self::implementation(context.tcx, implementation.expect_local()) {
            return;
        }
        match item.kind {
            ImplItemKind::Fn(..) => {
                self.signature(context, owner, item.span, BoundarySite::Implementation)
            }
            ImplItemKind::Type(..) | ImplItemKind::Const(..) => self.check(
                context,
                owner,
                item.span,
                context
                    .tcx
                    .type_of(owner)
                    .instantiate_identity()
                    .skip_norm_wip(),
                BoundarySite::Implementation,
            ),
        }
    }
}
