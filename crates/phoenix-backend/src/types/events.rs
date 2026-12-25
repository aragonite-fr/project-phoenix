use phoenix_model::Id;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuildEvent {
    pub id: Id,
    pub name: String,
    pub description: String,
    pub start: i64,
    pub end: Option<i64>,
    pub status: u8,
    pub channel: Option<Id>,
    pub location: Option<String>,
    pub user_count: u32,
    pub creator: Option<Id>,
    pub image: Option<String>,
    pub recurrence: Option<serde_json::Value>,
}
