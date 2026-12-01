# Hard fork: ML-DSA-65 -> Ed25519 with auto key-rotation

The signature scheme, the transaction format (`next_auth_hash`, 32 byte keys)
and the account encoding changed. Blocks and transactions of the old network
are invalid on the new one, so this is a **hard fork and a new network**.

## What makes the two networks incompatible

| What | Old network | New network |
|---|---|---|
| Genesis commitment | `ML-DSA-65`, old output script | `Ed25519`, `ED25519 OP_CHECKSIG ...` |
| Mainnet genesis hash | `00000828c058...9a5f` | `0000078c687740a60c7e9e44a1ad5d569c02fb5f302c56de32a45a8dc2c70f85` |
| Testnet genesis hash | `000009e097b6...a5ef` | `000009e985be570eaa26846d2a8ce19ce4b01785f507023755a28d99b9460216` |
| Regtest genesis hash | `7376a1f85b4b...fa8e` | `30059a35fa918522f8c69ae3870740828c98bf3ee1d59f0db38864f0517676f9` |
| Network magic (main / test / regtest) | `XEPC` / `ZTES` / `ZREG` | `XEPA` / `XTES` / `XREG` |
| P2P protocol version | 1 | 2 (version 1 peers are refused in the handshake) |
| Transaction signing digest | old format | `XEPAY_TX_V1 ...` with the new magic as chain id |

> Note: the genesis was mined once more when the genesis parameters were separated from the rule
> parameters (new genesis commitment: header roots, signature sizes, key encoding, proof-of-work limit,
> Bech32 prefix, block time and difficulty interval added; the reward era length and era count removed).
> The hashes in the table above are the ones of the first Ed25519 genesis; the current ones are in
> `docs/SPECIFICATION.md` and `src/consensus/genesis.rs`. See `docs/GENESIS_AND_RULES.md`.

An old node and a new node therefore cannot talk to each other (different
magic), and a new node refuses to start on an old data directory because the
stored genesis block does not match (`storage::load_chain`).

## What users must do

1. Stop the node and **back up the wallet file** (`wallet.dat` in the data directory).
2. Remove the old block data (the node prints the exact `rm -rf` command).
   Addresses made before the fork (ML-DSA-65 keys) do not work on the new chain;
   the wallet prints a warning when it finds them.
3. Start the new node and let it sync the new chain; create new addresses.

## How the new genesis was produced

The genesis block of each network is mined with the plain SHA3-256 header hash
(`pow::mine`), not with Xephash. `contrib/genesis_check.py` is an independent
re-implementation: it reproduces the OLD pinned genesis values (a self test) and
the NEW ones. Cross-check against the node with:

```
python3 contrib/genesis_check.py            # prints the constants
cargo run --release --bin xepay-genesis             # mainnet
cargo run --release --bin xepay-genesis -- -testnet
cargo run --release --bin xepay-genesis -- -regtest
```

All values must be identical. The merkle roots did not change (the genesis
transactions are the same).
