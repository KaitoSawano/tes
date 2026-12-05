// Copyright (c) 2026 Aldianokto
// Distributed under the Apache License, see the accompanying
// file LICENSE or https://www.apache.org/licenses/LICENSE-2.0.

//! Mempool cleanup after a new block, and the mempool after a reorganization.
//!
//! * `prune_mempool_with_reasons` drops exactly what a block made unusable and
//!   says why (`already_confirmed`, `nonce_already_used`, `nonce_gap`,
//!   `insufficient_balance`, ...); a valid pending transaction always stays.
//! * `requeue_after_reorg` gives the transactions of the abandoned blocks back
//!   and keeps the pending ones; a transaction that the new chain confirmed
//!   does not come back.

use serial_test::serial;
use std::collections::BTreeMap;
use std::sync::Mutex;
use xepay::blockchain::{Blockchain, PruneReason};
use xepay::ed25519::{address, keypair::KeyPair};
use xepay::p2p::sync::rollback_to_height;
use xepay::storage::Account;
use xepay::transaction::Transaction;

static ENV_MUTEX: Mutex<()> = Mutex::new(());

fn with_temp_datadir<F: FnOnce()>(f: F) {
    let _guard = ENV_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir failed");
    std::env::set_var("XEPC_DATADIR", dir.path());
    f();
    std::env::remove_var("XEPC_DATADIR");
}

const FEE: u64 = 1_000_000; // 0.01 coin

struct Wallet {
    kp: KeyPair,
    from: String,
}

/// A wallet with `balance` and account nonce `nonce`, written into the state.
fn wallet(chain: &mut Blockchain, balance: u64, nonce: u64) -> Wallet {
    let kp = KeyPair::generate().expect("keypair");
    let from = address::address_from_public_key(&kp.public_key).expect("address");
    set_account(chain, &kp, &from, balance, nonce);
    Wallet { kp, from }
}

/// (Re)write the account of `from`: after `nonce` transactions the account
/// expects key number `nonce` (key rotation); a new account the address key.
fn set_account(chain: &mut Blockchain, kp: &KeyPair, from: &str, balance: u64, nonce: u64) {
    let auth_hash = if nonce == 0 {
        Vec::new()
    } else {
        let next_key = kp.key_at(nonce).expect("key");
        address::pubkey_hash20(&next_key.public_key)
            .expect("hash")
            .to_vec()
    };
    chain
        .state
        .update_account(
            from,
            &Account {
                nonce,
                balance,
                immature_rewards: BTreeMap::new(),
                code: Vec::new(),
                storage: BTreeMap::new(),
                auth_hash,
            },
        )
        .expect("write account");
}

fn receiver() -> String {
    let kp = KeyPair::generate().expect("keypair");
    address::address_from_public_key(&kp.public_key).expect("address")
}

fn signed(w: &Wallet, to: &str, amount: u64, nonce: u64) -> Transaction {
    // `sign` takes the wallet seed and uses key number `nonce` itself.
    let mut tx = Transaction::new(&w.from, to, amount, FEE, nonce);
    tx.sign(&w.kp.secret_key_hex()).expect("sign");
    tx
}

fn txids(chain: &Blockchain) -> Vec<String> {
    chain.mempool.iter().map(|t| t.txid.clone()).collect()
}

// ---------------------------------------------------------------- cleanup

#[test]
#[serial]
fn a_transaction_that_went_into_the_block_is_removed_as_confirmed() {
    with_temp_datadir(|| {
        let mut chain = Blockchain::new();
        let w = wallet(&mut chain, 1_000_000_000, 0);
        let to = receiver();
        let tx = signed(&w, &to, 500_000_000, 0);
        chain.add_transaction_checked(tx.clone()).expect("accepted");
        assert_eq!(txids(&chain), vec![tx.txid.clone()]);

        chain.mine_pending().expect("a block");
        assert!(
            chain.chain.last().unwrap().transactions.iter().any(|t| t.txid == tx.txid),
            "the block contains the transaction"
        );
        assert!(chain.mempool.is_empty(), "a confirmed transaction leaves the mempool");
        assert_eq!(chain.nonce_of(&w.from), 1);

        // The same transaction shows up again (a peer relays it): the cleanup
        // names it as confirmed by the tip, not as "unusable".
        chain.mempool.push(tx.clone());
        let removed = chain.prune_mempool_with_reasons();
        assert_eq!(removed, vec![(tx.txid.clone(), PruneReason::AlreadyConfirmed)]);
        assert!(chain.mempool.is_empty());
    });
}

