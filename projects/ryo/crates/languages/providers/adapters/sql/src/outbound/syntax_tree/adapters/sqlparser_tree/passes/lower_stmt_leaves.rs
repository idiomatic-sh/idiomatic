//! Leaf statement lowering helpers (`anchored` and `keyword-only` statements) supporting `lower_stmt`.

use super::super::constants::{
    STMT_KW_ALTER, STMT_KW_ATTACH, STMT_KW_CLOSE, STMT_KW_COMMENT, STMT_KW_COMMIT, STMT_KW_CREATE,
    STMT_KW_DEALLOCATE, STMT_KW_DENY, STMT_KW_DETACH, STMT_KW_DISCARD, STMT_KW_DROP, STMT_KW_END,
    STMT_KW_FETCH, STMT_KW_FLUSH, STMT_KW_GRANT, STMT_KW_INSTALL, STMT_KW_KILL, STMT_KW_LIST,
    STMT_KW_LISTEN, STMT_KW_LOAD, STMT_KW_LOCK, STMT_KW_MSCK, STMT_KW_NOTIFY, STMT_KW_OPEN,
    STMT_KW_PRAGMA, STMT_KW_PUT, STMT_KW_REFRESH, STMT_KW_RELEASE, STMT_KW_REMOVE, STMT_KW_RENAME,
    STMT_KW_RESET, STMT_KW_REVOKE, STMT_KW_ROLLBACK, STMT_KW_SAVEPOINT, STMT_KW_SHOW,
    STMT_KW_UNCACHE, STMT_KW_UNLISTEN, STMT_KW_UNLOCK, STMT_KW_USE, STMT_KW_VACUUM,
};
use super::super::types::{SqlLabel, TokenLookback};
use super::builder::SqlLowerCtx;
use super::lower_state::Lowerer;
use super::lower_stmt_ddl::{self, NO_NAMES};
use sqlparser::ast::Statement as St;

/// Lower named or ident-anchored leaf statements routed from `enter_other_statement`.
pub(super) fn enter_anchored_leaf(lo: &mut Lowerer<'_, '_, '_>, stmt: &St) {
    if let St::Drop { names, .. } = stmt {
        let mut init = lower_stmt_ddl::empty_span(lo);
        for obj in names {
            init = SqlLowerCtx::union_spans(init, lo.ctx.object_name_span(obj));
        }
        lower_stmt_ddl::schedule_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_DROP),
            TokenLookback(10_usize),
        );
    } else if let St::CreateDatabase { db_name: name, .. }
    | St::CreateVirtualTable { name, .. }
    | St::CreateStage { name, .. }
    | St::CreateFileFormat { name, .. }
    | St::CreateSequence { name, .. }
    | St::CreateType { name, .. } = stmt
    {
        lower_stmt_ddl::enter_named_leaf(lo, name, SqlLabel(STMT_KW_CREATE));
    } else if let St::CreateForeignTable(tbl) = stmt {
        lower_stmt_ddl::enter_named_leaf(lo, &tbl.name, SqlLabel(STMT_KW_CREATE));
    } else if let St::AlterIndex { name, .. } = stmt {
        lower_stmt_ddl::enter_named_leaf(lo, name, SqlLabel(STMT_KW_ALTER));
    } else if let St::Comment { object_name, .. } = stmt {
        lower_stmt_ddl::enter_named_leaf(lo, object_name, SqlLabel(STMT_KW_COMMENT));
    } else if let St::UNCache { table_name, .. } = stmt {
        lower_stmt_ddl::enter_named_leaf(lo, table_name, SqlLabel(STMT_KW_UNCACHE));
    } else if let St::Pragma { name, .. } = stmt {
        lower_stmt_ddl::enter_named_leaf(lo, name, SqlLabel(STMT_KW_PRAGMA));
    } else if let St::ShowCreate { obj_name, .. } = stmt {
        lower_stmt_ddl::enter_named_leaf(lo, obj_name, SqlLabel(STMT_KW_SHOW));
    } else if let St::Put { stage, .. } = stmt {
        lower_stmt_ddl::enter_named_leaf(lo, stage, SqlLabel(STMT_KW_PUT));
    } else {
        enter_ident_anchored_leaf(lo, stmt);
    }
}

