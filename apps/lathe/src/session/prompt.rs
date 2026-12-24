use crate::types::{Message, ToolSpec};

pub struct PromptLayout<'a> {
    pub tools: Vec<ToolSpec>,
    pub system: &'a str,
    pub history: &'a [Message],
}

pub fn build<'a>(
    mut tools: Vec<ToolSpec>,
    system: &'a str,
    history: &'a [Message],
) -> PromptLayout<'a> {
    tools.sort_by(|a, b| a.name.cmp(&b.name));
    PromptLayout {
        tools,
        system: system.trim(),
        history,
    }
}

pub fn estimate_total(tools: &[ToolSpec], system: &str, history: &[Message]) -> u64 {
    let tool_chars: usize = tools
        .iter()
        .map(|t| t.name.len() + t.description.len() + t.parameters.to_string().len())
        .sum();
    let base = ((tool_chars + system.len()) as u64).div_ceil(4);
    let hist: u64 = history.iter().map(Message::estimate_tokens).sum();
    base.saturating_add(hist)
}
