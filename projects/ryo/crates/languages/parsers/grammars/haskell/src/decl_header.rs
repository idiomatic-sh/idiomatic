//! Module header, export list, and import declaration parser (strictly iterative).

use crate::arena;
use crate::constants::{HS_CTX_AS, HS_CTX_HIDING, HS_CTX_PATTERN, HS_CTX_QUALIFIED, HS_CTX_SAFE};
use crate::decl_frames::{HsDeclFrame, HsModuleLayoutState};
use crate::fields::HaskellField;
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind};
use crate::schema::{HeaderItemHead, HsDraftNodeId, HsTokPos, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{ParseError, SourceOffset};

/// Whether the flat export/import list loop is currently inside an outer list or a subordinate `(..)` list.
#[derive(Clone, Copy)]
enum HsListScope {
    /// Scanning top-level items in `Exports` or `ImportList`.
    Outer,
    /// Scanning subordinate items inside `item (a, b, ..)`.
    Subordinate {
        /// Owning export/import item node.
        item: HsDraftNodeId,
        /// Start offset of `item`.
        item_start: SourceOffset,
        /// Subordinate `HaskellNodeKind::Children` container.
        children: HsDraftNodeId,
        /// Start offset of the subordinate `(`.
        open_start: SourceOffset,
    },
}

/// Whether a parenthesized list belongs to a module export header or an import declaration.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum HsHeaderListKind {
    /// Module header `(export1, export2, ...)` list.
    Exports,
    /// Import declaration `(item1, item2, ...)` list.
    Imports,
}

/// Parse leading pragmas, optional `module ... where` header, imports, and schedule top-level declarations.
pub(crate) fn module_root(
    parser: &mut HsParserState<'_>,
    root: HsDraftNodeId,
) -> Result<(), ParseError> {
    while parser.cur().kind == HaskellLexKind::Pragma {
        let pragma = parser.bump();
        let node = parser.alloc(
            HaskellNodeKind::Pragma,
            HaskellField::None,
            pragma.start,
            pragma.end,
        )?;
        parser.attach(root, node, HaskellField::None)?;
    }

    if parser.cur().kind == HaskellLexKind::KwModule {
        let hdr = parse_module_header(parser)?;
        parser.attach(root, hdr, HaskellField::None)?;
    }

    let layout_state = if parser.open_layout(HsLayoutKind::Module) == HaskellFlag::Yes {
        HsModuleLayoutState::Open
    } else {
        HsModuleLayoutState::Absent
    };
    parser.eat_semis();

    while parser.cur().kind == HaskellLexKind::Pragma
        && parser.peek(HsTokPos(1_usize)).kind == HaskellLexKind::KwImport
    {
        let pragma = parser.bump();
        let node = parser.alloc(
            HaskellNodeKind::Pragma,
            HaskellField::None,
            pragma.start,
            pragma.end,
        )?;
        parser.attach(root, node, HaskellField::None)?;
        parser.eat_semis();
    }

    if parser.cur().kind == HaskellLexKind::KwImport {
        let imp_start = parser.cur().start;
        let imports = parser.alloc(
            HaskellNodeKind::Imports,
            HaskellField::Imports,
            imp_start,
            imp_start,
        )?;
        parser.attach(root, imports, HaskellField::Imports)?;
        parser.push_decl(HsDeclFrame::ModuleImportsLoop {
            root,
            imports,
            layout_state,
        });
        return Ok(());
    }

    start_module_decls(parser, root, layout_state)
}

/// Parse one import declaration or pragma inside `imports`, then transition to top-level declarations.
pub(crate) fn module_imports_loop(
    parser: &mut HsParserState<'_>,
    root: HsDraftNodeId,
    imports: HsDraftNodeId,
    layout_state: HsModuleLayoutState,
) -> Result<(), ParseError> {
    if parser.at_block_end() == HaskellFlag::No {
        parser.eat_semis();
        if parser.cur().kind == HaskellLexKind::KwImport {
            let imp = parse_import_decl(parser)?;
            parser.attach(imports, imp, HaskellField::Import)?;
            parser.eat_semis();
            parser.push_decl(HsDeclFrame::ModuleImportsLoop {
                root,
                imports,
                layout_state,
            });
            return Ok(());
        }
        if parser.cur().kind == HaskellLexKind::Pragma {
            let pragma = parser.bump();
            let pnode = parser.alloc(
                HaskellNodeKind::Pragma,
                HaskellField::None,
                pragma.start,
                pragma.end,
            )?;
            parser.attach(imports, pnode, HaskellField::None)?;
            parser.eat_semis();
            parser.push_decl(HsDeclFrame::ModuleImportsLoop {
                root,
                imports,
                layout_state,
            });
            return Ok(());
        }
    }
    start_module_decls(parser, root, layout_state)
}

