#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct QuotaBucket {
    pub id: String,
    pub label: String,
    pub window: String,
    pub remaining_pct: f64,
    pub used_pct: f64,
    #[serde(default)]
    pub reset_at: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct QuotaProvider {
    pub id: String,
    pub label: String,
    pub status: String,
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credits_balance: Option<f64>,
    #[serde(default)]
    pub buckets: Vec<QuotaBucket>,
    #[serde(default)]
    pub error: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct QuotaSnapshot {
    pub providers: Vec<QuotaProvider>,
    #[serde(default)]
    pub refreshed_at: Option<String>,
    #[serde(default)]
    pub refreshing: bool,
}
