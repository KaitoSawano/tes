// Copyright (c) 2026 Aldianokto
// Distributed under the Apache License, see the accompanying
// file LICENSE or https://www.apache.org/licenses/LICENSE-2.0.

//! Genesis consensus parameters for XEPAY.
//!
//! Each network has its own genesis block, and every genesis block is
//! immutable. This module is the ONLY place that defines it, and it depends
//! on FATAL parameters only: parameters whose change would split the chain for
//! ever, make the supply inconsistent or make signatures invalid.
//!
//! FATAL parameters (they all enter the genesis hash):
//! genesis timestamp, nbits and nonce; merkle root, state root, transaction
//! root and receipt root; message, secret and output script; network name;
//! hash algorithm; signature algorithm and the public key, secret key and
//! signature sizes; the encoding of the transaction public key (txid and
//! signing hash); supply economics (max supply, initial reward, reward
//! reduction, decimals, units per coin); block time and difficulty adjust
//! interval; proof-of-work limit; Bech32 prefix.
//!
//! Rule parameters (block size, maturity, note and message length, block
//! version, input and output counts, confirmation window, reward era length and
//! era count, ...) never influence the genesis hash;
//! they are changed later through activation heights (see `rules.rs`).

use crate::block::Block; // Roots of the genesis transactions are computed by the block code.
use crate::consensus::spec::{self, Network}; // Network selector and parameters.
use crate::transaction::Transaction; // Genesis transactions and the key encoding probe.

// ----------------------------------------------------------------------
// Shared genesis messages (same on all networks)
// ----------------------------------------------------------------------

// The message embedded in the genesis coinbase transaction.
pub const GENESIS_MESSAGE: &str = "XEPAY Genesis - 2026";
// The secret embedded in the genesis secret transaction.
pub const GENESIS_SECRET: &str = "ID Today 15/Nov/2026 Aldianokto, Chaos in the Treasury, Order in the Code";

// ----------------------------------------------------------------------
// Genesis output script (P2PK, same format as the reference implementation)
// ----------------------------------------------------------------------
//
// The genesis output script locks the genesis block reward to a specific
// public key. Because the genesis output is never spent, the script is a
// placeholder that documents the intent without committing to a verifiable
// key. [IMPORTANT] The text is part of the genesis commitment: it must NOT be
// edited, or the pinned genesis hash and nonce become invalid (the genesis
// block would have to be mined again, which is a new network).
//
// Hard fork to Ed25519 signatures: the script names the new algorithm. The
// 64-character hex string is SHA3-256("XEPAY-GENESIS-UNSPENDABLE"): a label,
// not a public key, so no one holds a key for the genesis output. It is
// included for documentation only and is not used for consensus verification.
pub const GENESIS_OUTPUT_SCRIPT: &str =
    "ED25519 OP_CHECKSIG ad5165d5a629f23d67427e2f51386fd6b0c0a5155d4928f41b5505a1cbff9759";

// ----------------------------------------------------------------------
// Mainnet genesis
// ----------------------------------------------------------------------

// The mainnet genesis timestamp (in milliseconds).
pub const GENESIS_TIMESTAMP: u128 = 1794733780684;

// The expected mainnet genesis hash.
//
// NOTE: This value is immutable. Changing any genesis parameter changes the
// genesis hash on purpose: such a build is a different network and is
// rejected by every other node. `xepay-genesis` prints the values for a
// deliberate new network.
pub const EXPECTED_GENESIS_HASH: &str =
    "000004976010033899341cff6f46fd1e3c3819da042baee4eae30a385b343e58";

// The expected mainnet genesis merkle root.
pub const EXPECTED_GENESIS_MERKLE_ROOT: &str =
    "6f011db91548cd152d9c0165bbb9abfb464e5e5ef805806b38d9eb2dad43c2cb";

// The expected mainnet genesis timestamp.
pub const EXPECTED_GENESIS_TIMESTAMP: u128 = 1794733780684;

// The expected mainnet genesis nonce.
pub const EXPECTED_GENESIS_NONCE: u64 = 846638;

// ----------------------------------------------------------------------
// Testnet genesis
// ----------------------------------------------------------------------

// The testnet genesis timestamp (in milliseconds).
pub const TESTNET_GENESIS_TIMESTAMP: u128 = 1794733932120;

// The expected testnet genesis hash.
pub const TESTNET_EXPECTED_GENESIS_HASH: &str =
    "000009d38185bd3b9b7d651fbd98164930a5d21b9b44bd130f1d9c9f7e882430";

// The expected testnet genesis merkle root.
pub const TESTNET_EXPECTED_GENESIS_MERKLE_ROOT: &str =
    "6f011db91548cd152d9c0165bbb9abfb464e5e5ef805806b38d9eb2dad43c2cb";

