// Copyright (c) 2026 Aldianokto
// Distributed under the Apache License, see the accompanying
// file LICENSE or https://www.apache.org/licenses/LICENSE-2.0.

use xepay::ed25519::{address, keypair::KeyPair, sign, verify};
use xepay::ed25519::{AUTH_HASH_SIZE, PUBLIC_KEY_SIZE, SECRET_KEY_SIZE, SIGNATURE_SIZE};
use xepay_crypto::sha3_256_hex;

/// A 32-byte digest to sign.
fn digest(text: &[u8]) -> Vec<u8> {
    hex::decode(sha3_256_hex(text)).expect("hex decode failed")
}

#[test]
fn generate_keypair_has_correct_lengths() {
    let kp = KeyPair::generate().expect("keypair generation failed");
    assert_eq!(kp.public_key.len(), PUBLIC_KEY_SIZE); // Ed25519 public key
    assert_eq!(kp.public_key.len(), 32);
    assert_eq!(kp.secret_key.len(), SECRET_KEY_SIZE); // 32-byte seed
}

#[test]
fn sign_and_verify_roundtrip() {
    let kp = KeyPair::generate().expect("keypair generation failed");
    let key = kp.key_at(0).expect("key 0");
    let msg = digest(b"hello xepay");

    let sig = sign::sign(&key.secret_key, &msg).expect("signing failed");
    assert_eq!(sig.len(), SIGNATURE_SIZE); // Ed25519 signature
    assert_eq!(sig.len(), 64);

    assert!(verify::verify(&key.public_key, &msg, &sig));
}

#[test]
fn verify_rejects_wrong_message_wrong_key_and_bad_sizes() {
    let kp = KeyPair::generate().expect("keypair generation failed");
    let key = kp.key_at(0).expect("key 0");
    let other_key = kp.key_at(1).expect("key 1");
    let msg = digest(b"hello xepay");
    let sig = sign::sign(&key.secret_key, &msg).expect("signing failed");

    assert!(!verify::verify(&key.public_key, &digest(b"other message"), &sig)); // other message
    assert!(!verify::verify(&other_key.public_key, &msg, &sig)); // other key
    assert!(!verify::verify(&key.public_key[..31], &msg, &sig)); // short key
    assert!(!verify::verify(&key.public_key, &msg, &sig[..63])); // short signature
    assert!(!verify::verify(&[], &msg, &sig)); // empty key
}

#[test]
fn verify_is_strict_about_malleable_signatures_and_weak_keys() {
    let kp = KeyPair::generate().expect("keypair generation failed");
    let key = kp.key_at(0).expect("key 0");
    let msg = digest(b"strict");
    let sig = sign::sign(&key.secret_key, &msg).expect("signing failed");
    assert!(verify::verify(&key.public_key, &msg, &sig));

    // S' = S + L is the same point but a non-canonical scalar: must be refused.
    let mut order = [0u8; 32]; // group order L, little-endian
    order[..16].copy_from_slice(&[
        0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde,
        0x14,
    ]);
    order[31] = 0x10;
    let mut malleated = sig.clone();
    let mut carry: u16 = 0;
    for i in 0..32 {
        let sum = malleated[32 + i] as u16 + order[i] as u16 + carry;
        malleated[32 + i] = (sum & 0xff) as u8;
        carry = sum >> 8;
    }
    assert_ne!(malleated, sig);
    assert!(!verify::verify(&key.public_key, &msg, &malleated));

    // Identity point as key with R = identity, S = 0: refused by the strict check.
    let mut identity_key = [0u8; 32];
    identity_key[0] = 1;
    let mut identity_sig = [0u8; 64];
    identity_sig[0] = 1;
    assert!(!verify::verify(&identity_key, &msg, &identity_sig));
}

#[test]
fn key_chain_is_deterministic_and_keys_differ() {
    let kp = KeyPair::generate().expect("keypair generation failed");
    let again = KeyPair::from_secret(&kp.secret_key).expect("from_secret");
    assert_eq!(kp.public_key, again.public_key); // same seed, same address key
    assert_eq!(kp.public_key, kp.key_at(0).expect("key 0").public_key); // wallet key = key 0

    let k0 = kp.key_at(0).expect("key 0");
    let k1 = kp.key_at(1).expect("key 1");
    let k1_again = kp.key_at(1).expect("key 1");
    assert_ne!(k0.public_key, k1.public_key);
    assert_eq!(k1.public_key, k1_again.public_key);
    assert_ne!(k0.secret_key, kp.secret_key); // a derived seed is never the master seed

    let other = KeyPair::generate().expect("keypair generation failed");
    assert_ne!(kp.public_key, other.public_key);
    assert!(KeyPair::from_secret(&[1u8; 31]).is_err()); // wrong size
}

#[test]
fn address_is_deterministic_and_matches_key_zero_hash() {
    let kp = KeyPair::generate().expect("keypair generation failed");
    let a1 = address::address_from_public_key(&kp.public_key).expect("address failed");
    let a2 = address::address_from_public_key(&kp.public_key).expect("address failed");
    assert_eq!(a1, a2);

    // The hash that an address was made from is the auth hash of key 0.
    let hash = address::pubkey_hash20(&kp.public_key).expect("hash");
    assert_eq!(hash.len(), AUTH_HASH_SIZE);
    assert_eq!(address::address_hash20(&a1), Some(hash));
    let b32 = address::address_from_public_key_bech32(&kp.public_key).expect("bech32");
    assert_eq!(address::address_hash20(&b32), Some(hash));
    assert_eq!(address::address_hash20("not-an-address"), None);
    assert!(address::pubkey_hash20(&[0u8; 31]).is_err()); // wrong key size
}

#[test]
fn find_key_index_recovers_the_chain_position() {
    let kp = KeyPair::generate().expect("keypair generation failed");
    let target = address::pubkey_hash20(&kp.key_at(7).expect("key 7").public_key).expect("hash");
    assert_eq!(kp.find_key_index(&target, 7, 20).expect("scan"), Some(7)); // hint is right
    assert_eq!(kp.find_key_index(&target, 0, 20).expect("scan"), Some(7)); // hint is wrong
    assert_eq!(kp.find_key_index(&target, 0, 6).expect("scan"), None); // window too small
    assert_eq!(kp.find_key_index(&[9u8; 20], 0, 10).expect("scan"), None); // unknown hash
}