/// Schedule top-level module declarations after imports finish.
pub(super) fn start_module_decls(
    parser: &mut HsParserState<'_>,
    root: HsDraftNodeId,
    layout_state: HsModuleLayoutState,
) -> Result<(), ParseError> {
    parser.eat_semis();
    if parser.at_block_end() == HaskellFlag::Yes {
        if layout_state == HsModuleLayoutState::Open {
            let end = parser.close_layout()?;
            arena::expand_end(parser.draft, root, end)?;
        }
        return Ok(());
    }

    let decls_start = parser.cur().start;
    let decls = parser.alloc(
        HaskellNodeKind::Declarations,
        HaskellField::Declarations,
        decls_start,
        decls_start,
    )?;
    parser.attach(root, decls, HaskellField::Declarations)?;
    parser.push_decl(HsDeclFrame::ModuleDeclsLoop {
        decls,
        layout_state,
    });
    Ok(())
}

/// Parse `module Mod.Name [pragma] [(exports)] where`.
pub(super) fn parse_module_header(
    parser: &mut HsParserState<'_>,
) -> Result<HsDraftNodeId, ParseError> {
    let kw = parser.expect(HaskellLexKind::KwModule)?;
    let hdr = parser.alloc(
        HaskellNodeKind::Header,
        HaskellField::None,
        kw.start,
        kw.end,
    )?;
    let mod_node = state_atoms::parse_module_name(parser, HaskellField::Module)?;
    parser.attach(hdr, mod_node, HaskellField::Module)?;
    while parser.cur().kind == HaskellLexKind::Pragma {
        let pragma = parser.bump();
        let pnode = parser.alloc(
            HaskellNodeKind::Pragma,
            HaskellField::None,
            pragma.start,
            pragma.end,
        )?;
        parser.attach(hdr, pnode, HaskellField::None)?;
    }
    if parser.cur().kind == HaskellLexKind::LParen {
        let exps = parse_header_item_list(parser, HsHeaderListKind::Exports)?;
        parser.attach(hdr, exps, HaskellField::Exports)?;
    }
    let where_kw = parser.expect(HaskellLexKind::KwWhere)?;
    arena::expand_span(parser.draft, hdr, kw.start, where_kw.end)?;
    Ok(hdr)
}

/// Parse one `import [{-# SOURCE #-}] [safe] [qualified] ["pkg"] Mod [qualified] [as Alias] [hiding] [(items)]`.
pub(super) fn parse_import_decl(
    parser: &mut HsParserState<'_>,
) -> Result<HsDraftNodeId, ParseError> {
    let kw = parser.expect(HaskellLexKind::KwImport)?;
    let imp = parser.alloc(
        HaskellNodeKind::Import,
        HaskellField::Import,
        kw.start,
        kw.end,
    )?;
    while parser.cur().kind == HaskellLexKind::Pragma {
        let pragma = parser.bump();
        let pnode = parser.alloc(
            HaskellNodeKind::Pragma,
            HaskellField::None,
            pragma.start,
            pragma.end,
        )?;
        parser.attach(imp, pnode, HaskellField::None)?;
    }
    if parser.is_contextual(KeywordName(HS_CTX_SAFE))? == HaskellFlag::Yes {
        parser.advance();
    }
    if parser.is_contextual(KeywordName(HS_CTX_QUALIFIED))? == HaskellFlag::Yes {
        parser.advance_as_contextual(HaskellLexKind::KwQualified)?;
    }
    if parser.cur().kind == HaskellLexKind::StringLit {
        let pkg = parser.bump();
        let pnode = parser.alloc(
            HaskellNodeKind::ImportPackage,
            HaskellField::Package,
            pkg.start,
            pkg.end,
        )?;
        parser.attach(imp, pnode, HaskellField::Package)?;
    }
    let mod_node = state_atoms::parse_module_name(parser, HaskellField::Module)?;
    parser.attach(imp, mod_node, HaskellField::Module)?;
    if parser.is_contextual(KeywordName(HS_CTX_QUALIFIED))? == HaskellFlag::Yes {
        parser.advance_as_contextual(HaskellLexKind::KwQualified)?;
    }
    if parser.is_contextual(KeywordName(HS_CTX_AS))? == HaskellFlag::Yes {
        parser.advance_as_contextual(HaskellLexKind::KwAs)?;
        let alias = state_atoms::parse_module_name(parser, HaskellField::Alias)?;
        parser.attach(imp, alias, HaskellField::Alias)?;
    }
    if parser.is_contextual(KeywordName(HS_CTX_HIDING))? == HaskellFlag::Yes {
        parser.advance_as_contextual(HaskellLexKind::KwHiding)?;
    }
    if parser.cur().kind == HaskellLexKind::LParen {
        let list = parse_header_item_list(parser, HsHeaderListKind::Imports)?;
        parser.attach(imp, list, HaskellField::Names)?;
    }
    parser.expand_to_prev(imp, kw.start)?;
    Ok(imp)
}

