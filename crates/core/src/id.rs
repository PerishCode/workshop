use uuid::Uuid;

macro_rules! ids {
    ($($name:ident),*) => {$(
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
        pub struct $name(pub Uuid);

        impl $name {
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(f)
            }
        }

        impl std::str::FromStr for $name {
            type Err = uuid::Error;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                s.parse().map(Self)
            }
        }
    )*};
}

ids!(
    GroupId,
    TemplateId,
    AgentId,
    LeaseId,
    TurnId,
    TaskId,
    PostId,
    MaterialId,
    WorkspaceId,
    ProjectId,
    ItemId,
    CheckoutId,
    ProviderId,
    SignalId,
    DispatchId,
    WakeId,
    InteractionId,
    ChannelId,
    RouteId,
    IngressId,
    DeliveryId,
    ProjectionId,
    IntakeId,
    PersonId,
    AlertId,
    TimerId
);
