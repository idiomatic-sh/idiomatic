//! Strictly iterative value/binding/function/signature declaration parser (zero recursion).

use crate::arena;
use crate::constants::HS_CTX_PATTERN;
use crate::decl_data;
use crate::decl_data_con;
use crate::decl_frames::{
    HsDeclFrame, HsDeclPlacement, HsFuncHeadStage, HsMatchDelim, HsModuleLayoutState,
};
use crate::decl_head;
use crate::decl_header;
use crate::decl_match;
use crate::decl_special;
use crate::decl_types;
use crate::fields::HaskellField;
use crate::frames::{HsExprFrame, HsParenContext, HsPatFrame};
use crate::lex_tokens::HaskellLexKind;
use crate::pat;
use crate::schema::{HsDraftNodeId, HsOptionalTokPos, HsTokPos, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::ParseError;

/// Classification of the leading separator found at depth 0 of a non-keyword declaration.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum HsDeclHeadKind {
    /// Type signature (`ident (, ident)* :: type`).
    Signature,
    /// Value binding or function equation (`lhs = rhs` or `lhs | guards = rhs`).
    ValueOrFunc {
        /// Token index of the `=` or `|` separator.
        sep_idx: HsTokPos,
    },
    /// No `::`, `=`, or `|` before layout boundary / `;` — valid top-level TH splice if top-level.
    SpliceOrError,
}

/// Dispatch one module/declaration-related `HsDeclFrame`.
pub(crate) fn step_decl(
    parser: &mut HsParserState<'_>,
    frame: HsDeclFrame,
) -> Result<(), ParseError> {
    match frame {
        HsDeclFrame::ModuleRoot { root } => decl_header::module_root(parser, root),
        HsDeclFrame::ModuleImportsLoop {
            root,
            imports,
            layout_state,
        } => decl_header::module_imports_loop(parser, root, imports, layout_state),
        HsDeclFrame::ModuleDeclsLoop {
            decls,
            layout_state,
        } => module_decls_loop(parser, decls, layout_state),
        HsDeclFrame::StartDecl {
            parent,
            child_field,
            placement,
        } => start_decl(parser, parent, child_field, placement),
        HsDeclFrame::DeclBlockLoop {
            container,
            child_field,
            placement,
        } => decl_block_loop(parser, container, child_field, placement),
        HsDeclFrame::DeclAfterSigType { sig } => decl_head::decl_after_sig_type(parser, sig),
        HsDeclFrame::FuncPatternsLoop { func, pats, stage } => {
            func_patterns_loop(parser, func, pats, stage)
        }
        HsDeclFrame::FuncAttachLhsPat { func } => func_attach_lhs_pat(parser, func),
        HsDeclFrame::FuncAppendPat { pats } => func_append_pat(parser, pats),
        HsDeclFrame::BindAfterLhsPat { bind } => bind_after_lhs_pat(parser, bind),
        HsDeclFrame::MatchesAndWhere { owner, delim } => {
            decl_match::matches_and_where(parser, owner, delim)
        }
        HsDeclFrame::MatchBranchLoop { owner, delim } => {
            decl_match::match_branch_loop(parser, owner, delim)
        }
        HsDeclFrame::GuardsLoop {
            guards,
            match_node,
            delim,
        } => decl_match::guards_loop(parser, guards, match_node, delim),
        HsDeclFrame::PatGuardAfterPat { guards, pat_guard } => {
            decl_match::pat_guard_after_pat(parser, guards, pat_guard)
        }
        HsDeclFrame::GuardItemDone { guards, pat_guard } => {
            decl_match::guard_item_done(parser, guards, pat_guard)
        }
        HsDeclFrame::MatchAfterRhs { match_node, owner } => {
            decl_match::match_after_rhs(parser, match_node, owner)
        }
        HsDeclFrame::OptionalWhere { owner } => decl_match::optional_where(parser, owner),
        HsDeclFrame::FinishWhere { owner, binds } => decl_match::finish_where(parser, owner, binds),
        HsDeclFrame::FinishTopSplice { splice } => finish_top_splice(parser, splice),
        other @ (HsDeclFrame::FinishTypeSynonym { .. }
        | HsDeclFrame::FinishBlockDecl { .. }
        | HsDeclFrame::AttachDeclType { .. }
        | HsDeclFrame::DataHeadAfterContext { .. }
        | HsDeclFrame::DataHeadAttachConstraint { .. }
        | HsDeclFrame::DataConLoop { .. }
        | HsDeclFrame::DataConAfterOne { .. }
        | HsDeclFrame::FinishNewtypeCon { .. }
        | HsDeclFrame::DataConAttachConstraint { .. }
        | HsDeclFrame::DataConBody { .. }
        | HsDeclFrame::RecordConFieldsLoop { .. }
        | HsDeclFrame::RecordConFieldAfterType { .. }
        | HsDeclFrame::PrefixConArgsLoop { .. }
        | HsDeclFrame::PrefixConAppendArg { .. }
        | HsDeclFrame::InfixConAfterLhs { .. }
        | HsDeclFrame::InfixConAfterRhs { .. }
        | HsDeclFrame::GadtConsLoop { .. }
        | HsDeclFrame::GadtRecordAfterFields { .. }
        | HsDeclFrame::DerivingLoop { .. }
        | HsDeclFrame::DerivingAfterClasses { .. }
        | HsDeclFrame::DerivingAfterVia { .. }
        | HsDeclFrame::TypeInstanceAfterLhs { .. }
        | HsDeclFrame::TypeFamilyEqsLoop { .. }
        | HsDeclFrame::TypeFamilyEqAfterLhs { .. }
        | HsDeclFrame::ClassOrInstContextLoop { .. }
        | HsDeclFrame::ClassOrInstAfterConstraint { .. }
        | HsDeclFrame::ClassOrInstHeadArgsLoop { .. }
        | HsDeclFrame::DefaultTypesLoop { .. }
        | HsDeclFrame::StandaloneDerivingAfterVia { .. }
        | HsDeclFrame::ForeignAfterType { .. }) => step_type_and_data_decl(parser, other),
    }
}

