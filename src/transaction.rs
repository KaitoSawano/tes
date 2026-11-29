// Copyright (c) 2026 Aldianokto
// Distributed under the Apache License, see the accompanying
// file LICENSE or https://www.apache.org/licenses/LICENSE-2.0.

//! Account-based transaction model with per-address nonces.

use serde::{Deserialize, Serialize};
use xepay_crypto::sha3_256_hex;

use crate::consensus::rules;
use crate::consensus::spec;
use crate::ed25519::address;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub txid: String,
    pub from: String,
    pub to: String,
    pub amount: u64,
    pub fee: u64,
    pub nonce: u64,
    pub note: String,
    /// Raw Ed25519 public key (32 bytes) of the key that signs this
    /// transaction. Stored as bytes, not hex, so the transaction size is not
    /// doubled by hex encoding. It is carried by EVERY transaction because the
    /// key changes after each one (auto key-rotation).
    #[serde(default)]
    pub public_key: Vec<u8>,
    /// Raw Ed25519 signature (64 bytes). Stored as bytes, not hex.
    #[serde(default)]
    pub signature: Vec<u8>,
    /// Hash (20 bytes) of the public key that must sign the sender's NEXT
    /// transaction. It is covered by the signature. Empty only for the
    /// special coinbase / genesis transactions.
    #[serde(default)]
    pub next_auth_hash: Vec<u8>,
    pub output_script: String,
}

impl Transaction {
    pub fn new(from: &str, to: &str, amount: u64, fee: u64, nonce: u64) -> Self {
        Self::new_with_note(from, to, amount, fee, nonce, String::new())
    }

    pub fn new_with_note(
        from: &str,
        to: &str,
        amount: u64,
        fee: u64,
        nonce: u64,
        note: String,
    ) -> Self {
        Self {
            txid: String::new(),
            from: from.into(),
            to: to.into(),
            amount,
            fee,
            nonce,
            note,
            public_key: Vec::new(),
            signature: Vec::new(),
            next_auth_hash: Vec::new(),
            output_script: String::new(),
        }
        .finalize()
    }

    /// Create a transaction that carries an on-chain message.
    ///
    /// The transaction is a self-send (from == to) with a minimal amount
    /// so that the value is returned to the sender, mirroring the OP_RETURN
    /// convention. The message is stored in the `note` field prefixed with
    /// `[MSG]` followed by a hex-encoded payload.
    pub fn new_message(
        sender: &str,
        fee: u64,
        nonce: u64,
        message: &str,
    ) -> Result<Self, String> {
        if message.is_empty() {
            return Err("message must not be empty".into());
        }
        if message.len() > rules::MAX_MESSAGE_LEN {
            return Err(format!(
                "message exceeds {} bytes",
                rules::MAX_MESSAGE_LEN
            ));
        }

        let hex_payload = hex::encode(message.as_bytes());
        let note = format!("{}{}", rules::MESSAGE_PREFIX, hex_payload);

        if note.len() > rules::max_note_len_latest() {
            return Err("encoded message exceeds note size limit".into());
        }

        Ok(Self::new_with_note(
            sender,
            sender,
            rules::MIN_MESSAGE_AMOUNT,
            fee,
            nonce,
            note,
        ))
    }

    fn finalize(mut self) -> Self {
        self.txid = self.compute_txid();
        self
    }

    pub fn coinbase(note: String) -> Self {
        Self {
            txid: String::new(),
            from: "COINBASE".into(),
            to: "MINER".into(),
            amount: 0,
            fee: 0,
            nonce: 0,
            note,
            public_key: Vec::new(),
            signature: Vec::new(),
            next_auth_hash: Vec::new(),
            output_script: String::new(),
        }
        .finalize()
    }

    pub fn secret(note: String) -> Self {
        Self {
            txid: String::new(),
            from: "GENESIS".into(),
            to: "XEPC".into(),
            amount: 0,
            fee: 0,
            nonce: 0,
            note,
            public_key: Vec::new(),
            signature: Vec::new(),
            next_auth_hash: Vec::new(),
            output_script: String::new(),
        }
        .finalize()
    }

    /// Return true if this transaction is an on-chain message.
    pub fn is_message_tx(&self) -> bool {
        self.note.starts_with(rules::MESSAGE_PREFIX)
    }

    /// Decode the message body from a message transaction.
    pub fn extract_message(&self) -> Option<String> {
        if !self.is_message_tx() {
            return None;
        }

        let body = &self.note[rules::MESSAGE_PREFIX.len()..];
        let bytes = hex::decode(body).ok()?;
        String::from_utf8(bytes).ok()
    }