#[test]
#[serial]
fn valid_pending_transactions_of_every_sender_stay() {
    with_temp_datadir(|| {
        let mut chain = Blockchain::new();
        let a = wallet(&mut chain, 1_000_000_000, 0);
        let b = wallet(&mut chain, 1_000_000_000, 0);
        let to = receiver();
        let a0 = signed(&a, &to, 100_000_000, 0);
        let b0 = signed(&b, &to, 100_000_000, 0);
        let b1 = signed(&b, &to, 100_000_000, 1);
        chain.mempool.push(a0.clone());
        chain.mempool.push(b0.clone());
        chain.mempool.push(b1.clone());

        // Nothing happened to the state: nothing is removed.
        assert!(chain.prune_mempool_with_reasons().is_empty());
        assert_eq!(chain.mempool.len(), 3);

        // `a`'s transaction is confirmed elsewhere (its nonce is used now). The
        // two valid entries of `b`, with consecutive nonces, stay.
        set_account(&mut chain, &a.kp, &a.from, 899_000_000, 1);
        let removed = chain.prune_mempool_with_reasons();
        assert_eq!(removed, vec![(a0.txid.clone(), PruneReason::NonceAlreadyUsed)]);
        assert_eq!(txids(&chain), vec![b0.txid.clone(), b1.txid.clone()]);
    });
}

#[test]
#[serial]
fn consecutive_nonces_are_not_removed_by_mistake() {
    with_temp_datadir(|| {
        let mut chain = Blockchain::new();
        let w = wallet(&mut chain, 1_000_000_000, 0);
        let to = receiver();
        let txs: Vec<Transaction> = (0..3).map(|n| signed(&w, &to, 100_000_000, n)).collect();
        for t in &txs {
            chain.mempool.push(t.clone());
        }
        assert!(chain.prune_mempool_with_reasons().is_empty());

        // Nonce 0 was mined: only that one goes, 1 and 2 are next in line.
        set_account(&mut chain, &w.kp, &w.from, 899_000_000, 1);
        let removed = chain.prune_mempool_with_reasons();
        assert_eq!(removed, vec![(txs[0].txid.clone(), PruneReason::NonceAlreadyUsed)]);
        assert_eq!(txids(&chain), vec![txs[1].txid.clone(), txs[2].txid.clone()]);
    });
}

#[test]
#[serial]
fn a_balance_that_fits_exactly_stays_and_the_rest_of_the_queue_goes() {
    with_temp_datadir(|| {
        let mut chain = Blockchain::new();
        // Exactly one transfer of 0.9 coin plus its fee.
        let w = wallet(&mut chain, 90_000_000 + FEE, 0);
        let to = receiver();
        let t0 = signed(&w, &to, 90_000_000, 0);
        let t1 = signed(&w, &to, 90_000_000, 1);
        let t2 = signed(&w, &to, 1_000_000, 2);
        for t in [&t0, &t1, &t2] {
            chain.mempool.push(t.clone());
        }
        let removed = chain.prune_mempool_with_reasons();
        assert_eq!(
            removed,
            vec![
                (t1.txid.clone(), PruneReason::InsufficientBalance),
                (t2.txid.clone(), PruneReason::FollowsDroppedTx),
            ]
        );
        assert_eq!(txids(&chain), vec![t0.txid.clone()]);
    });
}

#[test]
#[serial]
fn a_nonce_gap_and_a_nonce_conflict_are_named() {
    with_temp_datadir(|| {
        let mut chain = Blockchain::new();
        let w = wallet(&mut chain, 1_000_000_000, 0);
        let to = receiver();
        let t0 = signed(&w, &to, 10_000_000, 0);
        let t0b = signed(&w, &to, 20_000_000, 0); // same nonce as t0
        let t2 = signed(&w, &to, 10_000_000, 2); // nonce 1 is missing
        let t3 = signed(&w, &to, 10_000_000, 3);
        for t in [&t0, &t0b, &t2, &t3] {
            chain.mempool.push(t.clone());
        }
        let removed = chain.prune_mempool_with_reasons();
        assert_eq!(
            removed,
            vec![
                (t0b.txid.clone(), PruneReason::NonceAlreadyUsed),
                (t2.txid.clone(), PruneReason::NonceGap),
                (t3.txid.clone(), PruneReason::FollowsDroppedTx),
            ]
        );
        assert_eq!(txids(&chain), vec![t0.txid.clone()]);
    });
}