/// Dispatch data, GADT, deriving, type-family, class, instance, and special declaration frames.
pub(super) fn step_type_and_data_decl(
    parser: &mut HsParserState<'_>,
    frame: HsDeclFrame,
) -> Result<(), ParseError> {
    match frame {
        HsDeclFrame::FinishTypeSynonym { syn } => decl_types::finish_type_synonym(parser, syn),
        HsDeclFrame::FinishBlockDecl { decl, body } => {
            decl_types::finish_block_decl(parser, decl, body)
        }
        HsDeclFrame::AttachDeclType { decl, field } => {
            decl_types::attach_decl_type(parser, decl, field)
        }
        HsDeclFrame::DataHeadAfterContext { decl, flavor } => {
            decl_data::data_head_after_context(parser, decl, flavor)
        }
        HsDeclFrame::DataHeadAttachConstraint { decl } => {
            decl_data::data_head_attach_constraint(parser, decl)
        }
        HsDeclFrame::DataConLoop { decl, cons } => decl_data::data_con_loop(parser, decl, cons),
        HsDeclFrame::DataConAfterOne { decl, cons } => {
            decl_data::data_con_after_one(parser, decl, cons)
        }
        HsDeclFrame::FinishNewtypeCon { decl } => decl_data::finish_newtype_con(parser, decl),
        HsDeclFrame::DataConAttachConstraint { dc } => {
            decl_data_con::data_con_attach_constraint(parser, dc)
        }
        HsDeclFrame::DataConBody { dc } => decl_data_con::data_con_body(parser, dc),
        HsDeclFrame::RecordConFieldsLoop { rec, fields } => {
            decl_data_con::record_con_fields_loop(parser, rec, fields)
        }
        HsDeclFrame::RecordConFieldAfterType { field_decl } => {
            decl_data_con::record_con_field_after_type(parser, field_decl)
        }
        HsDeclFrame::PrefixConArgsLoop { prefix } => {
            decl_data_con::prefix_con_args_loop(parser, prefix);
            Ok(())
        }
        HsDeclFrame::PrefixConAppendArg { prefix } => {
            decl_data_con::prefix_con_append_arg(parser, prefix)
        }
        HsDeclFrame::InfixConAfterLhs { inf } => decl_data_con::infix_con_after_lhs(parser, inf),
        HsDeclFrame::InfixConAfterRhs { inf } => decl_data_con::infix_con_after_rhs(parser, inf),
        HsDeclFrame::GadtConsLoop { decl, gcons } => decl_data::gadt_cons_loop(parser, decl, gcons),
        HsDeclFrame::GadtRecordAfterFields { gc } => {
            decl_data::gadt_record_after_fields(parser, gc)
        }
        HsDeclFrame::DerivingLoop { decl } => decl_data_con::deriving_loop(parser, decl),
        HsDeclFrame::DerivingAfterClasses { decl, der } => {
            decl_data_con::deriving_after_classes(parser, decl, der)
        }
        HsDeclFrame::DerivingAfterVia { decl, der, via } => {
            decl_data_con::deriving_after_via(parser, decl, der, via)
        }
        HsDeclFrame::TypeInstanceAfterLhs { node } => {
            decl_special::type_instance_after_lhs(parser, node)
        }
        HsDeclFrame::TypeFamilyEqsLoop { node, eqs } => {
            decl_special::type_family_eqs_loop(parser, node, eqs)
        }
        HsDeclFrame::TypeFamilyEqAfterLhs { eq } => {
            decl_special::type_family_eq_after_lhs(parser, eq)
        }
        HsDeclFrame::ClassOrInstContextLoop { decl, kind } => {
            decl_types::class_or_inst_context_loop(parser, decl, kind)
        }
        HsDeclFrame::ClassOrInstAfterConstraint { decl } => {
            decl_types::class_or_inst_after_constraint(parser, decl)
        }
        HsDeclFrame::ClassOrInstHeadArgsLoop { decl, kind } => {
            decl_types::class_or_inst_head_args_loop(parser, decl, kind)
        }
        HsDeclFrame::DefaultTypesLoop { decl } => decl_special::default_types_loop(parser, decl),
        HsDeclFrame::StandaloneDerivingAfterVia { decl, via } => {
            decl_special::standalone_deriving_after_via(parser, decl, via)
        }
        HsDeclFrame::ForeignAfterType { decl, sig } => {
            decl_special::foreign_after_type(parser, decl, sig)
        }
        HsDeclFrame::ModuleRoot { .. }
        | HsDeclFrame::ModuleImportsLoop { .. }
        | HsDeclFrame::ModuleDeclsLoop { .. }
        | HsDeclFrame::StartDecl { .. }
        | HsDeclFrame::DeclBlockLoop { .. }
        | HsDeclFrame::DeclAfterSigType { .. }
        | HsDeclFrame::FuncPatternsLoop { .. }
        | HsDeclFrame::FuncAttachLhsPat { .. }
        | HsDeclFrame::FuncAppendPat { .. }
        | HsDeclFrame::BindAfterLhsPat { .. }
        | HsDeclFrame::MatchesAndWhere { .. }
        | HsDeclFrame::MatchBranchLoop { .. }
        | HsDeclFrame::GuardsLoop { .. }
        | HsDeclFrame::PatGuardAfterPat { .. }
        | HsDeclFrame::GuardItemDone { .. }
        | HsDeclFrame::MatchAfterRhs { .. }
        | HsDeclFrame::OptionalWhere { .. }
        | HsDeclFrame::FinishWhere { .. }
        | HsDeclFrame::FinishTopSplice { .. } => Err(parser.error_here()),
    }
}

