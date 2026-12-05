// Copyright (c) 2026 Aldianokto
// Distributed under the Apache License, see the accompanying
// file LICENSE or https://www.apache.org/licenses/LICENSE-2.0.

//! The header tree keeps branches apart. The branch the downloader follows is
//! always one connected chain of parent -> child headers, chosen by the
//! cumulative chainwork of its tip.

use xepay::block::Block;
use xepay::p2p::header_tree::HeaderTree;

/// Header `idx` (1-based) of branch `branch`, with the given cumulative work.
/// Its parent is the header below it on the same branch; header 1 hangs off the
/// common block "root" (a block the node already has).
fn hdr(branch: &str, idx: u64, cumulative_work: u128) -> Block {
    let mut b = Block::genesis();
    b.index = idx;
    b.hash = format!("{}{}", branch, idx);
    b.previous_hash = if idx == 1 {
        "root".to_string()
    } else {
        format!("{}{}", branch, idx - 1)
    };
    b.chainwork = cumulative_work;
    b.transactions.clear();
    b
}

fn assert_connected(path: &[Block]) {
    assert!(!path.is_empty());
    assert_eq!(path[0].previous_hash, "root");
    for w in path.windows(2) {
        assert_eq!(
            w[1].previous_hash, w[0].hash,
            "{} is not the child of {}",
            w[1].hash, w[0].hash
        );
        assert_eq!(w[1].index, w[0].index + 1);
    }
}

fn hashes(path: &[Block]) -> Vec<String> {
    path.iter().map(|b| b.hash.clone()).collect()
}

/// Cumulative work per height. B is ahead at heights 1-2, A at heights 3-6:
/// the old "one header per height, most work wins" rule would have produced
/// B1 B2 A3 A4 A5 A6, where A3 is not the child of B2.
const A: [u128; 6] = [10, 20, 30, 40, 50, 60];
const B: [u128; 6] = [15, 22, 29, 36, 43, 50];

fn two_branches() -> HeaderTree {
    let mut t = HeaderTree::new();
    for (i, (a, b)) in A.iter().zip(B.iter()).enumerate() {
        assert!(t.insert(hdr("A", i as u64 + 1, *a)));
        assert!(t.insert(hdr("B", i as u64 + 1, *b)));
    }
    t.refresh_best();
    t
}

#[test]
fn branches_that_overtake_each_other_are_never_mixed() {
    let t = two_branches();
    assert_eq!(t.len(), 12); // nothing is thrown away

    // The heaviest tip is A6 (60 > 50): the path is exactly branch A.
    let path = t.best_path();
    assert_connected(&path);
    assert_eq!(hashes(&path), ["A1", "A2", "A3", "A4", "A5", "A6"]);

    // The downloader looks headers up by height: one branch, at every height.
    for h in 1..=6u64 {
        let b = t.path_at_height(h).unwrap();
        assert!(b.hash.starts_with('A'), "height {} came from {}", h, b.hash);
        if h > 1 {
            assert_eq!(b.previous_hash, t.path_at_height(h - 1).unwrap().hash);
        }
    }
    assert!(t.path_at_height(0).is_none());
    assert!(t.path_at_height(7).is_none());
    assert_eq!(t.path_tip().unwrap().hash, "A6");
}

#[test]
fn the_lead_can_change_back_and_forth_and_the_path_stays_connected() {
    let mut t = two_branches();

    // B grows by one block with a lot of work: 50 + 40 = 90 > 60. B takes the
    // lead at the TOP while A still has more work at heights 3-6.
    assert!(t.insert(hdr("B", 7, 90)));
    t.refresh_best();
    let path = t.best_path();
    assert_connected(&path);
    assert_eq!(hashes(&path), ["B1", "B2", "B3", "B4", "B5", "B6", "B7"]);

    // A answers with a heavier block: 60 + 50 = 110 > 90. Back to A.
    assert!(t.insert(hdr("A", 7, 110)));
    t.refresh_best();
    let path = t.best_path();
    assert_connected(&path);
    assert_eq!(hashes(&path), ["A1", "A2", "A3", "A4", "A5", "A6", "A7"]);

    // A longer but lighter extension of B does not take the lead.
    assert!(t.insert(hdr("B", 8, 100)));
    assert!(t.insert(hdr("B", 9, 105)));
    t.refresh_best();
    assert_eq!(t.path_tip().unwrap().hash, "A7");
    assert_connected(&t.best_path());
}

