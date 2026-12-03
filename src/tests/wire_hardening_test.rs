// Copyright (c) 2026 Aldianokto
// Distributed under the Apache License, see the accompanying
// file LICENSE or https://www.apache.org/licenses/LICENSE-2.0.

//! The REAL wire decoder (`xepay::p2p::message`), not a copy: canonical
//! varints, exact consumption of fixed-layout messages and bounded counts.
//! Honest encoders (`Message::serialize`) are unaffected by these rules.

use xepay::p2p::message::{InvType, Inventory, Message, MAX_ADDR_ITEMS, MAX_INV_ITEMS};

fn inv(n: usize) -> Message {
    Message::Inv(
        (0..n)
            .map(|i| Inventory {
                inv_type: InvType::Block,
                hash: format!("{:064x}", i + 1),
            })
            .collect(),
    )
}

#[test]
fn what_the_encoder_writes_the_decoder_reads_back() {
    for m in [inv(0), inv(3), inv(300), Message::Ping(7), Message::Pong(9)] {
        let cmd = m.command();
        let bytes = m.serialize();
        let back = Message::deserialize(cmd, &bytes).expect(cmd);
        assert_eq!(back.serialize(), bytes, "{}", cmd);
    }
    assert!(Message::deserialize("verack", &[]).is_ok());
    assert!(Message::deserialize("getaddr", &[]).is_ok());
    assert!(Message::deserialize("sendheaders", &[]).is_ok());
}

#[test]
fn a_non_canonical_varint_is_refused() {
    // Count 0 written with the 3-byte form instead of the 1-byte form.
    assert!(Message::deserialize("inv", &[0xfd, 0x00, 0x00]).is_err());
    // Count 5 written with the 5-byte and the 9-byte form.
    assert!(Message::deserialize("inv", &[0xfe, 5, 0, 0, 0]).is_err());
    assert!(Message::deserialize("inv", &[0xff, 5, 0, 0, 0, 0, 0, 0, 0]).is_err());
    // The canonical form of the same count is understood (and then fails only
    // because the items are missing).
    let err = Message::deserialize("inv", &[0x05]).unwrap_err();
    assert!(err.contains("missing"), "{}", err);
    // Boundary values of the 3-byte form are canonical: 0xfd itself.
    let mut p = vec![0xfd, 0xfd, 0x00];
    let err = Message::deserialize("inv", &p).unwrap_err();
    assert!(!err.contains("canonical"), "{}", err);
    p[1] = 0xfc; // 0xfc must use the 1-byte form
    assert!(Message::deserialize("inv", &p)
        .unwrap_err()
        .contains("canonical"));
}

#[test]
fn trailing_bytes_after_a_fixed_layout_message_are_refused() {
    let mut ping = Message::Ping(1).serialize();
    ping.push(0);
    assert!(Message::deserialize("ping", &ping).is_err());
    let mut pong = Message::Pong(1).serialize();
    pong.extend_from_slice(&[1, 2, 3]);
    assert!(Message::deserialize("pong", &pong).is_err());

    let mut i = inv(2).serialize();
    i.push(0xaa);
    assert!(Message::deserialize("inv", &i).is_err());
    assert!(Message::deserialize("getdata", &i).is_err());

    assert!(Message::deserialize("verack", &[0]).is_err());
    assert!(Message::deserialize("getaddr", &[0]).is_err());
    assert!(Message::deserialize("sendheaders", &[0]).is_err());
}

#[test]
fn counts_above_the_limit_are_refused_before_anything_is_allocated() {
    // A count of u64::MAX in canonical form, with no items behind it.
    let mut huge = vec![0xff];
    huge.extend_from_slice(&u64::MAX.to_le_bytes());
    for cmd in ["inv", "getdata", "notfound", "addr"] {
        let err = Message::deserialize(cmd, &huge).unwrap_err();
        assert!(err.contains("too many"), "{}: {}", cmd, err);
    }
    // One above the limit is refused, the limit itself is not a count error.
    let mut over = vec![0xfe];
    over.extend_from_slice(&((MAX_INV_ITEMS + 1) as u32).to_le_bytes());
    assert!(Message::deserialize("inv", &over)
        .unwrap_err()
        .contains("too many"));
    let mut over = vec![0xfd];
    over.extend_from_slice(&((MAX_ADDR_ITEMS + 1) as u16).to_le_bytes());
    assert!(Message::deserialize("addr", &over)
        .unwrap_err()
        .contains("too many"));
}

#[test]
fn malformed_payloads_return_errors_and_never_panic() {
    for cmd in [
        "version",
        "inv",
        "getdata",
        "notfound",
        "getheaders",
        "headers",
        "block",
        "tx",
        "addr",
        "ping",
        "pong",
        "reject",
        "nonsense",
    ] {
        for len in 0..40usize {
            for fill in [0x00u8, 0xff, 0x7f] {
                let payload = vec![fill; len];
                let _ = Message::deserialize(cmd, &payload); // must not panic
            }
        }
    }
}

#[test]
fn addresses_learned_from_peers_must_be_public_unless_private_is_allowed() {
    use std::net::SocketAddr;
    use xepay::p2p::addr_book::is_acceptable_peer_addr as ok;
    let a = |s: &str| s.parse::<SocketAddr>().unwrap();

    for bad in [
        "0.0.0.0:7555",
        "127.0.0.1:7555",
        "224.0.0.1:7555",
        "255.255.255.255:7555",
        "169.254.1.1:7555",
        "[::]:7555",
        "[::1]:7555",
        "[ff02::1]:7555",
        "[fe80::1]:7555",
        "8.8.8.8:0",
    ] {
        assert!(!ok(&a(bad), true), "{} must be refused", bad);
        assert!(!ok(&a(bad), false), "{} must be refused", bad);
    }
    for private in [
        "10.1.2.3:7555",
        "172.16.0.9:7555",
        "192.168.1.5:7555",
        "[fd00::5]:7555",
    ] {
        assert!(!ok(&a(private), false), "{} is private", private);
        assert!(ok(&a(private), true), "{} allowed on a LAN", private);
    }
    for public in ["8.8.8.8:7555", "93.184.216.34:7555", "[2606:4700::1]:7555"] {
        assert!(ok(&a(public), false), "{} is public", public);
    }
}
