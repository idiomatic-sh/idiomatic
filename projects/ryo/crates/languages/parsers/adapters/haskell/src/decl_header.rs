//! Module header, export list, and import declaration parser (strictly iterative).

use crate::arena;
use crate::constants::{HS_CTX_AS, HS_CTX_HIDING, HS_CTX_PATTERN, HS_CTX_QUALIFIED, HS_CTX_SAFE};
use crate::decl_frames::{HsDeclFrame, HsModuleLayoutState};
use crate::fields::Field;
use crate::lex_tokens::{HsLayoutKind, LexKind};
use crate::schema::{HeaderItemHead, HsDraftNodeId, HsTokPos, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{LexFlag, NodeKind};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::SourceOffset;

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
        /// Subordinate `NodeKind::Children` container.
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
    while parser.cur().kind == LexKind::Pragma {
        let pragma = parser.bump();
        let node = parser.alloc(NodeKind::Pragma, Field::None, pragma.start, pragma.end)?;
        parser.attach(root, node, Field::None)?;
    }

    if parser.cur().kind == LexKind::KwModule {
        let hdr = parse_module_header(parser)?;
        parser.attach(root, hdr, Field::None)?;
    }

    let layout_state = if parser.open_layout(HsLayoutKind::Module) == LexFlag::Yes {
        HsModuleLayoutState::Open
    } else {
        HsModuleLayoutState::Absent
    };
    parser.eat_semis();

    while parser.cur().kind == LexKind::Pragma
        && parser.peek(HsTokPos(1_usize)).kind == LexKind::KwImport
    {
        let pragma = parser.bump();
        let node = parser.alloc(NodeKind::Pragma, Field::None, pragma.start, pragma.end)?;
        parser.attach(root, node, Field::None)?;
        parser.eat_semis();
    }

    if parser.cur().kind == LexKind::KwImport {
        let imp_start = parser.cur().start;
        let imports = parser.alloc(NodeKind::Imports, Field::Imports, imp_start, imp_start)?;
        parser.attach(root, imports, Field::Imports)?;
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
    if parser.at_block_end() == LexFlag::No {
        parser.eat_semis();
        if parser.cur().kind == LexKind::KwImport {
            let imp = parse_import_decl(parser)?;
            parser.attach(imports, imp, Field::Import)?;
            parser.eat_semis();
            parser.push_decl(HsDeclFrame::ModuleImportsLoop {
                root,
                imports,
                layout_state,
            });
            return Ok(());
        }
        if parser.cur().kind == LexKind::Pragma {
            let pragma = parser.bump();
            let pnode = parser.alloc(NodeKind::Pragma, Field::None, pragma.start, pragma.end)?;
            parser.attach(imports, pnode, Field::None)?;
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
    if parser.at_block_end() == LexFlag::Yes {
        if layout_state == HsModuleLayoutState::Open {
            let end = parser.close_layout()?;
            arena::expand_end(parser.draft, root, end)?;
        }
        return Ok(());
    }

    let decls_start = parser.cur().start;
    let decls = parser.alloc(
        NodeKind::Declarations,
        Field::Declarations,
        decls_start,
        decls_start,
    )?;
    parser.attach(root, decls, Field::Declarations)?;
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
    let kw = parser.expect(LexKind::KwModule)?;
    let hdr = parser.alloc(NodeKind::Header, Field::None, kw.start, kw.end)?;
    let mod_node = state_atoms::parse_module_name(parser, Field::Module)?;
    parser.attach(hdr, mod_node, Field::Module)?;
    while parser.cur().kind == LexKind::Pragma {
        let pragma = parser.bump();
        let pnode = parser.alloc(NodeKind::Pragma, Field::None, pragma.start, pragma.end)?;
        parser.attach(hdr, pnode, Field::None)?;
    }
    if parser.cur().kind == LexKind::LParen {
        let exps = parse_header_item_list(parser, HsHeaderListKind::Exports)?;
        parser.attach(hdr, exps, Field::Exports)?;
    }
    let where_kw = parser.expect(LexKind::KwWhere)?;
    arena::expand_span(parser.draft, hdr, kw.start, where_kw.end)?;
    Ok(hdr)
}

/// Parse one `import [{-# SOURCE #-}] [safe] [qualified] ["pkg"] Mod [qualified] [as Alias] [hiding] [(items)]`.
pub(super) fn parse_import_decl(
    parser: &mut HsParserState<'_>,
) -> Result<HsDraftNodeId, ParseError> {
    let kw = parser.expect(LexKind::KwImport)?;
    let imp = parser.alloc(NodeKind::Import, Field::Import, kw.start, kw.end)?;
    while parser.cur().kind == LexKind::Pragma {
        let pragma = parser.bump();
        let pnode = parser.alloc(NodeKind::Pragma, Field::None, pragma.start, pragma.end)?;
        parser.attach(imp, pnode, Field::None)?;
    }
    if parser.is_contextual(KeywordName(HS_CTX_SAFE))? == LexFlag::Yes {
        parser.advance();
    }
    if parser.is_contextual(KeywordName(HS_CTX_QUALIFIED))? == LexFlag::Yes {
        parser.advance_as_contextual(LexKind::KwQualified)?;
    }
    if parser.cur().kind == LexKind::StringLit {
        let pkg = parser.bump();
        let pnode = parser.alloc(NodeKind::ImportPackage, Field::Package, pkg.start, pkg.end)?;
        parser.attach(imp, pnode, Field::Package)?;
    }
    let mod_node = state_atoms::parse_module_name(parser, Field::Module)?;
    parser.attach(imp, mod_node, Field::Module)?;
    if parser.is_contextual(KeywordName(HS_CTX_QUALIFIED))? == LexFlag::Yes {
        parser.advance_as_contextual(LexKind::KwQualified)?;
    }
    if parser.is_contextual(KeywordName(HS_CTX_AS))? == LexFlag::Yes {
        parser.advance_as_contextual(LexKind::KwAs)?;
        let alias = state_atoms::parse_module_name(parser, Field::Alias)?;
        parser.attach(imp, alias, Field::Alias)?;
    }
    if parser.is_contextual(KeywordName(HS_CTX_HIDING))? == LexFlag::Yes {
        parser.advance_as_contextual(LexKind::KwHiding)?;
    }
    if parser.cur().kind == LexKind::LParen {
        let list = parse_header_item_list(parser, HsHeaderListKind::Imports)?;
        parser.attach(imp, list, Field::Names)?;
    }
    parser.expand_to_prev(imp, kw.start)?;
    Ok(imp)
}

/// Parse a parenthesized export or import list including subordinate `(..)` / `(a, b)` items in one flat loop.
pub(super) fn parse_header_item_list(
    parser: &mut HsParserState<'_>,
    list_kind: HsHeaderListKind,
) -> Result<HsDraftNodeId, ParseError> {
    let open = parser.expect(LexKind::LParen)?;
    let (container_kind, container_field, item_kind, item_field) = match list_kind {
        HsHeaderListKind::Exports => (
            NodeKind::Exports,
            Field::Exports,
            NodeKind::Export,
            Field::Export,
        ),
        HsHeaderListKind::Imports => (
            NodeKind::ImportList,
            Field::Names,
            NodeKind::ImportName,
            Field::None,
        ),
    };
    let list = parser.alloc(container_kind, container_field, open.start, open.end)?;
    let mut scope = HsListScope::Outer;
    while parser.cur().kind != LexKind::Eof {
        if let HsListScope::Subordinate {
            item,
            item_start,
            children,
            open_start,
        } = scope
        {
            if parser.cur().kind == LexKind::RParen {
                let close = parser.bump();
                arena::expand_span(parser.draft, children, open_start, close.end)?;
                parser.attach(item, children, Field::Children)?;
                parser.expand_to_prev(item, item_start)?;
                scope = HsListScope::Outer;
            } else if parser.cur().kind == LexKind::Comma {
                parser.advance();
            } else {
                parse_one_subordinate_entry(parser, children)?;
            }
            continue;
        }
        if parser.cur().kind == LexKind::RParen {
            break;
        }
        if parser.cur().kind == LexKind::Comma {
            parser.advance();
            continue;
        }
        if list_kind == HsHeaderListKind::Exports
            && try_parse_export_special(parser, list)? == LexFlag::Yes
        {
            continue;
        }
        let head = parse_export_or_import_item_head(parser, item_kind, item_field)?;
        parser.attach(list, head.item, item_field)?;
        if parser.cur().kind == LexKind::LParen {
            let sub_open = parser.bump();
            let children = parser.alloc(
                NodeKind::Children,
                Field::Children,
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
    let close = parser.expect(LexKind::RParen)?;
    arena::expand_span(parser.draft, list, open.start, close.end)?;
    Ok(list)
}

/// Try parsing an export-only pragma or `module Foo` re-export entry.
pub(super) fn try_parse_export_special(
    parser: &mut HsParserState<'_>,
    list: HsDraftNodeId,
) -> Result<LexFlag, ParseError> {
    if parser.cur().kind == LexKind::Pragma {
        let pragma = parser.bump();
        let pnode = parser.alloc(NodeKind::Pragma, Field::None, pragma.start, pragma.end)?;
        parser.attach(list, pnode, Field::None)?;
        return Ok(LexFlag::Yes);
    }
    if parser.cur().kind == LexKind::KwModule {
        let mod_kw = parser.bump();
        let mname = state_atoms::parse_module_name(parser, Field::Module)?;
        let span = arena::draft_span(parser.draft, mname)?;
        let mexp = parser.alloc(
            NodeKind::ModuleExport,
            Field::Export,
            mod_kw.start,
            span.end,
        )?;
        parser.attach(mexp, mname, Field::Module)?;
        parser.attach(list, mexp, Field::Export)?;
        return Ok(LexFlag::Yes);
    }
    Ok(LexFlag::No)
}

/// Parse one export or import item head (`[type|pattern] name`) without any inner loop.
pub(super) fn parse_export_or_import_item_head(
    parser: &mut HsParserState<'_>,
    wrapper_kind: NodeKind,
    field: Field,
) -> Result<HeaderItemHead, ParseError> {
    let start = parser.cur().start;
    let item = parser.alloc(wrapper_kind, field, start, start)?;
    let is_pat_ns = parser.is_contextual(KeywordName(HS_CTX_PATTERN))? == LexFlag::Yes;
    if (parser.cur().kind == LexKind::KwType || is_pat_ns)
        && !matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            LexKind::Comma | LexKind::RParen | LexKind::Eof
        )
    {
        let ns_tok = if is_pat_ns {
            parser.bump_as_contextual(LexKind::KwPattern)?
        } else {
            parser.bump()
        };
        let ns_node = parser.alloc(
            NodeKind::Namespace,
            Field::Namespace,
            ns_tok.start,
            ns_tok.end,
        )?;
        parser.attach(item, ns_node, Field::Namespace)?;
    }
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, Field::None)?;
        parser.attach(item, qual, Field::None)?;
    } else if parser.cur().kind == LexKind::LParen {
        let op_open = parser.bump();
        let pid = parser.alloc(NodeKind::PrefixId, Field::None, op_open.start, op_open.end)?;
        if !matches!(parser.cur().kind, LexKind::RParen | LexKind::Eof) {
            let op_tok = parser.bump();
            let op_kind = if op_tok.kind == LexKind::ConSym {
                NodeKind::ConstructorOperator
            } else {
                NodeKind::Operator
            };
            let op_node = parser.alloc(op_kind, Field::None, op_tok.start, op_tok.end)?;
            parser.attach(pid, op_node, Field::None)?;
        }
        let op_close = parser.expect(LexKind::RParen)?;
        arena::expand_span(parser.draft, pid, op_open.start, op_close.end)?;
        parser.attach(item, pid, Field::None)?;
    } else if matches!(parser.cur().kind, LexKind::VarId | LexKind::ConId) {
        let id_tok = parser.bump();
        let id_kind = if id_tok.kind == LexKind::ConId {
            NodeKind::Constructor
        } else {
            NodeKind::Variable
        };
        let id_node = parser.alloc(id_kind, Field::None, id_tok.start, id_tok.end)?;
        parser.attach(item, id_node, Field::None)?;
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
    if parser.cur().kind == LexKind::DotDot {
        let dd = parser.bump();
        let all = parser.alloc(NodeKind::AllNames, Field::None, dd.start, dd.end)?;
        return parser.attach(children, all, Field::None);
    }
    if parser.cur().kind == LexKind::LParen {
        let op_open = parser.bump();
        let pid = parser.alloc(
            NodeKind::PrefixId,
            Field::Element,
            op_open.start,
            op_open.end,
        )?;
        if !matches!(parser.cur().kind, LexKind::RParen | LexKind::Eof) {
            let op_tok = parser.bump();
            let op_kind = if op_tok.kind == LexKind::ConSym {
                NodeKind::ConstructorOperator
            } else {
                NodeKind::Operator
            };
            let op_node = parser.alloc(op_kind, Field::None, op_tok.start, op_tok.end)?;
            parser.attach(pid, op_node, Field::None)?;
        }
        let op_close = parser.expect(LexKind::RParen)?;
        arena::expand_span(parser.draft, pid, op_open.start, op_close.end)?;
        return parser.attach(children, pid, Field::Element);
    }
    let sub = parser.bump();
    let sub_kind = if sub.kind == LexKind::ConId {
        NodeKind::Constructor
    } else if sub.kind == LexKind::ConSym {
        NodeKind::ConstructorOperator
    } else if sub.kind == LexKind::VarSym {
        NodeKind::Operator
    } else {
        NodeKind::Variable
    };
    let snode = parser.alloc(sub_kind, Field::Element, sub.start, sub.end)?;
    parser.attach(children, snode, Field::Element)
}
