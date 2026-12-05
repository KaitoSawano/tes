// Copyright (c) 2026 Aldianokto
// Distributed under the Apache License, see the accompanying
// file LICENSE or https://www.apache.org/licenses/LICENSE-2.0.

//! Validated headers kept as a TREE, not as one flat list.
//!
//! Peers can announce different branches. A flat list with "one header per
//! height, the one with the most work" mixes them: at a height where branch A
//! is ahead it keeps A's header, at the next height where B is ahead it keeps
//! B's, and the result is a sequence in which a header's parent is NOT the
//! header below it. A downloader following that sequence asks for blocks that
//! do not connect to each other and can stall.
//!
//! Here every header is stored by hash with its parent link. The branch to
//! follow is chosen by cumulative chainwork of its TIP and returned as the
//! path from that tip back through `previous_hash` links, so every element is
//! the child of the one before it. A branch that later overtakes simply
//! becomes the best path; nothing is thrown away when it is not the best yet.

use crate::block::Block;
use std::collections::{HashMap, HashSet};

/// What `insert_bounded` did with one header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admit {
    /// The header is new and was stored.
    Added,
    /// The header was stored already; nothing changed.
    Known,
    /// The tree is at its capacity and nothing could be pruned; the header was
    /// NOT stored and the tree is unchanged.
    Full,
    /// The parent of the header is not in the tree although it has to be (it
    /// is above the height of our own chain, so it cannot be a block we hold):
    /// for example because the parent was pruned. The header was NOT stored.
    Disconnected,
}

#[derive(Debug, Default)]
pub struct HeaderTree {
    /// hash -> (arrival number, header). The arrival number breaks ties in
    /// favour of the branch that was seen first.
    by_hash: HashMap<String, (u64, Block)>,
    next_arrival: u64,
    /// Hashes of the best branch in ascending height order; every entry is the
    /// child of the one before it. Kept up to date by `refresh_best`.
    path: Vec<String>,
}