// The expected testnet genesis timestamp.
pub const TESTNET_EXPECTED_GENESIS_TIMESTAMP: u128 = 1794733932120;

// The expected testnet genesis nonce.
pub const TESTNET_EXPECTED_GENESIS_NONCE: u64 = 1086827;

// ----------------------------------------------------------------------
// Regtest genesis
// ----------------------------------------------------------------------

// The regtest genesis timestamp (in milliseconds).
pub const REGTEST_GENESIS_TIMESTAMP: u128 = 1794734004433;

// The expected regtest genesis hash.
pub const REGTEST_EXPECTED_GENESIS_HASH: &str =
    "54facab75a69f35bdcd39e371030263f1aab423c6e06c6a1f5c90b69f79fa741";

// The expected regtest genesis merkle root.
pub const REGTEST_EXPECTED_GENESIS_MERKLE_ROOT: &str =
    "6f011db91548cd152d9c0165bbb9abfb464e5e5ef805806b38d9eb2dad43c2cb";

// The expected regtest genesis timestamp.
pub const REGTEST_EXPECTED_GENESIS_TIMESTAMP: u128 = 1794734004433;

// The expected regtest genesis nonce.
pub const REGTEST_EXPECTED_GENESIS_NONCE: u64 = 2;

// ----------------------------------------------------------------------
// Genesis roots (the same on every network: they only depend on the genesis
// message, secret and initial reward)
// ----------------------------------------------------------------------

// The expected genesis transaction root (Merkle root over the domain separated txids).
pub const EXPECTED_GENESIS_TRANSACTION_ROOT: &str = "8557a994436b0aaefdac44d7217f7fbbe22fa8721f86c4d24cbb319b2e3c5c3c";

// The expected genesis receipt root (Merkle root over the genesis receipts).
pub const EXPECTED_GENESIS_RECEIPT_ROOT: &str = "7df3c0367f08655b671f97613a5ee5e876abff3fcdf9693e2bc107d7ffebe9f4";

// The expected genesis state root (commitment to the genesis state: the single
// GENESIS account that holds the initial reward).
pub const EXPECTED_GENESIS_STATE_ROOT: &str = "9b23e71999d11b93327b23ba0bc419187b54462197f1be9407c9f17db1132f36";

// ----------------------------------------------------------------------
// Network-aware accessors
// ----------------------------------------------------------------------

// Returns the shared genesis message.
pub fn genesis_message() -> &'static str {
    GENESIS_MESSAGE
}

// Returns the shared genesis secret.
pub fn genesis_secret() -> &'static str {
    GENESIS_SECRET
}

// Returns the genesis timestamp for the active network.
pub fn genesis_timestamp() -> u128 {
    spec::current_network().genesis_timestamp()
}

// Returns the shared genesis output script.
pub fn genesis_output_script() -> String {
    GENESIS_OUTPUT_SCRIPT.to_string()
}

// Returns the expected genesis hash for the given network.
pub fn expected_genesis_hash_for(network: Network) -> &'static str {
    match network {
        Network::Main => EXPECTED_GENESIS_HASH,
        Network::Test => TESTNET_EXPECTED_GENESIS_HASH,
        Network::Regtest => REGTEST_EXPECTED_GENESIS_HASH,
    }
}

// Returns the expected genesis merkle root for the given network.
pub fn expected_genesis_merkle_root_for(network: Network) -> &'static str {
    match network {
        Network::Main => EXPECTED_GENESIS_MERKLE_ROOT,
        Network::Test => TESTNET_EXPECTED_GENESIS_MERKLE_ROOT,
        Network::Regtest => REGTEST_EXPECTED_GENESIS_MERKLE_ROOT,
    }
}

// Returns the expected genesis timestamp for the given network.
pub fn expected_genesis_timestamp_for(network: Network) -> u128 {
    match network {
        Network::Main => EXPECTED_GENESIS_TIMESTAMP,
        Network::Test => TESTNET_EXPECTED_GENESIS_TIMESTAMP,
        Network::Regtest => REGTEST_EXPECTED_GENESIS_TIMESTAMP,
    }
}

// Returns the expected genesis nonce for the given network.
pub fn expected_genesis_nonce_for(network: Network) -> u64 {
    match network {
        Network::Main => EXPECTED_GENESIS_NONCE,
        Network::Test => TESTNET_EXPECTED_GENESIS_NONCE,
        Network::Regtest => REGTEST_EXPECTED_GENESIS_NONCE,
    }
}

// Returns the expected genesis transaction root for the given network.
pub fn expected_genesis_transaction_root_for(_network: Network) -> &'static str {
    EXPECTED_GENESIS_TRANSACTION_ROOT
}

