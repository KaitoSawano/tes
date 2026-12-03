// Copyright (c) 2026 Aldianokto
// Distributed under the Apache License, see the accompanying
// file LICENSE or https://www.apache.org/licenses/LICENSE-2.0.

//! Two-stage commit-reveal mempool.
//!
//! Stage 1 (commit): the sender announces only `commitment_hash =
//! xephash(tx_bytes || salt)`. The transaction, and therefore the public key
//! inside its witness, stays hidden.
//! Stage 2 (reveal): at least `MIN_COMMIT_DELAY` blocks later (and at most
//! `MAX_COMMIT_EXPIRY` blocks later) the sender publishes the transaction and
//! the salt. A party that only learns the public key at reveal time cannot
//! get a conflicting transaction committed earlier, which defeats
//! front-running by an attacker who can derive a secret key from a public key.
//!
//! Note: the delay is measured in blocks observed by this pool (mempool
//! policy). To make the rule binding for every node, commitments would have to
//! be included in blocks as well; that is a possible future consensus rule.

use std::collections::BTreeMap; // ordered, deterministic maps

use crate::consensus::validate_and_apply_tx_in; // dry-run validation
use crate::error::ConsensusError; // errors
use crate::params::ConsensusParams; // chain parameters
use crate::state::{Overlay, State}; // read-only state access
use crate::types::{Hash32, Transaction}; // data types
use crate::util::xephash_concat; // hashing

/// Blocks that must pass between commit and reveal.
pub const MIN_COMMIT_DELAY: u64 = 2;
/// Blocks after which an unrevealed commitment is dropped.
pub const MAX_COMMIT_EXPIRY: u64 = 144;
/// Maximum number of pending commitments.
pub const MAX_PENDING_COMMITS: usize = 10_000;
/// Salt length in bytes (must come from a secure random source).
pub const SALT_LEN: usize = 32;

/// Stage-1 message: only the commitment hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitTx {
    /// `xephash(tx.to_bytes() || salt)`.
    pub commitment_hash: Hash32,
}

impl CommitTx {
    /// Compute the commitment of `tx` and `salt`.
    pub fn compute_commitment(
        tx: &Transaction,
        salt: &[u8; SALT_LEN],
    ) -> Result<Hash32, ConsensusError> {
        let tx_bytes = tx.to_bytes()?; // full encoding incl. witness
        let parts: [&[u8]; 2] = [&tx_bytes, salt]; // tx bytes first, then the salt
        Ok(xephash_concat(&parts))
    }

    /// Build the commit message for `tx` + `salt`.
    pub fn new(tx: &Transaction, salt: &[u8; SALT_LEN]) -> Result<Self, ConsensusError> {
        Ok(CommitTx {
            commitment_hash: Self::compute_commitment(tx, salt)?,
        })
    }

    /// Wire encoding (the 32 hash bytes).
    pub fn to_bytes(&self) -> Vec<u8> {
        self.commitment_hash.to_vec()
    }

    /// Decode; the input must be exactly 32 bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ConsensusError> {
        let commitment_hash: Hash32 = bytes
            .try_into()
            .map_err(|_| ConsensusError::Malformed("commit must be 32 bytes"))?;
        Ok(CommitTx { commitment_hash })
    }
}

/// Pending commitments plus the revealed transactions that are ready for mining.
#[derive(Debug, Default)]
pub struct MempoolCommitPool {
    commits: BTreeMap<Hash32, u64>, // commitment -> height at which it was seen
    ready: Vec<Transaction>,        // revealed and validated transactions
}

impl MempoolCommitPool {
    /// Empty pool.
    pub fn new() -> Self {
        MempoolCommitPool {
            commits: BTreeMap::new(),
            ready: Vec::new(),
        }
    }

    /// Number of pending commitments.
    pub fn pending_commits(&self) -> usize {
        self.commits.len()
    }

    /// Number of revealed transactions waiting to be mined.
    pub fn ready_count(&self) -> usize {
        self.ready.len()
    }

    /// Remove commitments older than `MAX_COMMIT_EXPIRY`; returns how many.
    pub fn purge_expired(&mut self, current_height: u64) -> usize {
        let before = self.commits.len();
        // Keep a commitment while its age is within the limit. A height that
        // moved backwards (reorg) gives age 0 through saturating_sub.
        self.commits
            .retain(|_, seen| current_height.saturating_sub(*seen) <= MAX_COMMIT_EXPIRY);
        before.saturating_sub(self.commits.len())
    }

    /// Stage 1: register a commitment seen at `current_height`.
    pub fn submit_commit(
        &mut self,
        commit: &CommitTx,
        current_height: u64,
    ) -> Result<(), ConsensusError> {
        if self.commits.contains_key(&commit.commitment_hash) {
            return Err(ConsensusError::CommitDuplicate);
        }
        if self.commits.len() >= MAX_PENDING_COMMITS {
            self.purge_expired(current_height); // free space first
            if self.commits.len() >= MAX_PENDING_COMMITS {
                return Err(ConsensusError::CommitPoolFull);
            }
        }
        self.commits.insert(commit.commitment_hash, current_height);
        Ok(())
    }

    /// Stage 2: reveal `tx` + `salt`. On success the commitment is consumed
    /// and the (dry-run validated) transaction becomes ready for mining.
    /// On a validation failure the commitment stays until it expires.
    pub fn reveal(
        &mut self,
        state: &State,
        params: &ConsensusParams,
        tx: Transaction,
        salt: &[u8; SALT_LEN],
        current_height: u64,
    ) -> Result<Hash32, ConsensusError> {
        let commitment = CommitTx::compute_commitment(&tx, salt)?;
        let seen = *self
            .commits
            .get(&commitment)
            .ok_or(ConsensusError::CommitNotFound)?;
        // Age in blocks; a negative age (height went backwards) counts as too early.
        let age = current_height
            .checked_sub(seen)
            .ok_or(ConsensusError::RevealTooEarly)?;
        if age < MIN_COMMIT_DELAY {
            return Err(ConsensusError::RevealTooEarly);
        }
        if age > MAX_COMMIT_EXPIRY {
            self.commits.remove(&commitment); // expired: drop it
            return Err(ConsensusError::CommitExpired);
        }
        // Dry run on a scratch overlay: the pool never holds an invalid transaction.
        let mut overlay = Overlay::new(state);
        validate_and_apply_tx_in(&mut overlay, &tx, params, current_height)?;
        let txid = tx.txid();
        self.commits.remove(&commitment); // consumed
        self.ready.push(tx);
        Ok(txid)
    }

    /// Take up to `max` revealed transactions (oldest first) for a block template.
    pub fn drain_ready(&mut self, max: usize) -> Vec<Transaction> {
        let take = max.min(self.ready.len());
        self.ready.drain(..take).collect()
    }
}
