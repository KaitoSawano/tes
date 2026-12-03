// Copyright (c) 2026 Aldianokto
// Distributed under the Apache License, see the accompanying
// file LICENSE or https://www.apache.org/licenses/LICENSE-2.0.

//! Boundary cases found in the code audit: uncle rewards and rule schedules.

use xepay::block::Block;
use xepay::consensus::rules::{self, RuleEra};
use xepay::consensus::spec;

#[test]
fn uncle_rewards_never_exceed_the_subsidy_at_the_divisor() {
    let divisor = spec::UNCLE_REWARD_DIVISOR as usize;
    for subsidy in [0u64, 1, 31, 32, 33, 1_500_000_000, u64::MAX] {
        let paid = Block::uncles_total_for(subsidy, divisor).expect("no overflow at the divisor");
        assert!(paid <= subsidy, "subsidy {}: paid {}", subsidy, paid);
    }
    // More uncles than the divisor can overflow or exceed the subsidy: the
    // arithmetic reports it instead of wrapping.
    assert_eq!(Block::uncles_total_for(u64::MAX, usize::MAX), None);
}

#[test]
fn a_schedule_cannot_allow_more_uncles_than_the_reward_divisor() {
    let ok = rules::RuleSet {
        max_uncles_per_block: spec::UNCLE_REWARD_DIVISOR as usize,
        ..rules::BASE_RULES
    };
    let too_many = rules::RuleSet {
        max_uncles_per_block: spec::UNCLE_REWARD_DIVISOR as usize + 1,
        ..rules::BASE_RULES
    };
    assert!(rules::validate_schedule_in(&[RuleEra { activation_height: 10, rules: ok }]).is_ok());
    assert!(
        rules::validate_schedule_in(&[RuleEra { activation_height: 10, rules: too_many }]).is_err()
    );
}
