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
    /// The tree is at its capacity and nothing may be pruned (what is left is
    /// the ancestry of the best branch); the header was NOT stored and the
    /// tree is exactly as it was.
    Full,
    /// The parent of the header is neither stored nor a block of our own
    /// chain (for example because the parent was pruned). The header was NOT
    /// stored and the tree was NOT changed in any way.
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
    /// `in_chain(height, hash)` tells whether the block with that hash is on OUR
    /// active chain at that height. Connectivity is defined with it: a stored
    /// header's parent is either stored too or is a block of our own chain.
    ///
    /// The order of the checks is part of the contract, nothing is changed
    /// before the header is known to be acceptable:
    ///
    /// 1. a header that is stored already is `Known`;
    /// 2. a header whose parent is neither stored nor on our chain is
    ///    `Disconnected`, and it never causes any pruning;
    /// 3. with room left the header is stored;
    /// 4. when the tree is full, what may be dropped is worked out first
    ///    (`removal_order`, nothing is touched). If it is less than the one place
    ///    that is needed the header is `Full` and the tree is exactly as it was;
    ///    otherwise only then headers are dropped and the header is stored.
    ///
    /// A caller that feeds a connected batch in order and stops at the first
    /// refusal keeps a connected prefix of the batch.
    pub fn insert_bounded(
        &mut self,
        header: Block,
        max_len: usize,
        in_chain: &dyn Fn(u64, &str) -> bool,
    ) -> Admit {
        if self.by_hash.contains_key(&header.hash) {
            return Admit::Known;
        }
        let parent_stored = self.by_hash.contains_key(&header.previous_hash);
        let parent_on_chain = header.index > 0 && in_chain(header.index - 1, &header.previous_hash);
        if !parent_stored && !parent_on_chain {
            return Admit::Disconnected;
        }
        let len = self.by_hash.len();
        if len >= max_len {
            // The branch this header extends is needed, besides the best one.
            let protected = self.protected_set(Some(&header.previous_hash), in_chain);
            let order = self.removal_order(&protected, in_chain);
            let needed = len + 1 - max_len; // at least one place
            if order.len() < needed {
                return Admit::Full; // nothing was touched
            }
            // Free about an eighth of the capacity at once, so that a full tree
            // is not scanned again for the very next header.
            let target = max_len.saturating_sub((max_len / 8).max(1));
            let take = len.saturating_sub(target).max(needed).min(order.len());
            self.remove_all(order.into_iter().take(take));
        }
        self.insert(header);
        Admit::Added
    }

    /// Drop headers until at most `target_len` are left (or nothing more may be
    /// dropped); returns how many were removed. See `removal_order` for what
    /// may be dropped and in which order.
    pub fn prune_to(&mut self, target_len: usize, in_chain: &dyn Fn(u64, &str) -> bool) -> usize {
        let len = self.by_hash.len();
        if len <= target_len {
            return 0;
        }
        let protected = self.protected_set(None, in_chain);
        let order = self.removal_order(&protected, in_chain);
        let take = (len - target_len).min(order.len());
        self.remove_all(order.into_iter().take(take))
    }

    /// The headers that must not be dropped: the ancestry of the best tip, and
    /// of `extra` (the parent of a header that is about to be stored), each
    /// followed back through the parent links down to where it meets our own
    /// chain (or to its oldest stored header). The walk never uses heights.
    /// A header that is itself a block of our chain is not protected: our chain
    /// has that block, and a child of it counts as connected through `in_chain`.
    fn protected_set(
        &self,
        extra: Option<&str>,
        in_chain: &dyn Fn(u64, &str) -> bool,
    ) -> HashSet<String> {
        let mut protected: HashSet<String> = HashSet::new();
        let starts = [
            self.best_tip().map(|b| b.hash.clone()),
            extra.map(|h| h.to_string()),
        ];
        for start in starts.into_iter().flatten() {
            let mut cur = match self.get(&start) {
                Some(b) => b,
                None => continue,
            };
            loop {
                if in_chain(cur.index, &cur.hash) {
                    break;
                }
                if !protected.insert(cur.hash.clone()) {
                    break; // walked already
                }
                match self.get(&cur.previous_hash) {
                    Some(p) if p.index + 1 == cur.index => cur = p,
                    _ => break,
                }
            }
        }
        protected
    }

    /// The headers that may be dropped, best candidates first. Pure: nothing
    /// is changed. Never a protected header. Never chosen by height alone.
    ///
    /// 1. Headers that are blocks of our own chain: redundant, lowest first.
    /// 2. Everything else that is not protected (side branches), NEWEST arrival
    ///    first. A child always arrives after its parent, so the tips of a side
    ///    branch go before its base and no header is left without its parent.
    fn removal_order(
        &self,
        protected: &HashSet<String>,
        in_chain: &dyn Fn(u64, &str) -> bool,
    ) -> Vec<String> {
        let mut redundant: Vec<(u64, String)> = Vec::new();
        let mut side: Vec<(u64, String)> = Vec::new();
        for (hash, (arrival, b)) in &self.by_hash {
            if protected.contains(hash) {
                continue;
            }
            if in_chain(b.index, hash) {
                redundant.push((b.index, hash.clone()));
            } else {
                side.push((*arrival, hash.clone()));
            }
        }
        // Lowest first: what is dropped is then always the start of the best
        // path, never a hole in the middle of it (and the order is the same on
        // every run, whatever the hash map's iteration order is).
        redundant.sort_unstable();
        side.sort_unstable_by(|a, b| b.cmp(a)); // newest first
        redundant
            .into_iter()
            .chain(side)
            .map(|(_, h)| h)
            .collect()
    }

    /// Remove the given headers, keep the cached best path in step with the
    /// stored headers, and return how many were removed.
    fn remove_all<I: Iterator<Item = String>>(&mut self, hashes: I) -> usize {
        let mut removed = 0;
        for h in hashes {
            if self.by_hash.remove(&h).is_some() {
                removed += 1;
            }
        }
        if removed > 0 {
            // Only headers of our own chain can be removed from the best path,
            // and the lowest ones go first, so they are a prefix of it. Should
            // a hole appear anyway, the path is rebuilt from the tree.
            let by_hash = &self.by_hash;
            let gone = self.path.iter().take_while(|h| !by_hash.contains_key(*h)).count();
            self.path.drain(..gone);
            if self.path.iter().any(|h| !by_hash.contains_key(h)) {
                self.path.clear();
            }
            self.refresh_best();
        }
        removed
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
