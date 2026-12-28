//! Leaf statement lowering helpers (`anchored` and `keyword-only` statements) supporting `lower_stmt`.

use super::super::types::{SqlLabel, TokenLookback};
use super::builder::LowerCtx;
use super::lower_driver::Lowerer;
use super::lower_stmt_ddl::{DdlLower, NO_NAMES};
use sqlparser::ast::Statement as St;

/// Module-local leaf statement lowering cursor wrapping `Lowerer`.
pub(super) struct StmtLeafLower<'b, 'a, 'ctx, 'src>(pub(super) &'b mut Lowerer<'a, 'ctx, 'src>);

impl StmtLeafLower<'_, '_, '_, '_> {
    /// Lower named or ident-anchored leaf statements routed from `enter_other_statement`.
    pub(super) fn enter_anchored_leaf(&mut self, stmt: &St) {
        if let St::Drop { names, .. } = stmt {
            let mut init = DdlLower(self.0).empty_span();
            for obj in names {
                init = LowerCtx::union_spans(init, self.0.ctx.object_name_span(obj));
            }
            DdlLower(self.0).schedule_other_stmt(
                init,
                NO_NAMES,
                SqlLabel("DROP"),
                TokenLookback(10_usize),
            );
        } else if let St::CreateDatabase { db_name: name, .. }
        | St::CreateVirtualTable { name, .. }
        | St::CreateStage { name, .. }
        | St::CreateFileFormat { name, .. }
        | St::CreateSequence { name, .. }
        | St::CreateType { name, .. } = stmt
        {
            DdlLower(self.0).enter_named_leaf(name, SqlLabel("CREATE"));
        } else if let St::CreateForeignTable(tbl) = stmt {
            DdlLower(self.0).enter_named_leaf(&tbl.name, SqlLabel("CREATE"));
        } else if let St::AlterIndex { name, .. } = stmt {
            DdlLower(self.0).enter_named_leaf(name, SqlLabel("ALTER"));
        } else if let St::Comment { object_name, .. } = stmt {
            DdlLower(self.0).enter_named_leaf(object_name, SqlLabel("COMMENT"));
        } else if let St::UNCache { table_name, .. } = stmt {
            DdlLower(self.0).enter_named_leaf(table_name, SqlLabel("UNCACHE"));
        } else if let St::Pragma { name, .. } = stmt {
            DdlLower(self.0).enter_named_leaf(name, SqlLabel("PRAGMA"));
        } else if let St::ShowCreate { obj_name, .. } = stmt {
            DdlLower(self.0).enter_named_leaf(obj_name, SqlLabel("SHOW"));
        } else if let St::Put { stage, .. } = stmt {
            DdlLower(self.0).enter_named_leaf(stage, SqlLabel("PUT"));
        } else {
            self.enter_ident_anchored_leaf(stmt);
        }
    }

