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
