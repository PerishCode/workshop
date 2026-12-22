use crate::*;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EventEnvelope {
    pub seq: i64,
    pub group_id: Option<GroupId>,
    #[serde(with = "time::serde::rfc3339")]
    pub at: time::OffsetDateTime,
    pub payload: EventPayload,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum EventPayload {
    PreferencesChanged(Preferences),
    CharterChanged(Charter),
    DaemonChanged(DaemonStatus),
    GroupChanged(Group),
    GroupsReordered {
        group_ids: Vec<GroupId>,
    },
    HintConfigChanged(HintConfig),
    FeedbackConfigChanged(FeedbackConfig),
    SignalChanged(Signal),
    SecretaryConfigChanged(SecretaryConfig),
    DispatchChanged(Dispatch),
    WakeChanged(WakeAlarm),
    TemplateChanged(Template),
    TemplateDeleted {
        template_id: TemplateId,
    },
    ProviderChanged(Provider),
    ProviderDeleted {
        provider_id: ProviderId,
    },
    AgentChanged(Agent),
    LeaseChanged(Lease),
    TurnDelta {
        lease_id: LeaseId,
        delta: String,
    },
    TurnChanged(Turn),
    ToolActivity {
        lease_id: LeaseId,
        tool: String,
        detail: String,
    },
    PostCreated(Post),
    CursorUpdated(Cursor),
    TaskChanged(Task),
    MaterialCreated(Material),
    UsageUpdated {
        agent_id: AgentId,
        lease_id: LeaseId,
        usage: TokenUsage,
    },
    WorkspaceChanged {
        workspace_id: WorkspaceId,
    },
    ProjectChanged(Project),
    ItemChanged(Item),
    ItemDeleted {
        group_id: GroupId,
        item_id: ItemId,
    },
    CheckoutChanged(Checkout),
    InteractionChanged(Interaction),
    ChannelChanged(Channel),
    ChannelRouteChanged(ChannelRoute),
    ChannelRouteDeleted {
        channel_id: ChannelId,
        route_id: RouteId,
    },
    ChannelIngress(IngressEvent),
}