    pub fn compute_txid(&self) -> String {
        let mut payload = Vec::new();
        payload.extend_from_slice(self.from.as_bytes());
        payload.push(0);
        payload.extend_from_slice(self.to.as_bytes());
        payload.push(0);
        payload.extend_from_slice(&self.amount.to_be_bytes());
        payload.extend_from_slice(&self.fee.to_be_bytes());
        payload.extend_from_slice(&self.nonce.to_be_bytes());
        payload.extend_from_slice(self.note.as_bytes());
        payload.push(0);
        payload.extend_from_slice(&self.public_key);
        payload.extend_from_slice(&self.signature);
        // Empty for coinbase / genesis, so their txids are unchanged.
        payload.extend_from_slice(&self.next_auth_hash);
        payload.extend_from_slice(self.output_script.as_bytes());
        sha3_256_hex(&payload)
    }

    /// The digest that is signed. It is domain separated ("XEPAY_TX_V1"), binds
    /// the chain (replay protection), the algorithm id and the hash of the next
    /// key. The free-form note is last so the fixed fields cannot be shifted.
    pub fn signing_hash(&self) -> String {
        let chain_id = spec::current_network().magic_hex();
        let payload = format!(
            "XEPAY_TX_V1|{}|{:02x}|{}|{}|{}|{}|{}|{}|{}",
            chain_id,
            crate::ed25519::ALGO_ED25519,
            self.from,
            self.to,
            self.amount,
            self.fee,
            self.nonce,
            hex::encode(&self.next_auth_hash),
            self.note,
        );
        sha3_256_hex(payload.as_bytes())
    }

    /// Sign with the wallet key `secret_hex` (see `sign_opt`).
    pub fn sign(&mut self, secret_hex: &str) -> Result<(), String> {
        self.sign_opt(secret_hex, true)
    }

    /// Sign the transaction with auto key-rotation.
    ///
    /// `secret_hex` is the wallet master seed. The transaction is signed with
    /// key number `nonce` and `next_auth_hash` is set to the hash of key number
    /// `nonce + 1`. The public key is ALWAYS included, because a rotated key
    /// cannot be looked up on chain; `include_public_key` is only kept so older
    /// callers still compile and is ignored.
    pub fn sign_opt(&mut self, secret_hex: &str, _include_public_key: bool) -> Result<(), String> {
        use crate::ed25519::{keypair::KeyPair, sign};

        let sk = hex::decode(secret_hex).map_err(|e| e.to_string())?;
        let wallet_key = KeyPair::from_secret(&sk)?;

        // Key number == nonce: the first transaction uses key 0 (the address key).
        let current = wallet_key.key_at(self.nonce)?;
        let next_index = self
            .nonce
            .checked_add(1)
            .ok_or_else(|| "nonce overflow while rotating the key".to_string())?;
        let next = wallet_key.key_at(next_index)?;

        self.public_key = current.public_key.clone();
        self.next_auth_hash = address::pubkey_hash20(&next.public_key)?.to_vec();

        // The digest covers next_auth_hash, so it must be set before hashing.
        let msg = hex::decode(self.signing_hash()).map_err(|e| e.to_string())?;
        self.signature = sign::sign(&current.secret_key, &msg)?;

        self.txid = self.compute_txid();

        Ok(())
    }

    pub fn verify_signature(&self) -> bool {
        crate::validation::rule_signature(self).is_ok()
    }

    /// Address derived from the carried public key. After the first
    /// transaction the key has rotated, so this only equals `from` for the
    /// transaction with nonce 0 (key number 0).
    pub fn expected_address(&self) -> Option<String> {
        if self.public_key.is_empty() {
            return None;
        }
        // Derive the same kind of address (bech32 or legacy) as `from`, the
        // same way validation::rule_address_matches_with does.
        let hrp = crate::blockchain::bech32_hrp();
        if self.from.starts_with(&format!("{}1", hrp)) {
            address::address_from_public_key_bech32(&self.public_key).ok()
        } else {
            address::address_from_public_key(&self.public_key).ok()
        }
    }

    pub fn is_valid(&self) -> bool {
        self.txid == self.compute_txid()
            && (address::verify_legacy_address(&self.from)
                || address::verify_bech32_address(&self.from))
            && (address::verify_legacy_address(&self.to)
                || address::verify_bech32_address(&self.to))
            && self.from != self.to
            && self.amount > 0
            && self.note.len() <= crate::consensus::rules::max_note_len_latest()
            && self.verify_signature()
            && self.next_auth_hash.len() == crate::ed25519::AUTH_HASH_SIZE
            && (self.nonce != 0
                || self
                    .expected_address()
                    .map(|a| a == self.from)
                    .unwrap_or(false))
    }
}
