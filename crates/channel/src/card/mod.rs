mod alert;
mod builder;
mod callback;
mod flatten;
mod intake;
mod plain;
mod post;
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
pub use intake::{
    INTAKE_CANCEL_LABEL, INTAKE_CANCELLED_BANNER, INTAKE_EXPIRED_BANNER, INTAKE_SUBMIT_LABEL,
    INTAKE_SUBMITTED_BANNER, INTAKE_TTL_DEFAULT, INTAKE_TTL_MAX, INTAKE_TTL_MIN, IntakeOp,
    ParsedIntakeAction, build_cancelled_card, build_expired_card, build_intake_card,
    build_submitted_card, callback_ack_data, format_deadline, intake_json_schema,
    is_valid_field_key, parse_field_spec, parse_intake_callback, render_intake_template,
    sha256_full_digest, sha256_short_tag, validate_field_specs, validate_public_key,
};
pub use plain::{
    append_card_footer, build_auto_footer, notation_footer, plain_with_footer, preview_summary,
};
pub use post::text_to_feishu_post_if_markdown;
pub use sanitize::{sanitize_card_markdown, strip_trailing_cjk_periods};
pub use template::{CardTemplate, render_card_template};
