// Copyright (c) 2026 Aldianokto
// Distributed under the Apache License, see the accompanying
// file LICENSE or https://www.apache.org/licenses/LICENSE-2.0.

use xepay::blockchain::{self, Blockchain};

#[test]
fn reward_era_0() {
    let r = Blockchain::calculate_reward(0);
    assert_eq!(r, blockchain::initial_reward());
}

#[test]
fn reward_era_1() {
    // The reward is reduced by 10% per era, so era 1 is 90% of era 0.
    let r = Blockchain::calculate_reward(blockchain::subsidy_halving_interval());
    let expected = blockchain::initial_reward()
        .saturating_mul(blockchain::reward_reduction_numerator())
        / blockchain::reward_reduction_denominator();
    assert_eq!(r, expected);
}

#[test]
fn reward_era_2() {
    // Era 2 is 90% of era 1, which is 81% of era 0.
    let r = Blockchain::calculate_reward(blockchain::subsidy_halving_interval() * 2);
    let era1 = blockchain::initial_reward()
        .saturating_mul(blockchain::reward_reduction_numerator())
        / blockchain::reward_reduction_denominator();
    let expected = era1
        .saturating_mul(blockchain::reward_reduction_numerator())
        / blockchain::reward_reduction_denominator();
    assert_eq!(r, expected);
}

#[test]
fn reward_has_no_era_limit_and_reaches_zero_by_itself() {
    let interval = blockchain::subsidy_halving_interval();
    // The reward never grows from one era to the next ...
    let mut previous = Blockchain::calculate_reward(0);
    let mut reached_zero = false;
    for era in 1..400u64 {
        let r = Blockchain::calculate_reward(interval * era);
        assert!(r <= previous, "era {} pays more than era {}", era, era - 1);
        if r == 0 {
            reached_zero = true;
        }
        previous = r;
    }
    // ... it reaches 0 on its own (there is no cap on the number of eras) and stays there.
    assert!(reached_zero);
    assert_eq!(Blockchain::calculate_reward(u64::MAX), 0);
}
