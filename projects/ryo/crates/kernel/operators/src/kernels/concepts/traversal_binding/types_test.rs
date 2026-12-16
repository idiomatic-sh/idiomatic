//! A loan must retain the selected readers and advance the worker's original frontier.
use super::types::{OrderedLoanService, QueueLoanService};
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use ryo_table::table::types::RowNumber;

#[test]
fn ordered_loan_resumes_the_borrowed_walk() {
    let [root, child] = [3, 8].map(RowNumber::from);
    let mut walk = Walk::default();
    walk.ordered.push(root);
    let columns = [root, child];
    let loan = OrderedLoanService::from((&columns, &mut walk));
    assert!(std::ptr::eq(loan.columns, &raw const columns));
    assert_eq!(loan.walk.ordered, [root]);
    loan.walk.ordered.push(loan.columns[1]);
    assert_eq!(walk.ordered, [root, child]);
}

#[test]
fn queue_loan_keeps_lattice_and_column_sources_distinct() {
    let [root, edge, transition] = [2, 5, 9].map(RowNumber::from);
    let mut queue = WorkQueue::default();
    queue.walk.roots.push(root);
    let columns = [edge];
    let lattice = [transition];
    let loan = QueueLoanService::from((&columns, &lattice, &mut queue));
    assert!(std::ptr::eq(loan.columns, &raw const columns));
    assert!(std::ptr::eq(loan.lattice, &raw const lattice));
    assert_eq!(loan.queue.walk.roots, [root]);
    loan.queue.walk.edges.push(loan.columns[0]);
    assert_eq!(queue.walk.edges, [edge]);
}