impl HeaderTree {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.by_hash.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_hash.is_empty()
    }

    pub fn contains(&self, hash: &str) -> bool {
        self.by_hash.contains_key(hash)
    }

    pub fn get(&self, hash: &str) -> Option<&Block> {
        self.by_hash.get(hash).map(|(_, b)| b)
    }

    /// Store a header that was already validated against its parent. Returns
    /// `true` when it is new. The best branch is NOT recomputed here; call
    /// `refresh_best` after a batch.
    pub fn insert(&mut self, header: Block) -> bool {
        if self.by_hash.contains_key(&header.hash) {
            return false;
        }
        let arrival = self.next_arrival;
        self.next_arrival = self.next_arrival.saturating_add(1);
        self.by_hash.insert(header.hash.clone(), (arrival, header));
        true
    }

    /// Like `insert`, but the tree never holds more than `max_len` headers.
    ///
    /// The capacity is checked for EVERY header, right before it is stored. When
    /// the tree is full it is pruned first (see `prune_to`; `floor_height` is
    /// the height of our own active chain). If that frees no room the header is
    /// refused with `Admit::Full` and nothing is changed. A caller that feeds a
    /// connected batch in order and stops at the first `Full` keeps a connected
    /// prefix of the batch, so the tree is consistent after a partial batch too.
    pub fn insert_bounded(&mut self, header: Block, max_len: usize, floor_height: u64) -> Admit {
        if self.by_hash.contains_key(&header.hash) {
            return Admit::Known;
        }
        if self.by_hash.len() >= max_len {
            // Make the best path current first, so that headers of the batch
            // being stored are protected if they are the heaviest branch.
            self.refresh_best();
            // Free about an eighth of the capacity at once, so a full tree is
            // not scanned again for the very next header.
            let target = max_len.saturating_sub((max_len / 8).max(1));
            self.prune_to(target, floor_height);
            if self.by_hash.len() >= max_len {
                return Admit::Full;
            }
        }
        // Every stored header is connected: its parent is stored too, unless
        // the parent is a block of our own chain (height <= floor_height).
        let parent_in_chain = header.index <= floor_height.saturating_add(1);
        if !parent_in_chain && !self.by_hash.contains_key(&header.previous_hash) {
            return Admit::Disconnected;
        }
        self.insert(header);
        Admit::Added
    }

    /// Drop headers until at most `target_len` are left (or nothing more may be
    /// dropped); returns how many were removed. What is dropped, in this order:
    ///
    /// 1. headers at or below `floor_height`: our own chain already has these
    ///    blocks, so nobody needs their headers any more;
    /// 2. headers that are not on the best path (side branches), NEWEST arrival
    ///    first. A child always arrives after its parent, so this removes the
    ///    tips of a side branch before its base and never leaves a header
    ///    without its parent.
    ///
    /// Headers of the best path ABOVE the floor are never dropped: the block
    /// download follows them. The best path stays a connected sequence.
    pub fn prune_to(&mut self, target_len: usize, floor_height: u64) -> usize {
        let before = self.by_hash.len();
        if before <= target_len {
            return 0;
        }
        // 1. Everything our chain has already.
        self.by_hash.retain(|_, (_, b)| b.index > floor_height);
        // The path is ascending, so the removed headers are a prefix of it.
        let by_hash = &self.by_hash;
        self.path.retain(|h| by_hash.contains_key(h));

        // 2. Side branches, newest (tips) first.
        if self.by_hash.len() > target_len {
            let on_path: HashSet<&String> = self.path.iter().collect();
            let mut side: Vec<(u64, String)> = self
                .by_hash
                .iter()
                .filter(|(h, _)| !on_path.contains(h))
                .map(|(h, (arrival, _))| (*arrival, h.clone()))
                .collect();
            side.sort_unstable_by(|a, b| b.cmp(a)); // newest first
            let excess = self.by_hash.len() - target_len;
            for (_, h) in side.into_iter().take(excess) {
                self.by_hash.remove(&h);
            }
        }
        // The best path must still be connected: if a header in the middle of
        // it is gone (it never is, by the rules above) rebuild it.
        if self.path.iter().any(|h| !self.by_hash.contains_key(h)) {
            self.path.clear();
        }
        self.refresh_best();
        before - self.by_hash.len()
    }

    /// The tip with the most cumulative chainwork (the earliest arrival wins a tie).
    fn best_tip(&self) -> Option<&Block> {
        self.by_hash
            .values()
            .max_by(|a, b| a.1.chainwork.cmp(&b.1.chainwork).then(b.0.cmp(&a.0)))
            .map(|(_, b)| b)
    }

    /// From `tip` back through the parent links, newest first. Stops when the
    /// parent is `stop_hash` (second value `true`) or is not stored (`false`).
    /// The walk is bounded by the number of stored headers.
    fn walk_back<'a>(&'a self, tip: &'a Block, stop_hash: Option<&str>) -> (Vec<&'a Block>, bool) {
        let mut out: Vec<&Block> = vec![tip];
        let mut cur = tip;
        while out.len() <= self.by_hash.len() {
            if Some(cur.previous_hash.as_str()) == stop_hash {
                return (out, true);
            }
            match self.get(&cur.previous_hash) {
                Some(p) if p.index + 1 == cur.index => {
                    out.push(p);
                    cur = p;
                }
                _ => return (out, false),
            }
        }
        (out, false)
    }

    /// Recompute the best branch: the one whose tip has the most cumulative
    /// chainwork, as a connected path (every header is the child of the one
    /// before it). When the new best tip extends the current path only the new
    /// part is added; when a different branch took the lead the path is rebuilt
    /// from that branch.
    pub fn refresh_best(&mut self) {
        let tip_hash = match self.best_tip() {
            Some(t) => t.hash.clone(),
            None => {
                self.path.clear();
                return;
            }
        };
        if self.path.last() == Some(&tip_hash) {
            return; // nothing changed
        }
        let last = self.path.last().cloned();
        let (new_hashes, extends) = {
            let tip = match self.by_hash.get(&tip_hash) {
                Some((_, b)) => b,
                None => return,
            };
            let (back, extends) = self.walk_back(tip, last.as_deref());
            let hashes: Vec<String> = back.iter().rev().map(|b| b.hash.clone()).collect();
            (hashes, extends)
        };
        if extends {
            self.path.extend(new_hashes);
        } else {
            self.path = new_hashes;
        }
    }

    pub fn path_is_empty(&self) -> bool {
        self.path.is_empty()
    }

    /// The tip of the best branch.
    pub fn path_tip(&self) -> Option<&Block> {
        self.path.last().and_then(|h| self.get(h))
    }

    /// The header of the best branch at `height` (a path has one header per
    /// height, so the position follows from the height of its first header).
    pub fn path_at_height(&self, height: u64) -> Option<&Block> {
        let base = self.get(self.path.first()?)?.index;
        let offset = usize::try_from(height.checked_sub(base)?).ok()?;
        let b = self.get(self.path.get(offset)?)?;
        if b.index == height {
            Some(b)
        } else {
            None
        }
    }

    /// The best branch as blocks, ascending (for tests and diagnostics).
    pub fn best_path(&self) -> Vec<Block> {
        self.path
            .iter()
            .filter_map(|h| self.get(h).cloned())
            .collect()
    }
}
