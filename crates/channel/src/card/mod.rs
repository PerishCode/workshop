mod alert;
mod builder;
mod callback;
mod flatten;
mod plain;
mod sanitize;
mod template;

pub use alert::{AlertCard, alert_fingerprint, parse_alert};
pub use builder::{
    ButtonStyle, CardOption, FeishuCard, assert_non_secret_schema, build_custom_card,
    build_interaction_card, markdown_card,
};
pub use callback::{
    CallbackSignature, ParsedCardAction, parse_card_callback, verify_and_parse_callback,
    verify_feishu_signature,
};
pub use flatten::{flatten_message, flatten_value};
pub use plain::{
    append_card_footer, build_auto_footer, notation_footer, plain_with_footer, preview_summary,
};
pub use sanitize::{sanitize_card_markdown, strip_trailing_cjk_periods};
pub use template::{CardTemplate, render_card_template};
