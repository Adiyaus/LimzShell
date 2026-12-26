use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StashItem {
    pub id: String,
    pub name: String,
    pub path: String,
    pub extension: String,
    pub is_dir: bool,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub size_bytes: u64,
    pub mime_hint: Option<String>,
    pub thumbnail_base64: Option<String>,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub added_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum DropzoneImageFormat {
    Png,
    Jpeg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum DropzoneResizePreset {
    Original,
    Max1920,
    Max1280,
    Max800,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DropzoneActionResult {
    pub action: String,
    pub output_paths: Vec<String>,
    pub summary: String,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ClipboardItemKind {
    Text,
    Image,
    Files,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItem {
    pub id: String,
    pub kind: ClipboardItemKind,
    pub preview_text: String,
    pub thumbnail_base64: Option<String>,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub timestamp: u64,
    pub pinned: bool,
}