/// Loop top-level declarations inside `HaskellNodeKind::Declarations` until EOF or closing `}`.
pub(super) fn module_decls_loop(
    parser: &mut HsParserState<'_>,
    decls: HsDraftNodeId,
    layout_state: HsModuleLayoutState,
) -> Result<(), ParseError> {
    parser.eat_semis();
    if parser.at_block_end() == HaskellFlag::Yes {
        if layout_state == HsModuleLayoutState::Open {
            let end = parser.close_layout()?;
            arena::expand_end(parser.draft, decls, end)?;
        }
        return Ok(());
    }
    parser.push_decl(HsDeclFrame::ModuleDeclsLoop {
        decls,
        layout_state,
    });
    parser.push_decl(HsDeclFrame::StartDecl {
        parent: decls,
        child_field: HaskellField::None,
        placement: HsDeclPlacement::TopLevel,
    });
    Ok(())
}

/// Loop declarations inside `LocalBinds`, `ClassDeclarations`, or `InstanceDeclarations`.
pub(super) fn decl_block_loop(
    parser: &mut HsParserState<'_>,
    container: HsDraftNodeId,
    child_field: HaskellField,
    placement: HsDeclPlacement,
) -> Result<(), ParseError> {
    parser.eat_semis();
    if parser.at_block_end() == HaskellFlag::Yes {
        let end = parser.close_layout()?;
        arena::expand_end(parser.draft, container, end)?;
        return Ok(());
    }
    parser.push_decl(HsDeclFrame::DeclBlockLoop {
        container,
        child_field,
        placement,
    });
    parser.push_decl(HsDeclFrame::StartDecl {
        parent: container,
        child_field,
        placement,
    });
    Ok(())
}