#[test]
fn extending_the_best_branch_adds_only_the_new_headers() {
    let mut t = HeaderTree::new();
    for i in 1..=3u64 {
        t.insert(hdr("A", i, 10 * i as u128));
    }
    t.refresh_best();
    assert_eq!(hashes(&t.best_path()), ["A1", "A2", "A3"]);
    // Two more arrive in one batch: the path grows, nothing before changes.
    t.insert(hdr("A", 4, 40));
    t.insert(hdr("A", 5, 50));
    t.refresh_best();
    let path = t.best_path();
    assert_connected(&path);
    assert_eq!(hashes(&path), ["A1", "A2", "A3", "A4", "A5"]);
}

#[test]
fn a_known_header_is_not_added_twice_and_a_tie_keeps_the_first_branch() {
    let mut t = HeaderTree::new();
    assert!(t.insert(hdr("A", 1, 10)));
    assert!(!t.insert(hdr("A", 1, 10)));
    assert!(t.insert(hdr("B", 1, 10))); // same work: the branch seen first stays
    t.refresh_best();
    assert_eq!(t.path_tip().unwrap().hash, "A1");
    assert!(t.contains("B1"));
    assert!(t.get("B1").is_some());
}

#[test]
fn an_empty_tree_has_no_path() {
    let mut t = HeaderTree::new();
    t.refresh_best();
    assert!(t.is_empty());
    assert!(t.path_is_empty());
    assert!(t.path_tip().is_none());
    assert!(t.path_at_height(1).is_none());
    assert!(t.best_path().is_empty());
}

// ------------------------------------------------------------ capacity limit

use xepay::p2p::header_tree::Admit;

/// A straight branch `name`1..=`name`n with 10 work per header (header 1 hangs
/// off the common block "root", which is at height 0).
fn branch(name: &str, n: u64) -> Vec<Block> {
    (1..=n).map(|i| hdr(name, i, i as u128 * 10)).collect()
}

/// Insert a connected batch the way the node does: stop at the first refusal.
fn feed(t: &mut HeaderTree, batch: Vec<Block>, max: usize, floor: u64) -> (usize, Option<Admit>) {
    let mut added = 0;
    for h in batch {
        match t.insert_bounded(h, max, floor) {
            Admit::Added => added += 1,
            Admit::Known => {}
            other => return (added, Some(other)),
        }
    }
    (added, None)
}

#[test]
fn the_tree_can_be_filled_exactly_to_its_capacity() {
    let mut t = HeaderTree::new();
    let (added, stop) = feed(&mut t, branch("A", 10), 10, 0);
    assert_eq!((added, stop), (10, None));
    assert_eq!(t.len(), 10);
    t.refresh_best();
    assert_connected(&t.best_path());
}

#[test]
fn a_batch_larger_than_the_room_left_is_cut_at_the_capacity() {
    let mut t = HeaderTree::new();
    feed(&mut t, branch("A", 6), 10, 0);
    t.refresh_best();
    // 8 more headers of the same branch, but only 4 places are free, and
    // nothing can be pruned (all are on the best path above the floor).
    let more: Vec<Block> = (7..=14).map(|i| hdr("A", i, i as u128 * 10)).collect();
    let (added, stop) = feed(&mut t, more, 10, 0);
    assert_eq!(added, 4);
    assert_eq!(stop, Some(Admit::Full));
    assert_eq!(t.len(), 10); // never above the capacity
    t.refresh_best();
    let path = t.best_path();
    assert_connected(&path);
    assert_eq!(path.len(), 10);
    assert_eq!(path.last().unwrap().hash, "A10");
}