// Returns the expected genesis receipt root for the given network.
pub fn expected_genesis_receipt_root_for(_network: Network) -> &'static str {
    EXPECTED_GENESIS_RECEIPT_ROOT
}

// Returns the expected genesis state root for the given network.
pub fn expected_genesis_state_root_for(_network: Network) -> &'static str {
    EXPECTED_GENESIS_STATE_ROOT
}

// ----------------------------------------------------------------------
// Immutable genesis definition (genesis parameters only)
// ----------------------------------------------------------------------

/// Header version of the genesis block. Frozen: `rules::BLOCK_VERSION` is the
/// version of NEW blocks and can be changed by an activation height without
/// touching the genesis block.
pub const GENESIS_BLOCK_VERSION: u32 = 1;

/// Previous hash of the genesis block (there is no parent). Frozen literal,
/// independent of `rules::ZERO_HASH`.
pub const GENESIS_PREVIOUS_HASH: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";

/// Miner label of the genesis block.
pub const GENESIS_MINED_FOR: &str = "GENESIS";

/// Fixed padding used in the genesis `blockchain_size` field.
pub const GENESIS_SIZE_PADDING: u64 = 256;

/// Version tag of the genesis commitment format (signature sizes, key
/// encoding, proof-of-work limit, Bech32 prefix, block time, difficulty interval
/// and the four header roots were added; the reward era length and era count
/// were removed because they are rule parameters).
pub const GENESIS_COMMITMENT_TAG: &str = "xepay-genesis";

/// Human readable genesis time (UTC, `YYYY-MM-DD HH:MM:SS`) of each network.
/// Stored as constants so that a change of a date formatting helper can never
/// alter the genesis block.
pub fn genesis_mined_at_for(network: Network) -> &'static str {
    match network {
        Network::Main => "2026-11-15 09:09:40",
        Network::Test => "2026-11-15 09:12:12",
        Network::Regtest => "2026-11-15 09:13:24",
    }
}

/// Cumulative work stored in the genesis header. Frozen per network, so a
/// later change of the work formula (a rule) cannot alter the genesis block.
pub fn genesis_chainwork_for(network: Network) -> u128 {
    match network {
        Network::Main => 1,
        Network::Test => 1,
        Network::Regtest => 1,
    }
}

/// The genesis transactions: the coinbase that carries the message and the
/// secret transaction. The only place that builds them.
pub fn genesis_transactions(message: &str, secret: &str) -> Vec<Transaction> {
    vec![
        Transaction::coinbase(message.to_string()),
        Transaction::secret(secret.to_string()),
    ]
}

/// State root of the genesis block: a commitment to the genesis state, which is
/// the single `GENESIS` account (nonce 0) holding the initial reward.
pub fn genesis_state_root_for_reward(initial_reward: u64) -> String {
    xepay_crypto::sha3_256_hex(
        format!("{}|state|GENESIS|{}|0", GENESIS_COMMITMENT_TAG, initial_reward).as_bytes(),
    )
}

/// The four roots of a genesis header, derived from the genesis parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenesisRoots {
    pub merkle_root: String,
    pub transaction_root: String,
    pub receipt_root: String,
    pub state_root: String,
}

/// Every parameter that defines a genesis block. Nothing else may influence
/// the genesis hash, and nothing in this list may be changed after launch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenesisParams {
    pub network_name: String,
    pub hash_algo: String,
    pub signature_algo: String,
    /// Ed25519 public key size in bytes.
    pub public_key_size: usize,
    /// Ed25519 secret key size in bytes.
    pub secret_key_size: usize,
    /// Ed25519 signature size in bytes.
    pub signature_size: usize,
    /// How the transaction public key is encoded (see `transaction::TX_PUBKEY_FORMAT`).
    pub tx_pubkey_format: String,
    /// Txid of the fixed probe transaction (covers how the public key enters the txid).
    pub tx_txid_probe: String,
    /// Signing hash of the fixed probe transaction (covers how the public key
    /// enters the signing hash).
    pub tx_signing_probe: String,
    pub decimals: u32,
    pub ald_per_xepc: u64,
    pub max_supply_xepc: u64,
    pub max_supply: u64,
    pub initial_reward: u64,
    pub reward_reduction_numerator: u64,
    pub reward_reduction_denominator: u64,
    /// Uncle reward divisor (the uncle miner gets 1/divisor of the subsidy).
    pub uncle_reward_divisor: u64,
    /// Block time in seconds (15).
    pub pow_target_spacing_secs: u64,
    /// Blocks per difficulty adjustment.
    pub difficulty_adjust_interval: u64,
    /// Proof-of-work limit (the easiest allowed target) of the network.
    pub pow_limit: String,
    /// Bech32 human readable prefix of the network.
    pub bech32_hrp: String,
    pub message: String,
    pub secret: String,
    pub timestamp: u128,
    pub output_script: String,
    pub nbits: u32,
    /// Derived display values of the genesis header (fixed per network).
    pub mined_at: String,
    pub chainwork: u128,
}