/// Scan ahead at depth 0 within the current declaration to classify `Signature`, `Function`/`Bind`, or `TopSplice`.
fn classify_decl_head(parser: &HsParserState<'_>) -> HsDeclHeadKind {
    let col = parser.active_implicit_col();
    let mut idx = parser.pos;
    let mut saw_double_colon = HaskellFlag::No;
    while idx.0 < parser.tokens.len() {
        let tok = parser.tok_at(idx);
        if idx.0 > parser.pos.0
            && col.0 > 0_u32
            && tok.is_line_start() == HaskellFlag::Yes
            && tok.col.0 <= col.0
        {
            break;
        }
        if matches!(
            tok.kind,
            HaskellLexKind::LParen
                | HaskellLexKind::LBracket
                | HaskellLexKind::LBrace
                | HaskellLexKind::LUnboxed
        ) {
            idx = parser.skip_delim_at(idx);
            continue;
        }
        if tok.kind == HaskellLexKind::DoubleColon {
            saw_double_colon = HaskellFlag::Yes;
        } else if matches!(tok.kind, HaskellLexKind::Equals | HaskellLexKind::Pipe) {
            return HsDeclHeadKind::ValueOrFunc { sep_idx: idx };
        } else if matches!(
            tok.kind,
            HaskellLexKind::Semicolon
                | HaskellLexKind::Eof
                | HaskellLexKind::RBrace
                | HaskellLexKind::KwIn
        ) {
            break;
        } else {
            // Continue scanning LHS tokens.
        }
        idx = idx.add_one();
    }
    if saw_double_colon == HaskellFlag::Yes {
        HsDeclHeadKind::Signature
    } else {
        HsDeclHeadKind::SpliceOrError
    }
}

/// Parse one Haskell declaration and append it to `parent` with `child_field`.
pub(super) fn start_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
    placement: HsDeclPlacement,
) -> Result<(), ParseError> {
    let tok = parser.cur();

    if tok.kind == HaskellLexKind::Pragma {
        let pragma = parser.bump();
        let node = parser.alloc(
            HaskellNodeKind::Pragma,
            HaskellField::None,
            pragma.start,
            pragma.end,
        )?;
        return arena::append_child(parser.draft, parent, node, child_field);
    }

    if matches!(
        tok.kind,
        HaskellLexKind::KwData
            | HaskellLexKind::KwNewtype
            | HaskellLexKind::KwType
            | HaskellLexKind::KwClass
            | HaskellLexKind::KwInstance
            | HaskellLexKind::KwDeriving
            | HaskellLexKind::KwDefault
            | HaskellLexKind::KwInfix
            | HaskellLexKind::KwInfixl
            | HaskellLexKind::KwInfixr
            | HaskellLexKind::KwForeign
    ) {
        return decl_types::parse_keyword_decl(parser, parent, child_field);
    }

    if parser.is_contextual(KeywordName(HS_CTX_PATTERN))? == HaskellFlag::Yes
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            HaskellLexKind::ConId | HaskellLexKind::LParen | HaskellLexKind::VarId
        )
        && decl_types::looks_like_pattern_synonym(parser) == HaskellFlag::Yes
    {
        return decl_types::parse_pattern_synonym(parser, parent, child_field);
    }

    if placement == HsDeclPlacement::TopLevel && tok.kind == HaskellLexKind::Dollar {
        let splice = parser.alloc(
            HaskellNodeKind::TopSplice,
            HaskellField::None,
            tok.start,
            tok.end,
        )?;
        arena::append_child(parser.draft, parent, splice, child_field)?;
        parser.push_decl(HsDeclFrame::FinishTopSplice { splice });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }

    match classify_decl_head(parser) {
        HsDeclHeadKind::Signature => decl_head::parse_signature_decl(parser, parent, child_field),
        HsDeclHeadKind::ValueOrFunc { sep_idx } => {
            parse_value_or_func_decl(parser, parent, child_field, sep_idx)
        }
        HsDeclHeadKind::SpliceOrError => {
            if placement == HsDeclPlacement::TopLevel
                && can_start_top_splice(parser) == HaskellFlag::Yes
            {
                let splice = parser.alloc(
                    HaskellNodeKind::TopSplice,
                    HaskellField::None,
                    tok.start,
                    tok.end,
                )?;
                arena::append_child(parser.draft, parent, splice, child_field)?;
                parser.push_decl(HsDeclFrame::FinishTopSplice { splice });
                parser.push_expr(HsExprFrame::StartExpr {
                    paren_ctx: HsParenContext::Plain,
                });
                return Ok(());
            }
            Err(parser.error_here())
        }
    }
}