#[test]
fn a_refused_batch_leaves_the_existing_tree_untouched() {
    let mut t = HeaderTree::new();
    feed(&mut t, branch("A", 10), 10, 0);
    t.refresh_best();
    let before = hashes(&t.best_path());
    // A side branch cannot get in either: no header of the best path may go.
    let (added, stop) = feed(&mut t, branch("B", 5), 10, 0);
    assert_eq!(added, 0);
    assert_eq!(stop, Some(Admit::Full));
    assert_eq!(t.len(), 10);
    t.refresh_best();
    assert_eq!(hashes(&t.best_path()), before);
    assert!(!t.contains("B1"));
}

#[test]
fn headers_below_our_own_height_make_room_and_syncing_goes_on() {
    let mut t = HeaderTree::new();
    feed(&mut t, branch("A", 10), 10, 0);
    t.refresh_best();
    // Our chain has caught up to height 6: A1..A6 are not needed any more.
    let more: Vec<Block> = (11..=14).map(|i| hdr("A", i, i as u128 * 10)).collect();
    let (added, stop) = feed(&mut t, more, 10, 6);
    assert_eq!((added, stop), (4, None));
    assert!(t.len() <= 10);
    t.refresh_best();
    let path = t.best_path();
    // The best path is connected and ends at the new tip.
    for w in path.windows(2) {
        assert_eq!(w[1].previous_hash, w[0].hash);
    }
    assert_eq!(path.last().unwrap().hash, "A14");
    // Everything above the floor is still there, and the downloader can look
    // headers up by height.
    for h in 7..=14u64 {
        assert!(t.path_at_height(h).is_some(), "height {} is missing", h);
    }
    assert!(t.path_at_height(3).is_none());
}

#[test]
fn side_branches_are_pruned_before_the_best_path() {
    let mut t = HeaderTree::new();
    feed(&mut t, branch("A", 6), 12, 0);
    feed(&mut t, branch("B", 4), 12, 0); // lighter side branch: 6 + 4 = 10
    feed(&mut t, branch("C", 2), 12, 0); // 12 headers: full
    t.refresh_best();
    assert_eq!(t.len(), 12);
    let best_before = hashes(&t.best_path());
    assert_eq!(best_before, ["A1", "A2", "A3", "A4", "A5", "A6"]);

    // Two more headers of the best branch: the side branches have to give way.
    let more: Vec<Block> = (7..=8).map(|i| hdr("A", i, i as u128 * 10)).collect();
    let (added, stop) = feed(&mut t, more, 12, 0);
    assert_eq!((added, stop), (2, None));
    assert!(t.len() <= 12);
    t.refresh_best();
    let path = t.best_path();
    assert_connected(&path);
    assert_eq!(path.len(), 8); // the best path lost nothing
    // No header is left without its parent.
    for h in ["B1", "B2", "B3", "B4", "C1", "C2"] {
        if let Some(b) = t.get(h) {
            let p = &b.previous_hash;
            assert!(p == "root" || t.contains(p), "{} lost its parent {}", h, p);
        }
    }
}

#[test]
fn a_header_whose_parent_is_gone_is_not_stored() {
    let mut t = HeaderTree::new();
    // A10 is far above the floor (0) and its parent A9 is not in the tree.
    assert_eq!(
        t.insert_bounded(hdr("A", 10, 100), 100, 0),
        Admit::Disconnected
    );
    assert!(t.is_empty());
    // Directly above our own chain it is fine: the parent is one of our blocks.
    assert_eq!(t.insert_bounded(hdr("A", 7, 70), 100, 6), Admit::Added);
    assert_eq!(t.insert_bounded(hdr("A", 7, 70), 100, 6), Admit::Known);
}

#[test]
fn pruning_never_changes_what_the_best_branch_is() {
    let mut t = two_branches(); // A is the heavier branch, 12 headers
    let best = hashes(&t.best_path());
    let removed = t.prune_to(7, 0);
    assert_eq!(removed, 5);
    assert_eq!(t.len(), 7);
    assert_eq!(hashes(&t.best_path()), best);
    // Nothing to do when the tree already fits.
    assert_eq!(t.prune_to(100, 0), 0);
    // Even a target that cannot be reached keeps the best path.
    t.prune_to(0, 0);
    assert_eq!(hashes(&t.best_path()), best);
}