/// Parse a parenthesized export or import list including subordinate `(..)` / `(a, b)` items in one flat loop.
pub(super) fn parse_header_item_list(
    parser: &mut HsParserState<'_>,
    list_kind: HsHeaderListKind,
) -> Result<HsDraftNodeId, ParseError> {
    let open = parser.expect(HaskellLexKind::LParen)?;
    let (container_kind, container_field, item_kind, item_field) = match list_kind {
        HsHeaderListKind::Exports => (
            HaskellNodeKind::Exports,
            HaskellField::Exports,
            HaskellNodeKind::Export,
            HaskellField::Export,
        ),
        HsHeaderListKind::Imports => (
            HaskellNodeKind::ImportList,
            HaskellField::Names,
            HaskellNodeKind::ImportName,
            HaskellField::None,
        ),
    };
    let list = parser.alloc(container_kind, container_field, open.start, open.end)?;
    let mut scope = HsListScope::Outer;
    while parser.cur().kind != HaskellLexKind::Eof {
        if let HsListScope::Subordinate {
            item,
            item_start,
            children,
            open_start,
        } = scope
        {
            if parser.cur().kind == HaskellLexKind::RParen {
                let close = parser.bump();
                arena::expand_span(parser.draft, children, open_start, close.end)?;
                parser.attach(item, children, HaskellField::Children)?;
                parser.expand_to_prev(item, item_start)?;
                scope = HsListScope::Outer;
            } else if parser.cur().kind == HaskellLexKind::Comma {
                parser.advance();
            } else {
                parse_one_subordinate_entry(parser, children)?;
            }
            continue;
        }
        if parser.cur().kind == HaskellLexKind::RParen {
            break;
        }
        if parser.cur().kind == HaskellLexKind::Comma {
            parser.advance();
            continue;
        }
        if list_kind == HsHeaderListKind::Exports
            && try_parse_export_special(parser, list)? == HaskellFlag::Yes
        {
            continue;
        }
        let head = parse_export_or_import_item_head(parser, item_kind, item_field)?;
        parser.attach(list, head.item, item_field)?;
        if parser.cur().kind == HaskellLexKind::LParen {
            let sub_open = parser.bump();
            let children = parser.alloc(
                HaskellNodeKind::Children,
                HaskellField::Children,
                sub_open.start,
                sub_open.end,
            )?;
            scope = HsListScope::Subordinate {
                item: head.item,
                item_start: head.start,
                children,
                open_start: sub_open.start,
            };
        }
    }
    let close = parser.expect(HaskellLexKind::RParen)?;
    arena::expand_span(parser.draft, list, open.start, close.end)?;
    Ok(list)
}

/// Try parsing an export-only pragma or `module Foo` re-export entry.
pub(super) fn try_parse_export_special(
    parser: &mut HsParserState<'_>,
    list: HsDraftNodeId,
) -> Result<HaskellFlag, ParseError> {
    if parser.cur().kind == HaskellLexKind::Pragma {
        let pragma = parser.bump();
        let pnode = parser.alloc(
            HaskellNodeKind::Pragma,
            HaskellField::None,
            pragma.start,
            pragma.end,
        )?;
        parser.attach(list, pnode, HaskellField::None)?;
        return Ok(HaskellFlag::Yes);
    }
    if parser.cur().kind == HaskellLexKind::KwModule {
        let mod_kw = parser.bump();
        let mname = state_atoms::parse_module_name(parser, HaskellField::Module)?;
        let span = arena::draft_span(parser.draft, mname)?;
        let mexp = parser.alloc(
            HaskellNodeKind::ModuleExport,
            HaskellField::Export,
            mod_kw.start,
            span.end,
        )?;
        parser.attach(mexp, mname, HaskellField::Module)?;
        parser.attach(list, mexp, HaskellField::Export)?;
        return Ok(HaskellFlag::Yes);
    }
    Ok(HaskellFlag::No)
}