    /// Lower `Ident`-anchored leaf statements routed from `enter_anchored_leaf`.
    fn enter_ident_anchored_leaf(&mut self, stmt: &St) {
        if let St::Install { extension_name } = stmt {
            DdlLower(self.0).enter_ident_leaf(extension_name, SqlLabel("INSTALL"));
        } else if let St::Load { extension_name } = stmt {
            DdlLower(self.0).enter_ident_leaf(extension_name, SqlLabel("LOAD"));
        } else if let St::AlterRole { name, .. } | St::AlterConnector { name, .. } = stmt {
            DdlLower(self.0).enter_ident_leaf(name, SqlLabel("ALTER"));
        } else if let St::AttachDuckDBDatabase { database_path, .. } = stmt {
            DdlLower(self.0).enter_ident_leaf(database_path, SqlLabel("ATTACH"));
        } else if let St::DetachDuckDBDatabase { database_alias, .. } = stmt {
            DdlLower(self.0).enter_ident_leaf(database_alias, SqlLabel("DETACH"));
        } else if let St::DropSecret { name, .. } | St::DropConnector { name, .. } = stmt {
            DdlLower(self.0).enter_ident_leaf(name, SqlLabel("DROP"));
        } else if let St::Fetch { name, .. } = stmt {
            DdlLower(self.0).enter_ident_leaf(name, SqlLabel("FETCH"));
        } else if let St::Deallocate { name, .. } = stmt {
            DdlLower(self.0).enter_ident_leaf(name, SqlLabel("DEALLOCATE"));
        } else if let St::Savepoint { name } = stmt {
            DdlLower(self.0).enter_ident_leaf(name, SqlLabel("SAVEPOINT"));
        } else if let St::ReleaseSavepoint { name } = stmt {
            DdlLower(self.0).enter_ident_leaf(name, SqlLabel("RELEASE"));
        } else if let St::LISTEN { channel } = stmt {
            DdlLower(self.0).enter_ident_leaf(channel, SqlLabel("LISTEN"));
        } else if let St::UNLISTEN { channel } = stmt {
            DdlLower(self.0).enter_ident_leaf(channel, SqlLabel("UNLISTEN"));
        } else if let St::NOTIFY { channel, .. } = stmt {
            DdlLower(self.0).enter_ident_leaf(channel, SqlLabel("NOTIFY"));
        } else {
            // Routed exclusively from `enter_anchored_leaf`.
        }
    }

    /// Lower keyword-only utility leaf statements routed from `enter_other_statement`.
    pub(super) fn enter_misc_keyword_leaf(&mut self, stmt: &St) {
        if let St::Rollback {
            savepoint: Some(sp),
            ..
        } = stmt
        {
            DdlLower(self.0).enter_ident_leaf(sp, SqlLabel("ROLLBACK"));
            return;
        }
        let kw = if let St::Commit { end, .. } = stmt {
            if *end {
                SqlLabel("END")
            } else {
                SqlLabel("COMMIT")
            }
        } else if matches!(stmt, St::Rollback { .. }) {
            SqlLabel("ROLLBACK")
        } else if matches!(stmt, St::Msck(_)) {
            SqlLabel("MSCK")
        } else if matches!(stmt, St::Open(_)) {
            SqlLabel("OPEN")
        } else if matches!(stmt, St::Close { .. }) {
            SqlLabel("CLOSE")
        } else if matches!(stmt, St::Flush { .. }) {
            SqlLabel("FLUSH")
        } else if matches!(stmt, St::Discard { .. }) {
            SqlLabel("DISCARD")
        } else if matches!(stmt, St::ShowVariable { .. } | St::ShowProcessList { .. }) {
            SqlLabel("SHOW")
        } else if matches!(stmt, St::Use(_)) {
            SqlLabel("USE")
        } else if matches!(stmt, St::Grant(_) | St::GrantRole(_)) {
            SqlLabel("GRANT")
        } else if matches!(stmt, St::Deny(_)) {
            SqlLabel("DENY")
        } else {
            misc_keyword_tail(stmt)
        };
        DdlLower(self.0).enter_keyword_leaf(kw);
    }
}

/// Map second half of misc keyword-only statements to their leading SQL keyword.
fn misc_keyword_tail(stmt: &St) -> SqlLabel {
    if matches!(stmt, St::Revoke(_) | St::RevokeRole(_)) {
        SqlLabel("REVOKE")
    } else if matches!(stmt, St::Kill { .. }) {
        SqlLabel("KILL")
    } else if matches!(stmt, St::Lock(_) | St::LockTables { .. }) {
        SqlLabel("LOCK")
    } else if matches!(stmt, St::UnlockTables) {
        SqlLabel("UNLOCK")
    } else if matches!(stmt, St::RenameTable(_)) {
        SqlLabel("RENAME")
    } else if matches!(stmt, St::List(_)) {
        SqlLabel("LIST")
    } else if matches!(stmt, St::Remove(_)) {
        SqlLabel("REMOVE")
    } else if matches!(stmt, St::Vacuum(_)) {
        SqlLabel("VACUUM")
    } else if matches!(stmt, St::Reset(_)) {
        SqlLabel("RESET")
    } else {
        SqlLabel("REFRESH")
    }
}