/// Whether `parser.pos` can start a bare top-level Template Haskell splice (e.g. `makeLenses ''Foo`).
fn can_start_top_splice(parser: &HsParserState<'_>) -> HaskellFlag {
    if matches!(
        parser.cur().kind,
        HaskellLexKind::VarId
            | HaskellLexKind::ConId
            | HaskellLexKind::LParen
            | HaskellLexKind::Quasiquote
            | HaskellLexKind::Dollar
    ) {
        HaskellFlag::Yes
    } else {
        HaskellFlag::No
    }
}

/// Finalize `HaskellNodeKind::TopSplice` after its expression completes.
pub(super) fn finish_top_splice(
    parser: &mut HsParserState<'_>,
    splice: HsDraftNodeId,
) -> Result<(), ParseError> {
    let expr = parser.take_result()?;
    parser.attach(splice, expr, HaskellField::Expression)
}

/// Check if `start_idx..sep_idx` has a top-level infix variable operator (`a +++ b = ...` or ``a `f` b = ...``).
fn find_infix_func_op(
    parser: &HsParserState<'_>,
    start_idx: HsTokPos,
    sep_idx: HsTokPos,
) -> HsOptionalTokPos {
    let mut idx = start_idx;
    while idx.0 < sep_idx.0 {
        let qual_segs = parser.count_qual_prefix_at(idx);
        if qual_segs.0 > 0_usize {
            idx = idx
                .add(HsTokPos(qual_segs.0.saturating_mul(2_usize)))
                .add_one();
            continue;
        }
        let tok = parser.tok_at(idx);
        if matches!(
            tok.kind,
            HaskellLexKind::LParen
                | HaskellLexKind::LBracket
                | HaskellLexKind::LBrace
                | HaskellLexKind::LUnboxed
        ) {
            idx = parser.skip_delim_at(idx);
            continue;
        }
        if idx.0 > start_idx.0
            && matches!(
                tok.kind,
                HaskellLexKind::VarSym
                    | HaskellLexKind::Minus
                    | HaskellLexKind::Dot
                    | HaskellLexKind::Dollar
                    | HaskellLexKind::Backtick
            )
        {
            return HsOptionalTokPos::At(idx);
        }
        idx = idx.add_one();
    }
    HsOptionalTokPos::Absent
}