/// Parse one export or import item head (`[type|pattern] name`) without any inner loop.
pub(super) fn parse_export_or_import_item_head(
    parser: &mut HsParserState<'_>,
    wrapper_kind: HaskellNodeKind,
    field: HaskellField,
) -> Result<HeaderItemHead, ParseError> {
    let start = parser.cur().start;
    let item = parser.alloc(wrapper_kind, field, start, start)?;
    let is_pat_ns = parser.is_contextual(KeywordName(HS_CTX_PATTERN))? == HaskellFlag::Yes;
    if (parser.cur().kind == HaskellLexKind::KwType || is_pat_ns)
        && !matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            HaskellLexKind::Comma | HaskellLexKind::RParen | HaskellLexKind::Eof
        )
    {
        let ns_tok = if is_pat_ns {
            parser.bump_as_contextual(HaskellLexKind::KwPattern)?
        } else {
            parser.bump()
        };
        let ns_node = parser.alloc(
            HaskellNodeKind::Namespace,
            HaskellField::Namespace,
            ns_tok.start,
            ns_tok.end,
        )?;
        parser.attach(item, ns_node, HaskellField::Namespace)?;
    }
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, HaskellField::None)?;
        parser.attach(item, qual, HaskellField::None)?;
    } else if parser.cur().kind == HaskellLexKind::LParen {
        let op_open = parser.bump();
        let pid = parser.alloc(
            HaskellNodeKind::PrefixId,
            HaskellField::None,
            op_open.start,
            op_open.end,
        )?;
        if !matches!(
            parser.cur().kind,
            HaskellLexKind::RParen | HaskellLexKind::Eof
        ) {
            let op_tok = parser.bump();
            let op_kind = if op_tok.kind == HaskellLexKind::ConSym {
                HaskellNodeKind::ConstructorOperator
            } else {
                HaskellNodeKind::Operator
            };
            let op_node = parser.alloc(op_kind, HaskellField::None, op_tok.start, op_tok.end)?;
            parser.attach(pid, op_node, HaskellField::None)?;
        }
        let op_close = parser.expect(HaskellLexKind::RParen)?;
        arena::expand_span(parser.draft, pid, op_open.start, op_close.end)?;
        parser.attach(item, pid, HaskellField::None)?;
    } else if matches!(
        parser.cur().kind,
        HaskellLexKind::VarId | HaskellLexKind::ConId
    ) {
        let id_tok = parser.bump();
        let id_kind = if id_tok.kind == HaskellLexKind::ConId {
            HaskellNodeKind::Constructor
        } else {
            HaskellNodeKind::Variable
        };
        let id_node = parser.alloc(id_kind, HaskellField::None, id_tok.start, id_tok.end)?;
        parser.attach(item, id_node, HaskellField::None)?;
    } else {
        return Err(parser.error_here());
    }

    parser.expand_to_prev(item, start)?;
    Ok(HeaderItemHead { item, start })
}

/// Parse one subordinate item inside `item (...)` and attach it to `children`.
pub(super) fn parse_one_subordinate_entry(
    parser: &mut HsParserState<'_>,
    children: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.cur().kind == HaskellLexKind::DotDot {
        let dd = parser.bump();
        let all = parser.alloc(
            HaskellNodeKind::AllNames,
            HaskellField::None,
            dd.start,
            dd.end,
        )?;
        return parser.attach(children, all, HaskellField::None);
    }
    if parser.cur().kind == HaskellLexKind::LParen {
        let op_open = parser.bump();
        let pid = parser.alloc(
            HaskellNodeKind::PrefixId,
            HaskellField::Element,
            op_open.start,
            op_open.end,
        )?;
        if !matches!(
            parser.cur().kind,
            HaskellLexKind::RParen | HaskellLexKind::Eof
        ) {
            let op_tok = parser.bump();
            let op_kind = if op_tok.kind == HaskellLexKind::ConSym {
                HaskellNodeKind::ConstructorOperator
            } else {
                HaskellNodeKind::Operator
            };
            let op_node = parser.alloc(op_kind, HaskellField::None, op_tok.start, op_tok.end)?;
            parser.attach(pid, op_node, HaskellField::None)?;
        }
        let op_close = parser.expect(HaskellLexKind::RParen)?;
        arena::expand_span(parser.draft, pid, op_open.start, op_close.end)?;
        return parser.attach(children, pid, HaskellField::Element);
    }
    let sub = parser.bump();
    let sub_kind = if sub.kind == HaskellLexKind::ConId {
        HaskellNodeKind::Constructor
    } else if sub.kind == HaskellLexKind::ConSym {
        HaskellNodeKind::ConstructorOperator
    } else if sub.kind == HaskellLexKind::VarSym {
        HaskellNodeKind::Operator
    } else {
        HaskellNodeKind::Variable
    };
    let snode = parser.alloc(sub_kind, HaskellField::Element, sub.start, sub.end)?;
    parser.attach(children, snode, HaskellField::Element)
}