#[test]
#[serial]
fn several_blocks_in_a_row_leave_the_mempool_and_the_state_consistent() {
    with_temp_datadir(|| {
        let mut chain = Blockchain::new();
        let w = wallet(&mut chain, 1_000_000_000, 0);
        let to = receiver();
        let mut paid = 0u64;
        for n in 0..3u64 {
            let tx = signed(&w, &to, 100_000_000, n);
            chain.add_transaction_checked(tx.clone()).expect("accepted");
            chain.mine_pending().expect("a block");
            paid += 100_000_000 + FEE;
            assert!(chain.mempool.is_empty(), "block {}: the mempool is empty", n + 1);
            assert_eq!(chain.nonce_of(&w.from), n + 1);
            // A confirmed transaction does not come back through admission.
            assert!(chain.add_transaction_checked(tx).is_err());
            assert!(chain.mempool.is_empty());
        }
        assert_eq!(chain.mature_balance(&w.from), 1_000_000_000 - paid);
    });
}

// ----------------------------------------------------------------- reorg

#[test]
#[serial]
fn transactions_of_an_abandoned_block_come_back_and_pending_ones_stay() {
    with_temp_datadir(|| {
        let mut chain = Blockchain::new();
        let a = wallet(&mut chain, 1_000_000_000, 0);
        let b = wallet(&mut chain, 1_000_000_000, 0);
        let to = receiver();
        chain.mine_pending().expect("block 1");
        // Two consecutive transactions of `a` are mined in block 2.
        let a0 = signed(&a, &to, 100_000_000, 0);
        let a1 = signed(&a, &to, 100_000_000, 1);
        chain.add_transaction_checked(a0.clone()).expect("a0");
        chain.add_transaction_checked(a1.clone()).expect("a1");
        chain.mine_pending().expect("block 2");
        let block2 = chain.chain[2].clone();
        assert!(block2.transactions.iter().any(|t| t.txid == a0.txid));
        assert!(block2.transactions.iter().any(|t| t.txid == a1.txid));

        // The branch with block 2 is abandoned. Meanwhile `b` has a pending one.
        rollback_to_height(&mut chain, 1).expect("rollback");
        let b0 = signed(&b, &to, 100_000_000, 0);
        chain.add_transaction_checked(b0.clone()).expect("b0");

        let (admitted, tried) = chain.requeue_after_reorg(&[block2]);
        assert_eq!((admitted, tried), (3, 3));
        let ids = txids(&chain);
        // The abandoned ones first, in nonce order, then the pending one.
        assert_eq!(ids, vec![a0.txid.clone(), a1.txid.clone(), b0.txid.clone()]);
    });
}

#[test]
#[serial]
fn a_transaction_that_the_new_chain_confirmed_does_not_come_back() {
    with_temp_datadir(|| {
        let mut chain = Blockchain::new();
        let a = wallet(&mut chain, 1_000_000_000, 0);
        let to = receiver();
        let a0 = signed(&a, &to, 100_000_000, 0);
        chain.add_transaction_checked(a0.clone()).expect("a0");
        chain.mine_pending().expect("block 1 confirms it");
        let block1 = chain.chain[1].clone();

        // The abandoned branch also contained it, but the active chain has it
        // as well (its nonce is used): it must not return to the mempool.
        let (admitted, tried) = chain.requeue_after_reorg(&[block1]);
        assert_eq!((admitted, tried), (0, 1));
        assert!(chain.mempool.is_empty());
    });
}

#[test]
#[serial]
fn a_reorganization_that_changes_nothing_keeps_every_pending_transaction() {
    with_temp_datadir(|| {
        let mut chain = Blockchain::new();
        let a = wallet(&mut chain, 1_000_000_000, 0);
        let to = receiver();
        let t0 = signed(&a, &to, 100_000_000, 0);
        let t1 = signed(&a, &to, 100_000_000, 1);
        chain.add_transaction_checked(t0.clone()).expect("t0");
        chain.add_transaction_checked(t1.clone()).expect("t1");
        let before: Vec<(String, u64)> = chain.mempool.iter().map(|t| (t.txid.clone(), t.nonce)).collect();

        let (admitted, tried) = chain.requeue_after_reorg(&[]);
        assert_eq!((admitted, tried), (2, 2));
        let after: Vec<(String, u64)> = chain.mempool.iter().map(|t| (t.txid.clone(), t.nonce)).collect();
        assert_eq!(before, after);
    });
}
