//! Module header, export list, and import declaration parser (strictly iterative).

use crate::arena::{draft_span, expand_end, expand_span};
use crate::fields::HaskellField;
use crate::frames::{HsDeclFrame, HsModuleLayoutState};
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind};
use crate::state::HsParserState;
use crate::state_atoms::HsStateAtomStep as _;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::ParseError;

/// Whether the flat export/import list loop is currently inside an outer list or a subordinate `(..)` list.
#[derive(Clone, Copy)]
enum HsListScope {
    /// Scanning top-level items in `Exports` or `ImportList`.
    Outer,
    /// Scanning subordinate items inside `item (a, b, ..)`.
    Subordinate {
        /// Owning export/import item node.
        item: u32,
        /// Start offset of `item`.
        item_start: u32,
        /// Subordinate `HaskellNodeKind::Children` container.
        children: u32,
        /// Start offset of the subordinate `(`.
        open_start: u32,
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

/// Crate-private iterative step methods for `HsDeclHeaderStep`.
pub(crate) trait HsDeclHeaderStep {
    /// Parse leading pragmas, optional `module ... where` header, imports, and schedule top-level declarations.
    fn module_root(&mut self, root: u32) -> Result<(), ParseError>;
    /// Parse one import declaration or pragma inside `imports`, then transition to top-level declarations.
    fn module_imports_loop(
        &mut self,
        root: u32,
        imports: u32,
        layout_state: HsModuleLayoutState,
    ) -> Result<(), ParseError>;
    /// Schedule top-level module declarations after imports finish.
    fn start_module_decls(
        &mut self,
        root: u32,
        layout_state: HsModuleLayoutState,
    ) -> Result<(), ParseError>;
    /// Parse `module Mod.Name [pragma] [(exports)] where`.
    fn parse_module_header(&mut self) -> Result<u32, ParseError>;
    /// Parse one `import [{-# SOURCE #-}] [safe] [qualified] ["pkg"] Mod [qualified] [as Alias] [hiding] [(items)]`.
    fn parse_import_decl(&mut self) -> Result<u32, ParseError>;
    /// Parse a parenthesized export or import list including subordinate `(..)` / `(a, b)` items in one flat loop.
    fn parse_header_item_list(&mut self, list_kind: HsHeaderListKind) -> Result<u32, ParseError>;
    /// Parse one export or import item head (`[type|pattern] name`) without any inner loop.
    fn parse_export_or_import_item_head(
        &mut self,
        wrapper_kind: HaskellNodeKind,
        field: HaskellField,
    ) -> Result<(u32, u32), ParseError>;
    /// Parse one subordinate item inside `item (...)` and attach it to `children`.
    fn parse_one_subordinate_entry(&mut self, children: u32) -> Result<(), ParseError>;
}

impl HsDeclHeaderStep for HsParserState<'_> {
    fn module_root(&mut self, root: u32) -> Result<(), ParseError> {
        while self.cur().kind == HaskellLexKind::Pragma {
            let pragma = self.bump();
            let node = self.alloc(
                HaskellNodeKind::Pragma,
                HaskellField::None,
                pragma.start_u32(),
                pragma.end_u32(),
            )?;
            self.attach(root, node, HaskellField::None)?;
        }

        if self.cur().kind == HaskellLexKind::KwModule {
            let hdr = self.parse_module_header()?;
            self.attach(root, hdr, HaskellField::None)?;
        }

        let layout_state = if self.open_layout(HsLayoutKind::Module) == HaskellFlag::Yes {
            HsModuleLayoutState::Open
        } else {
            HsModuleLayoutState::Absent
        };
        self.eat_semis();

        while self.cur().kind == HaskellLexKind::Pragma
            && self.peek(1_usize).kind == HaskellLexKind::KwImport
        {
            let pragma = self.bump();
            let node = self.alloc(
                HaskellNodeKind::Pragma,
                HaskellField::None,
                pragma.start_u32(),
                pragma.end_u32(),
            )?;
            self.attach(root, node, HaskellField::None)?;
            self.eat_semis();
        }

        if self.cur().kind == HaskellLexKind::KwImport {
            let imp_start = self.cur().start_u32();
            let imports = self.alloc(
                HaskellNodeKind::Imports,
                HaskellField::Imports,
                imp_start,
                imp_start,
            )?;
            self.attach(root, imports, HaskellField::Imports)?;
            self.push_decl(HsDeclFrame::ModuleImportsLoop {
                root,
                imports,
                layout_state,
            });
            return Ok(());
        }

        self.start_module_decls(root, layout_state)
    }

    fn module_imports_loop(
        &mut self,
        root: u32,
        imports: u32,
        layout_state: HsModuleLayoutState,
    ) -> Result<(), ParseError> {
        if self.at_block_end() == HaskellFlag::No {
            self.eat_semis();
            if self.cur().kind == HaskellLexKind::KwImport {
                let imp = self.parse_import_decl()?;
                self.attach(imports, imp, HaskellField::Import)?;
                self.eat_semis();
                self.push_decl(HsDeclFrame::ModuleImportsLoop {
                    root,
                    imports,
                    layout_state,
                });
                return Ok(());
            }
            if self.cur().kind == HaskellLexKind::Pragma {
                let pragma = self.bump();
                let pnode = self.alloc(
                    HaskellNodeKind::Pragma,
                    HaskellField::None,
                    pragma.start_u32(),
                    pragma.end_u32(),
                )?;
                self.attach(imports, pnode, HaskellField::None)?;
                self.eat_semis();
                self.push_decl(HsDeclFrame::ModuleImportsLoop {
                    root,
                    imports,
                    layout_state,
                });
                return Ok(());
            }
        }
        self.start_module_decls(root, layout_state)
    }

    fn start_module_decls(
        &mut self,
        root: u32,
        layout_state: HsModuleLayoutState,
    ) -> Result<(), ParseError> {
        self.eat_semis();
        if self.at_block_end() == HaskellFlag::Yes {
            if layout_state == HsModuleLayoutState::Open {
                let end = self.close_layout()?;
                expand_end(self.draft, root, end)?;
            }
            return Ok(());
        }

        let decls_start = self.cur().start_u32();
        let decls = self.alloc(
            HaskellNodeKind::Declarations,
            HaskellField::Declarations,
            decls_start,
            decls_start,
        )?;
        self.attach(root, decls, HaskellField::Declarations)?;
        self.push_decl(HsDeclFrame::ModuleDeclsLoop {
            decls,
            layout_state,
        });
        Ok(())
    }

    fn parse_module_header(&mut self) -> Result<u32, ParseError> {
        let kw = self.expect(HaskellLexKind::KwModule)?;
        let hdr = self.alloc(
            HaskellNodeKind::Header,
            HaskellField::None,
            kw.start_u32(),
            kw.end_u32(),
        )?;
        let mod_node = self.parse_module_name(HaskellField::Module)?;
        self.attach(hdr, mod_node, HaskellField::Module)?;
        while self.cur().kind == HaskellLexKind::Pragma {
            let pragma = self.bump();
            let pnode = self.alloc(
                HaskellNodeKind::Pragma,
                HaskellField::None,
                pragma.start_u32(),
                pragma.end_u32(),
            )?;
            self.attach(hdr, pnode, HaskellField::None)?;
        }
        if self.cur().kind == HaskellLexKind::LParen {
            let exps = self.parse_header_item_list(HsHeaderListKind::Exports)?;
            self.attach(hdr, exps, HaskellField::Exports)?;
        }
        let where_kw = self.expect(HaskellLexKind::KwWhere)?;
        expand_span(self.draft, hdr, kw.start_u32(), where_kw.end_u32())?;
        Ok(hdr)
    }

    fn parse_import_decl(&mut self) -> Result<u32, ParseError> {
        let kw = self.expect(HaskellLexKind::KwImport)?;
        let imp = self.alloc(
            HaskellNodeKind::Import,
            HaskellField::Import,
            kw.start_u32(),
            kw.end_u32(),
        )?;
        while self.cur().kind == HaskellLexKind::Pragma {
            let pragma = self.bump();
            let pnode = self.alloc(
                HaskellNodeKind::Pragma,
                HaskellField::None,
                pragma.start_u32(),
                pragma.end_u32(),
            )?;
            self.attach(imp, pnode, HaskellField::None)?;
        }
        if self.is_contextual("safe")? == HaskellFlag::Yes {
            self.advance();
        }
        if self.is_contextual("qualified")? == HaskellFlag::Yes {
            self.advance_as_contextual(HaskellLexKind::KwQualified)?;
        }
        if self.cur().kind == HaskellLexKind::StringLit {
            let pkg = self.bump();
            let pnode = self.alloc(
                HaskellNodeKind::ImportPackage,
                HaskellField::Package,
                pkg.start_u32(),
                pkg.end_u32(),
            )?;
            self.attach(imp, pnode, HaskellField::Package)?;
        }
        let mod_node = self.parse_module_name(HaskellField::Module)?;
        self.attach(imp, mod_node, HaskellField::Module)?;
        if self.is_contextual("qualified")? == HaskellFlag::Yes {
            self.advance_as_contextual(HaskellLexKind::KwQualified)?;
        }
        if self.is_contextual("as")? == HaskellFlag::Yes {
            self.advance_as_contextual(HaskellLexKind::KwAs)?;
            let alias = self.parse_module_name(HaskellField::Alias)?;
            self.attach(imp, alias, HaskellField::Alias)?;
        }
        if self.is_contextual("hiding")? == HaskellFlag::Yes {
            self.advance_as_contextual(HaskellLexKind::KwHiding)?;
        }
        if self.cur().kind == HaskellLexKind::LParen {
            let list = self.parse_header_item_list(HsHeaderListKind::Imports)?;
            self.attach(imp, list, HaskellField::Names)?;
        }
        self.expand_to_prev(imp, kw.start_u32())?;
        Ok(imp)
    }

    fn parse_header_item_list(&mut self, list_kind: HsHeaderListKind) -> Result<u32, ParseError> {
        let open = self.expect(HaskellLexKind::LParen)?;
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
        let list = self.alloc(
            container_kind,
            container_field,
            open.start_u32(),
            open.end_u32(),
        )?;
        let mut scope = HsListScope::Outer;
        while self.cur().kind != HaskellLexKind::Eof {
            if let HsListScope::Subordinate {
                item,
                item_start,
                children,
                open_start,
            } = scope
            {
                if self.cur().kind == HaskellLexKind::RParen {
                    let close = self.bump();
                    expand_span(self.draft, children, open_start, close.end_u32())?;
                    self.attach(item, children, HaskellField::Children)?;
                    self.expand_to_prev(item, item_start)?;
                    scope = HsListScope::Outer;
                    continue;
                }
                if self.cur().kind == HaskellLexKind::Comma {
                    self.advance();
                    continue;
                }
                self.parse_one_subordinate_entry(children)?;
                continue;
            }
            if self.cur().kind == HaskellLexKind::RParen {
                break;
            }
            if self.cur().kind == HaskellLexKind::Comma {
                self.advance();
                continue;
            }
            if list_kind == HsHeaderListKind::Exports && self.cur().kind == HaskellLexKind::Pragma {
                let pragma = self.bump();
                let pnode = self.alloc(
                    HaskellNodeKind::Pragma,
                    HaskellField::None,
                    pragma.start_u32(),
                    pragma.end_u32(),
                )?;
                self.attach(list, pnode, HaskellField::None)?;
                continue;
            }
            if list_kind == HsHeaderListKind::Exports && self.cur().kind == HaskellLexKind::KwModule
            {
                let mod_kw = self.bump();
                let mname = self.parse_module_name(HaskellField::Module)?;
                let (_, end) = draft_span(self.draft, mname)?;
                let mexp = self.alloc(
                    HaskellNodeKind::ModuleExport,
                    HaskellField::Export,
                    mod_kw.start_u32(),
                    end,
                )?;
                self.attach(mexp, mname, HaskellField::Module)?;
                self.attach(list, mexp, HaskellField::Export)?;
                continue;
            }
            let (item, item_start) =
                self.parse_export_or_import_item_head(item_kind, item_field)?;
            self.attach(list, item, item_field)?;
            if self.cur().kind == HaskellLexKind::LParen {
                let sub_open = self.bump();
                let children = self.alloc(
                    HaskellNodeKind::Children,
                    HaskellField::Children,
                    sub_open.start_u32(),
                    sub_open.end_u32(),
                )?;
                scope = HsListScope::Subordinate {
                    item,
                    item_start,
                    children,
                    open_start: sub_open.start_u32(),
                };
            }
        }
        let close = self.expect(HaskellLexKind::RParen)?;
        expand_span(self.draft, list, open.start_u32(), close.end_u32())?;
        Ok(list)
    }

    fn parse_export_or_import_item_head(
        &mut self,
        wrapper_kind: HaskellNodeKind,
        field: HaskellField,
    ) -> Result<(u32, u32), ParseError> {
        let start = self.cur().start_u32();
        let item = self.alloc(wrapper_kind, field, start, start)?;
        let is_pat_ns = self.is_contextual("pattern")? == HaskellFlag::Yes;
        if (self.cur().kind == HaskellLexKind::KwType || is_pat_ns)
            && !matches!(
                self.peek(1_usize).kind,
                HaskellLexKind::Comma | HaskellLexKind::RParen | HaskellLexKind::Eof
            )
        {
            let ns_tok = if is_pat_ns {
                self.bump_as_contextual(HaskellLexKind::KwPattern)?
            } else {
                self.bump()
            };
            let ns_node = self.alloc(
                HaskellNodeKind::Namespace,
                HaskellField::Namespace,
                ns_tok.start_u32(),
                ns_tok.end_u32(),
            )?;
            self.attach(item, ns_node, HaskellField::Namespace)?;
        }
        if self.count_qual_prefix_at(self.pos) > 0_usize {
            let qual = self.parse_qualified_ident(HaskellField::None)?;
            self.attach(item, qual, HaskellField::None)?;
        } else if self.cur().kind == HaskellLexKind::LParen {
            let op_open = self.bump();
            let pid = self.alloc(
                HaskellNodeKind::PrefixId,
                HaskellField::None,
                op_open.start_u32(),
                op_open.end_u32(),
            )?;
            if !matches!(
                self.cur().kind,
                HaskellLexKind::RParen | HaskellLexKind::Eof
            ) {
                let op_tok = self.bump();
                let op_kind = if op_tok.kind == HaskellLexKind::ConSym {
                    HaskellNodeKind::ConstructorOperator
                } else {
                    HaskellNodeKind::Operator
                };
                let op_node = self.alloc(
                    op_kind,
                    HaskellField::None,
                    op_tok.start_u32(),
                    op_tok.end_u32(),
                )?;
                self.attach(pid, op_node, HaskellField::None)?;
            }
            let op_close = self.expect(HaskellLexKind::RParen)?;
            expand_span(self.draft, pid, op_open.start_u32(), op_close.end_u32())?;
            self.attach(item, pid, HaskellField::None)?;
        } else if matches!(
            self.cur().kind,
            HaskellLexKind::VarId | HaskellLexKind::ConId
        ) {
            let id_tok = self.bump();
            let id_kind = if id_tok.kind == HaskellLexKind::ConId {
                HaskellNodeKind::Constructor
            } else {
                HaskellNodeKind::Variable
            };
            let id_node = self.alloc(
                id_kind,
                HaskellField::None,
                id_tok.start_u32(),
                id_tok.end_u32(),
            )?;
            self.attach(item, id_node, HaskellField::None)?;
        } else {
            return Err(self.error_here());
        }

        self.expand_to_prev(item, start)?;
        Ok((item, start))
    }

    fn parse_one_subordinate_entry(&mut self, children: u32) -> Result<(), ParseError> {
        if self.cur().kind == HaskellLexKind::DotDot {
            let dd = self.bump();
            let all = self.alloc(
                HaskellNodeKind::AllNames,
                HaskellField::None,
                dd.start_u32(),
                dd.end_u32(),
            )?;
            return self.attach(children, all, HaskellField::None);
        }
        if self.cur().kind == HaskellLexKind::LParen {
            let op_open = self.bump();
            let pid = self.alloc(
                HaskellNodeKind::PrefixId,
                HaskellField::Element,
                op_open.start_u32(),
                op_open.end_u32(),
            )?;
            if !matches!(
                self.cur().kind,
                HaskellLexKind::RParen | HaskellLexKind::Eof
            ) {
                let op_tok = self.bump();
                let op_kind = if op_tok.kind == HaskellLexKind::ConSym {
                    HaskellNodeKind::ConstructorOperator
                } else {
                    HaskellNodeKind::Operator
                };
                let op_node = self.alloc(
                    op_kind,
                    HaskellField::None,
                    op_tok.start_u32(),
                    op_tok.end_u32(),
                )?;
                self.attach(pid, op_node, HaskellField::None)?;
            }
            let op_close = self.expect(HaskellLexKind::RParen)?;
            expand_span(self.draft, pid, op_open.start_u32(), op_close.end_u32())?;
            return self.attach(children, pid, HaskellField::Element);
        }
        let sub = self.bump();
        let sub_kind = if sub.kind == HaskellLexKind::ConId {
            HaskellNodeKind::Constructor
        } else if sub.kind == HaskellLexKind::ConSym {
            HaskellNodeKind::ConstructorOperator
        } else if sub.kind == HaskellLexKind::VarSym {
            HaskellNodeKind::Operator
        } else {
            HaskellNodeKind::Variable
        };
        let snode = self.alloc(
            sub_kind,
            HaskellField::Element,
            sub.start_u32(),
            sub.end_u32(),
        )?;
        self.attach(children, snode, HaskellField::Element)
    }
}