/// Parse a value `HaskellNodeKind::Bind` (`x = e`, `(a, b) = p`) or `HaskellNodeKind::Function` (`f p1 p2 = e`, `a +++ b = e`).
pub(super) fn parse_value_or_func_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
    sep_idx: HsTokPos,
) -> Result<(), ParseError> {
    let start_idx = parser.pos;
    let start_tok = parser.cur();

    if matches!(
        start_tok.kind,
        HaskellLexKind::VarId | HaskellLexKind::ImplicitVar
    ) && start_idx.add_one() == sep_idx
    {
        return parse_simple_var_bind(parser, parent, child_field);
    }

    if start_tok.kind == HaskellLexKind::LParen
        && is_prefix_op_paren(parser, start_idx) == HaskellFlag::Yes
    {
        return parse_prefix_op_decl(parser, parent, child_field, start_idx, sep_idx);
    }

    if let HsOptionalTokPos::At(_) = find_infix_func_op(parser, start_idx, sep_idx) {
        let func = parser.alloc(
            HaskellNodeKind::Function,
            HaskellField::None,
            start_tok.start,
            start_tok.start,
        )?;
        arena::append_child(parser.draft, parent, func, child_field)?;
        parser.push_decl(HsDeclFrame::FuncPatternsLoop {
            func,
            pats: HsDraftNodeId::NONE,
            stage: HsFuncHeadStage::ExpectInfixOp,
        });
        parser.push_decl(HsDeclFrame::FuncAttachLhsPat { func });
        parser.push_pat(HsPatFrame::StartPatFull);
        return Ok(());
    }

    if start_tok.kind == HaskellLexKind::VarId
        && !matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            HaskellLexKind::At | HaskellLexKind::ConSym | HaskellLexKind::DoubleColon
        )
    {
        let var_tok = parser.bump();
        let func = parser.alloc(
            HaskellNodeKind::Function,
            HaskellField::None,
            var_tok.start,
            var_tok.end,
        )?;
        arena::append_child(parser.draft, parent, func, child_field)?;
        let name = parser.alloc(
            HaskellNodeKind::Variable,
            HaskellField::Name,
            var_tok.start,
            var_tok.end,
        )?;
        parser.attach(func, name, HaskellField::Name)?;
        let pat_start = parser.cur().start;
        let pats = parser.alloc(
            HaskellNodeKind::Patterns,
            HaskellField::Patterns,
            pat_start,
            pat_start,
        )?;
        parser.attach(func, pats, HaskellField::Patterns)?;
        parser.push_decl(HsDeclFrame::FuncPatternsLoop {
            func,
            pats,
            stage: HsFuncHeadStage::CollectAtoms,
        });
        return Ok(());
    }

    let bind = parser.alloc(
        HaskellNodeKind::Bind,
        HaskellField::None,
        start_tok.start,
        start_tok.start,
    )?;
    arena::append_child(parser.draft, parent, bind, child_field)?;
    parser.push_decl(HsDeclFrame::BindAfterLhsPat { bind });
    parser.push_pat(HsPatFrame::StartPatFull);
    Ok(())
}

/// Parse a zero-pattern `x = rhs` or `?cfg = rhs` binding.
pub(super) fn parse_simple_var_bind(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
) -> Result<(), ParseError> {
    let var_tok = parser.bump();
    let bind = parser.alloc(
        HaskellNodeKind::Bind,
        HaskellField::None,
        var_tok.start,
        var_tok.end,
    )?;
    arena::append_child(parser.draft, parent, bind, child_field)?;
    let name_kind = if var_tok.kind == HaskellLexKind::ImplicitVar {
        HaskellNodeKind::ImplicitVariable
    } else {
        HaskellNodeKind::Variable
    };
    let name = parser.alloc(name_kind, HaskellField::Name, var_tok.start, var_tok.end)?;
    parser.attach(bind, name, HaskellField::Name)?;
    parser.push_decl(HsDeclFrame::MatchesAndWhere {
        owner: bind,
        delim: HsMatchDelim::Equals,
    });
    Ok(())
}

/// Parse parenthesized prefix operator bind `(+) = ...` or function `(+) x y = ...`.
pub(super) fn parse_prefix_op_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
    start_idx: HsTokPos,
    sep_idx: HsTokPos,
) -> Result<(), ParseError> {
    let after_paren = parser.skip_delim_at(start_idx);
    let name = state_atoms::parse_decl_ident_or_op(parser, HaskellField::Name)?;
    let span = arena::draft_span(parser.draft, name)?;
    if after_paren == sep_idx {
        let bind = parser.alloc(
            HaskellNodeKind::Bind,
            HaskellField::None,
            span.start,
            span.end,
        )?;
        arena::append_child(parser.draft, parent, bind, child_field)?;
        parser.attach(bind, name, HaskellField::Name)?;
        parser.push_decl(HsDeclFrame::MatchesAndWhere {
            owner: bind,
            delim: HsMatchDelim::Equals,
        });
        return Ok(());
    }
    let func = parser.alloc(
        HaskellNodeKind::Function,
        HaskellField::None,
        span.start,
        span.end,
    )?;
    arena::append_child(parser.draft, parent, func, child_field)?;
    parser.attach(func, name, HaskellField::Name)?;
    let pat_start = parser.cur().start;
    let pats = parser.alloc(
        HaskellNodeKind::Patterns,
        HaskellField::Patterns,
        pat_start,
        pat_start,
    )?;
    parser.attach(func, pats, HaskellField::Patterns)?;
    parser.push_decl(HsDeclFrame::FuncPatternsLoop {
        func,
        pats,
        stage: HsFuncHeadStage::CollectAtoms,
    });
    Ok(())
}

