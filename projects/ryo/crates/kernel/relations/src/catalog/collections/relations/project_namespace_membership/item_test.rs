//! Typed cases for observed dotted project path membership.

use super::constants;
use super::item::Schema;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::ProjectNamespaceMembershipRow;
use crate::{
    catalog::types::{Class, Relation},
    cells::types::FileId,
    terms::types::Symbol,
};
use ryo_table::{CellKind, CellWord};

/// What the row words and the relation schema answer.
#[derive(Debug, PartialEq, Eq)]
struct Observed {
    class: Class,
    relation: Relation,
    columns: [&'static str; 5],
    kinds: &'static [CellKind],
}

fn row() -> ProjectNamespaceMembershipRow {
    ProjectNamespaceMembershipRow {
        file: FileId::from(3_u32),
        root: Symbol::from(5_u32),
        path: Symbol::from(7_u32),
        membership: Symbol::from(11_u32),
        kind: Symbol::from(13_u32),
    }
}

#[test]
fn file_root_path_membership_kind_keep_five_distinct_cells() {
    let expected_words = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(13_u64),
    ];
    let expected = Observed {
        class: Class::Manifest,
        relation: Relation::ProjectNamespaceMembership,
        columns: ["file", "root", "path", "membership", "kind"],
        kinds: &[
            CellKind::File,
            CellKind::Symbol,
            CellKind::Symbol,
            CellKind::Symbol,
            CellKind::Symbol,
        ],
    };
    let actual = Observed {
        class: Schema::CLASS,
        relation: Schema::relation(),
        columns: Schema::columns()
            .iter()
            .copied()
            .map(|column| constants::column_name(column).into())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap_or_default(),
        kinds: Schema::kinds(),
    };
    crate::cases::words(&Schema::words(row()), &expected_words);
    assert_eq!(actual, expected);
}