impl GenesisParams {
    /// The genesis parameters of `network`.
    pub fn for_network(network: Network) -> GenesisParams {
        let (tx_txid_probe, tx_signing_probe) = crate::transaction::format_probe(network);
        GenesisParams {
            network_name: network.name().to_string(),
            hash_algo: spec::HASH_ALGO.to_string(),
            signature_algo: spec::SIGNATURE_ALGO.to_string(),
            public_key_size: crate::ed25519::PUBLIC_KEY_SIZE,
            secret_key_size: crate::ed25519::SECRET_KEY_SIZE,
            signature_size: crate::ed25519::SIGNATURE_SIZE,
            tx_pubkey_format: crate::transaction::TX_PUBKEY_FORMAT.to_string(),
            tx_txid_probe,
            tx_signing_probe,
            decimals: spec::DECIMALS,
            ald_per_xepc: spec::ALD_PER_XEPC,
            max_supply_xepc: spec::MAX_SUPPLY_XEPC,
            max_supply: spec::MAX_SUPPLY,
            initial_reward: spec::INITIAL_REWARD,
            reward_reduction_numerator: spec::REWARD_REDUCTION_NUMERATOR,
            reward_reduction_denominator: spec::REWARD_REDUCTION_DENOMINATOR,
            uncle_reward_divisor: spec::UNCLE_REWARD_DIVISOR,
            pow_target_spacing_secs: spec::POW_TARGET_SPACING_SECS,
            difficulty_adjust_interval: spec::DIFFICULTY_ADJUST_INTERVAL,
            pow_limit: crate::consensus::pow::pow_limit_for(network).to_string(),
            bech32_hrp: crate::blockchain::bech32_hrp_for(network).to_string(),
            message: GENESIS_MESSAGE.to_string(),
            secret: GENESIS_SECRET.to_string(),
            timestamp: network.genesis_timestamp(),
            output_script: GENESIS_OUTPUT_SCRIPT.to_string(),
            nbits: network.genesis_nbits(),
            mined_at: genesis_mined_at_for(network).to_string(),
            chainwork: genesis_chainwork_for(network),
        }
    }

    /// The four header roots of the genesis block, derived from the genesis
    /// transactions and the initial reward.
    pub fn roots(&self) -> GenesisRoots {
        let txs = genesis_transactions(&self.message, &self.secret);
        GenesisRoots {
            merkle_root: Block::compute_merkle_root(&txs),
            transaction_root: Block::compute_transaction_root(&txs),
            receipt_root: Block::compute_receipt_root(&txs),
            state_root: genesis_state_root_for_reward(self.initial_reward),
        }
    }

    /// SHA3-256 commitment over all genesis-defining parameters. It is stored
    /// in the genesis header (`coinbase_txid`), so changing any parameter of
    /// this list changes the genesis hash. Rule parameters are not part of it.
    /// (The nonce cannot be part of it: it is mined AFTER the commitment is
    /// known; it enters the genesis hash directly and the pinned nonce is part
    /// of `consensus_fingerprint_for`.)
    pub fn commitment(&self) -> String {
        let roots = self.roots();
        let parts: Vec<String> = vec![
            GENESIS_COMMITMENT_TAG.to_string(),
            self.network_name.clone(),
            self.hash_algo.clone(),
            self.signature_algo.clone(),
            self.public_key_size.to_string(),
            self.secret_key_size.to_string(),
            self.signature_size.to_string(),
            self.tx_pubkey_format.clone(),
            self.tx_txid_probe.clone(),
            self.tx_signing_probe.clone(),
            self.decimals.to_string(),
            self.ald_per_xepc.to_string(),
            self.max_supply_xepc.to_string(),
            self.max_supply.to_string(),
            self.initial_reward.to_string(),
            self.reward_reduction_numerator.to_string(),
            self.reward_reduction_denominator.to_string(),
            self.uncle_reward_divisor.to_string(),
            self.pow_target_spacing_secs.to_string(),
            self.difficulty_adjust_interval.to_string(),
            self.pow_limit.clone(),
            self.bech32_hrp.clone(),
            self.message.clone(),
            self.secret.clone(),
            self.timestamp.to_string(),
            self.output_script.clone(),
            self.nbits.to_string(),
            roots.merkle_root,
            roots.transaction_root,
            roots.receipt_root,
            roots.state_root,
        ];
        xepay_crypto::sha3_256_hex(parts.join("|").as_bytes())
    }
}

/// Genesis commitment of `network` (the `coinbase_txid` of its genesis block).
pub fn genesis_commitment_for(network: Network) -> String {
    GenesisParams::for_network(network).commitment()
}
