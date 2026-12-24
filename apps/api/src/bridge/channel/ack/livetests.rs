use super::live::{DEFAULT_DELAY_SECS, LiveStatusMode, effective_delay, headless_micro_card};
use time::{OffsetDateTime, UtcOffset};

#[test]
fn live_status_modes_control_card_emission_without_environment_mutation() {
    assert_eq!(
        LiveStatusMode::parse("DELAYED_MICRO"),
        LiveStatusMode::DelayedMicro
    );
    assert_eq!(
        LiveStatusMode::parse("reaction_only"),
        LiveStatusMode::ReactionOnly
    );
    assert_eq!(
        LiveStatusMode::parse("Immediate_Micro"),
        LiveStatusMode::ImmediateMicro
    );
    assert_eq!(
        LiveStatusMode::parse("unknown"),
        LiveStatusMode::DelayedMicro
    );
    assert!(!LiveStatusMode::ReactionOnly.opens_card());
    assert!(LiveStatusMode::DelayedMicro.opens_card());
    assert!(LiveStatusMode::ImmediateMicro.opens_card());
    assert_eq!(DEFAULT_DELAY_SECS, 15);
    assert_eq!(
        effective_delay(LiveStatusMode::DelayedMicro, DEFAULT_DELAY_SECS),
        15
    );
    assert_eq!(effective_delay(LiveStatusMode::DelayedMicro, 0), 0);
    assert_eq!(effective_delay(LiveStatusMode::ImmediateMicro, 15), 0);
}

#[test]
fn delayed_and_immediate_cards_are_headless_single_line_v2() {
    let now = OffsetDateTime::UNIX_EPOCH.to_offset(UtcOffset::UTC);
    for mode in [LiveStatusMode::DelayedMicro, LiveStatusMode::ImmediateMicro] {
        assert!(mode.opens_card());
        let card = headless_micro_card("正在处理…", 1, now);
        assert_eq!(card["schema"], "2.0");
        assert!(card.get("header").is_none());
        assert_eq!(card["body"]["elements"].as_array().unwrap().len(), 1);
    }
}