/// Lower `Ident`-anchored leaf statements routed from `enter_anchored_leaf`.
pub(super) fn enter_ident_anchored_leaf(lo: &mut Lowerer<'_, '_, '_>, stmt: &St) {
    if let St::Install { extension_name } = stmt {
        lower_stmt_ddl::enter_ident_leaf(lo, extension_name, SqlLabel(STMT_KW_INSTALL));
    } else if let St::Load { extension_name } = stmt {
        lower_stmt_ddl::enter_ident_leaf(lo, extension_name, SqlLabel(STMT_KW_LOAD));
    } else if let St::AlterRole { name, .. } | St::AlterConnector { name, .. } = stmt {
        lower_stmt_ddl::enter_ident_leaf(lo, name, SqlLabel(STMT_KW_ALTER));
    } else if let St::AttachDuckDBDatabase { database_path, .. } = stmt {
        lower_stmt_ddl::enter_ident_leaf(lo, database_path, SqlLabel(STMT_KW_ATTACH));
    } else if let St::DetachDuckDBDatabase { database_alias, .. } = stmt {
        lower_stmt_ddl::enter_ident_leaf(lo, database_alias, SqlLabel(STMT_KW_DETACH));
    } else if let St::DropSecret { name, .. } | St::DropConnector { name, .. } = stmt {
        lower_stmt_ddl::enter_ident_leaf(lo, name, SqlLabel(STMT_KW_DROP));
    } else if let St::Fetch { name, .. } = stmt {
        lower_stmt_ddl::enter_ident_leaf(lo, name, SqlLabel(STMT_KW_FETCH));
    } else if let St::Deallocate { name, .. } = stmt {
        lower_stmt_ddl::enter_ident_leaf(lo, name, SqlLabel(STMT_KW_DEALLOCATE));
    } else if let St::Savepoint { name } = stmt {
        lower_stmt_ddl::enter_ident_leaf(lo, name, SqlLabel(STMT_KW_SAVEPOINT));
    } else if let St::ReleaseSavepoint { name } = stmt {
        lower_stmt_ddl::enter_ident_leaf(lo, name, SqlLabel(STMT_KW_RELEASE));
    } else if let St::LISTEN { channel } = stmt {
        lower_stmt_ddl::enter_ident_leaf(lo, channel, SqlLabel(STMT_KW_LISTEN));
    } else if let St::UNLISTEN { channel } = stmt {
        lower_stmt_ddl::enter_ident_leaf(lo, channel, SqlLabel(STMT_KW_UNLISTEN));
    } else if let St::NOTIFY { channel, .. } = stmt {
        lower_stmt_ddl::enter_ident_leaf(lo, channel, SqlLabel(STMT_KW_NOTIFY));
    } else {
        // Routed exclusively from `enter_anchored_leaf`.
    }
}

/// Lower keyword-only utility leaf statements routed from `enter_other_statement`.
pub(super) fn enter_misc_keyword_leaf(lo: &mut Lowerer<'_, '_, '_>, stmt: &St) {
    if let St::Rollback {
        savepoint: Some(sp),
        ..
    } = stmt
    {
        lower_stmt_ddl::enter_ident_leaf(lo, sp, SqlLabel(STMT_KW_ROLLBACK));
        return;
    }
    let kw = if let St::Commit { end, .. } = stmt {
        if *end {
            SqlLabel(STMT_KW_END)
        } else {
            SqlLabel(STMT_KW_COMMIT)
        }
    } else if matches!(stmt, St::Rollback { .. }) {
        SqlLabel(STMT_KW_ROLLBACK)
    } else if matches!(stmt, St::Msck(_)) {
        SqlLabel(STMT_KW_MSCK)
    } else if matches!(stmt, St::Open(_)) {
        SqlLabel(STMT_KW_OPEN)
    } else if matches!(stmt, St::Close { .. }) {
        SqlLabel(STMT_KW_CLOSE)
    } else if matches!(stmt, St::Flush { .. }) {
        SqlLabel(STMT_KW_FLUSH)
    } else if matches!(stmt, St::Discard { .. }) {
        SqlLabel(STMT_KW_DISCARD)
    } else if matches!(stmt, St::ShowVariable { .. } | St::ShowProcessList { .. }) {
        SqlLabel(STMT_KW_SHOW)
    } else if matches!(stmt, St::Use(_)) {
        SqlLabel(STMT_KW_USE)
    } else if matches!(stmt, St::Grant(_) | St::GrantRole(_)) {
        SqlLabel(STMT_KW_GRANT)
    } else if matches!(stmt, St::Deny(_)) {
        SqlLabel(STMT_KW_DENY)
    } else {
        misc_keyword_tail(stmt)
    };
    lower_stmt_ddl::enter_keyword_leaf(lo, kw);
}

/// Map second half of misc keyword-only statements to their leading SQL keyword.
fn misc_keyword_tail(stmt: &St) -> SqlLabel {
    if matches!(stmt, St::Revoke(_) | St::RevokeRole(_)) {
        SqlLabel(STMT_KW_REVOKE)
    } else if matches!(stmt, St::Kill { .. }) {
        SqlLabel(STMT_KW_KILL)
    } else if matches!(stmt, St::Lock(_) | St::LockTables { .. }) {
        SqlLabel(STMT_KW_LOCK)
    } else if matches!(stmt, St::UnlockTables) {
        SqlLabel(STMT_KW_UNLOCK)
    } else if matches!(stmt, St::RenameTable(_)) {
        SqlLabel(STMT_KW_RENAME)
    } else if matches!(stmt, St::List(_)) {
        SqlLabel(STMT_KW_LIST)
    } else if matches!(stmt, St::Remove(_)) {
        SqlLabel(STMT_KW_REMOVE)
    } else if matches!(stmt, St::Vacuum(_)) {
        SqlLabel(STMT_KW_VACUUM)
    } else if matches!(stmt, St::Reset(_)) {
        SqlLabel(STMT_KW_RESET)
    } else {
        SqlLabel(STMT_KW_REFRESH)
    }
}
