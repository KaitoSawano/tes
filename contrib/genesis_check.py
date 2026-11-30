# Re-implementation of the XEPAY genesis block (legacy SHA3 header layout) used to
# (1) reproduce the pinned constants and (2) mine a new genesis after the hard fork.
import hashlib, struct, sys

def sha3_hex(b): return hashlib.sha3_256(b).hexdigest()

SPEC = dict(decimals=8, ald=100_000_000, max_supply_xepc=780_000_000, init_xepc=15,
            halving=5_200_000, num=9, den=10, max_eras=200, hash_algo="SHA3-256")
SPEC["max_supply"] = SPEC["max_supply_xepc"] * SPEC["ald"]
SPEC["init_reward"] = SPEC["init_xepc"] * SPEC["ald"]

MESSAGE = "XEPAY Genesis - 2026"
SECRET = "ID Today 15/Nov/2026 Aldianokto, Chaos in the Treasury, Order in the Code"
TAG = "xepay-genesis-v1"
NETS = {
  "main":    dict(ts=1794733780684, nbits=0x1e0ffff0, mined_at="2026-11-15 09:09:40"),
  "test":    dict(ts=1794733932120, nbits=0x1e0ffff0, mined_at="2026-11-15 09:12:12"),
  "regtest": dict(ts=1794734004433, nbits=0x207fffff, mined_at="2026-11-15 09:13:24"),
}

def txid(frm, to, note):
    p = frm.encode()+b"\0"+to.encode()+b"\0"+struct.pack(">QQQ",0,0,0)+note.encode()+b"\0"
    return sha3_hex(p)            # public_key, signature, next_auth_hash, output_script all empty

def merkle(txids):
    layer = [bytes.fromhex(t) for t in txids]
    while len(layer) > 1:
        if len(layer) % 2: layer.append(layer[-1])
        layer = [hashlib.sha3_256(layer[i]+layer[i+1]).digest() for i in range(0,len(layer),2)]
    return layer[0].hex()

def target(nbits):
    exp, man = nbits >> 24, nbits & 0x007fffff
    t = bytearray(32)
    assert exp > 3 and exp <= 32 and not (nbits & 0x00800000)
    s = 32 - exp
    b = man.to_bytes(4, "big")
    t[s], t[s+1], t[s+2] = b[1], b[2], b[3]
    return bytes(t)

def build(net, sig_algo, script):
    n = NETS[net]
    commit = sha3_hex("|".join(str(x) for x in [
        TAG, net, SPEC["hash_algo"], sig_algo, SPEC["decimals"], SPEC["ald"], SPEC["max_supply_xepc"],
        SPEC["max_supply"], SPEC["init_xepc"], SPEC["init_reward"], SPEC["halving"], SPEC["num"],
        SPEC["den"], SPEC["max_eras"], MESSAGE, SECRET, n["ts"], script, n["nbits"]]).encode())
    txs = [("COINBASE","MINER",MESSAGE), ("GENESIS","XEPC",SECRET)]
    ids = [txid(*t) for t in txs]
    root = merkle(ids)
    size = len(script) + len(root) + len(commit) + sum(len(i) for i in ids) + 256
    return n, commit, txs, root, size

def header_prefix_suffix(net, sig_algo, script):
    n, commit, txs, root, size = build(net, sig_algo, script)
    pre = (struct.pack(">I",1)+struct.pack(">Q",0)+n["ts"].to_bytes(16,"big")+n["mined_at"].encode()+b"\0"
           +b"GENESIS\0"+("0"*64).encode()+b"\0"+root.encode()+b"\0")
    mid = (struct.pack(">I",n["nbits"])+struct.pack(">QQQ",15*SPEC["ald"],15*SPEC["ald"],0)
           +commit.encode()+b"\0"+struct.pack(">Q",size)+script.encode()+b"\0"+b"\0"+b"\0"
           +(1).to_bytes(16,"big"))
    body = struct.pack(">Q",len(txs))
    for f,t,note in txs:
        body += f.encode()+b"\0"+t.encode()+b"\0"+struct.pack(">QQQ",0,0,0)+note.encode()+b"\0"+b"\0"
    return pre, mid+body, root, commit

def hash_at(net, sig_algo, script, nonce):
    pre, post, root, commit = header_prefix_suffix(net, sig_algo, script)
    return sha3_hex(pre+struct.pack(">Q",nonce)+post)

def mine(net, sig_algo, script, start=0):
    pre, post, root, commit = header_prefix_suffix(net, sig_algo, script)
    tgt = target(NETS[net]["nbits"]); nonce = start
    while True:
        h = hashlib.sha3_256(pre+struct.pack(">Q",nonce)+post).digest()
        if h <= tgt: return nonce, h.hex(), root, commit
        nonce += 1


NEW_SIG = "Ed25519"
NEW_SCRIPT = "ED25519 OP_CHECKSIG " + hashlib.sha3_256(b"XEPAY-GENESIS-UNSPENDABLE").hexdigest()
OLD_SIG = "ML-DSA-65"
OLD_SCRIPT = "ML-DSA-65 OP_CHECKSIG 5f8df2f30478b134cda29c84357bd085a5de0016316ddbd66cf4df9e56662243"
OLD_PINNED = {  # values that were pinned in src/consensus/genesis.rs before the hard fork
    "main": (176217, "00000828c058152573d532f6cfbacd535fec17f084a0aadfcc9dfaca6de69a5f"),
    "test": (3365482, "000009e097b67cc9806255f29717695be465077fb2b6693d8bb2cf3720c2a5ef"),
    "regtest": (4, "7376a1f85b4b34bdb47ba581cbce501a96284560425614764da3082a3e14fa8e"),
}

if __name__ == "__main__":
    print("self test: the old pinned genesis hashes must be reproduced")
    for net, (nonce, want) in OLD_PINNED.items():
        ok = hash_at(net, OLD_SIG, OLD_SCRIPT, nonce) == want
        print(f"  {net:8s} {'OK' if ok else 'MISMATCH'}")
        if not ok:
            sys.exit(1)
    print("new genesis constants (Ed25519):")
    for net, label in [("main", ""), ("test", "TESTNET_"), ("regtest", "REGTEST_")]:
        nonce, h, root, _ = mine(net, NEW_SIG, NEW_SCRIPT)
        print(f"  pub const {label}EXPECTED_GENESIS_HASH: &str = \"{h}\";")
        print(f"  pub const {label}EXPECTED_GENESIS_MERKLE_ROOT: &str = \"{root}\";")
        print(f"  pub const {label}EXPECTED_GENESIS_NONCE: u64 = {nonce};")
