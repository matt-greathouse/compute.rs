//! Messages sent to the extension. Replies are correlated by request ID.
use serde::{Deserialize, Serialize};
use ts_rs::TS;
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Query {
    Tabs,
    Page,
    Text,
    Elements,
    Records,
    Rect,
    Guard,
    Url,
    Title,
    Focus,
}

#[derive(Serialize, Deserialize, TS)]
pub struct BrowserRequest {
    pub version: u8,
    pub id: String,
    pub op: Query,
    pub tab: Option<i32>,
    pub expected_url: Option<String>,
    pub selector: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fields: Option<std::collections::BTreeMap<String, String>>,
    pub point: Option<[f64; 2]>,
}

#[derive(Deserialize, Serialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Hello {
    pub version: u8,
    pub profile: String,
    pub secret: String,
    pub family: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub invitation: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, TS)]
pub struct Tab {
    pub id: i32,
    pub window: i32,
    pub index: i32,
    pub active: bool,
    pub focused: bool,
    pub url: String,
    pub title: String,
    pub bounds: [f64; 4],
    pub zoom: f64,
}