/// Check if `(` at `open_idx` wraps a single prefix operator `(+)` / `(-)`.
fn is_prefix_op_paren(parser: &HsParserState<'_>, open_idx: HsTokPos) -> HaskellFlag {
    let close_idx = parser.skip_delim_at(open_idx);
    if close_idx != open_idx.add_three() {
        return HaskellFlag::No;
    }
    let inner = parser.tok_at(open_idx.add_one());
    if matches!(
        inner.kind,
        HaskellLexKind::VarSym
            | HaskellLexKind::Minus
            | HaskellLexKind::Dot
            | HaskellLexKind::Dollar
            | HaskellLexKind::Bang
    ) {
        HaskellFlag::Yes
    } else {
        HaskellFlag::No
    }
}

/// Loop function parameter patterns until `=` or `|` (also handles infix function operator between 1st and 2nd param).
pub(super) fn func_patterns_loop(
    parser: &mut HsParserState<'_>,
    func: HsDraftNodeId,
    pats: HsDraftNodeId,
    stage: HsFuncHeadStage,
) -> Result<(), ParseError> {
    if stage == HsFuncHeadStage::ExpectInfixOp {
        let op_node = state_atoms::parse_infix_op(parser, HaskellField::Name)?;
        parser.attach(func, op_node, HaskellField::Name)?;
        let rhs_start = parser.cur().start;
        let rhs_pats = parser.alloc(
            HaskellNodeKind::Patterns,
            HaskellField::Patterns,
            rhs_start,
            rhs_start,
        )?;
        parser.attach(func, rhs_pats, HaskellField::Patterns)?;
        parser.push_decl(HsDeclFrame::FuncPatternsLoop {
            func,
            pats: rhs_pats,
            stage: HsFuncHeadStage::CollectAtoms,
        });
        parser.push_decl(HsDeclFrame::FuncAppendPat { pats: rhs_pats });
        parser.push_pat(HsPatFrame::StartPatFull);
        return Ok(());
    }
    if matches!(
        parser.cur().kind,
        HaskellLexKind::Equals | HaskellLexKind::Pipe
    ) {
        let pats_span = arena::draft_span(parser.draft, pats)?;
        arena::expand_end(parser.draft, func, pats_span.end)?;
        parser.push_decl(HsDeclFrame::MatchesAndWhere {
            owner: func,
            delim: HsMatchDelim::Equals,
        });
        return Ok(());
    }
    if pat::can_start_pat_atom(parser) == HaskellFlag::No {
        return Err(parser.error_here());
    }
    parser.push_decl(HsDeclFrame::FuncPatternsLoop {
        func,
        pats,
        stage: HsFuncHeadStage::CollectAtoms,
    });
    parser.push_decl(HsDeclFrame::FuncAppendPat { pats });
    parser.push_pat(HsPatFrame::StartPatAtom);
    Ok(())
}

/// Attach parsed LHS pattern directly to an infix `Function` before its operator `Name` (preserves monotonic spans).
pub(super) fn func_attach_lhs_pat(
    parser: &mut HsParserState<'_>,
    func: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pat_node = parser.take_result()?;
    parser.attach(func, pat_node, HaskellField::Pattern)
}

/// Append one parameter pattern to `Function`'s `Patterns`.
pub(super) fn func_append_pat(
    parser: &mut HsParserState<'_>,
    pats: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pat_node = parser.take_result()?;
    parser.attach(pats, pat_node, HaskellField::None)
}

/// Attach LHS pattern to `HaskellNodeKind::Bind`, then parse matches and optional `where`.
pub(super) fn bind_after_lhs_pat(
    parser: &mut HsParserState<'_>,
    bind: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pat_node = parser.take_result()?;
    parser.attach(bind, pat_node, HaskellField::Pattern)?;
    parser.push_decl(HsDeclFrame::MatchesAndWhere {
        owner: bind,
        delim: HsMatchDelim::Equals,
    });
    Ok(())
}
