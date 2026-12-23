use super::*;
impl ChannelRoute {
    pub fn validate_for_channel(&self, channel: &Channel) -> Result<(), String> {
        if self.ack_onit && !channel.allows_ack_onit() {
            Err("ack_onit is not allowed for this channel".into())
        } else if self.live_status && !channel.allows_ack_onit() {
            Err("live_status is not allowed for this channel".into())
        } else {
            Ok(())
        }
    }
    pub fn matches(&self, event: &IngressEvent) -> bool {
        self.enabled
            && (self.chat_filter == ChatFilter::Any
                || (self.chat_filter == ChatFilter::P2p) == (event.chat_type == "p2p"))
            && (self.chat_ids.is_empty() || self.chat_ids.iter().any(|v| v == &event.chat_id))
            && (self.sender_ids.is_empty() || self.sender_ids.iter().any(|v| v == &event.sender_id))
            && (!self.require_mention || event.mentioned_bot)
    }
}
