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
use std::collections::HashMap;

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
