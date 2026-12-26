use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RunningApp {
    #[ts(type = "number")]
    pub hwnd: isize,
    pub title: String,
    pub process_name: String,
    pub executable_path: Option<String>,
    pub icon_base64: Option<String>,
    pub is_minimized: bool,
    pub is_focused: bool,
    pub app_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WindowPreview {
    #[ts(type = "number")]
    pub hwnd: isize,
    pub title: String,
    pub is_minimized: bool,
    pub thumbnail_base64: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WindowsPinnedApp {
    pub id: String,
    pub app_key: String,
    pub name: String,
    pub launch_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub args: Option<String>,
    pub icon_base64: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DockRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    #[ts(type = "number")]
    pub hwnd: isize,
    pub title: String,
    pub process_name: String,
    pub executable_path: Option<String>,
    pub is_minimized: bool,
    pub is_focused: bool,
    pub monitor_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub enum FullscreenMode {
    #[default]
    None,
    BorderlessOrVideo,
    ExclusiveGame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EdgePeekEvent {
    pub peeking: bool,
    #[serde(default)]
    pub alert_peek_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub struct FullscreenEvent {
    pub is_fullscreen: bool,
    #[serde(default)]
    pub mode: FullscreenMode,
    pub reason: Option<String>,
    #[ts(type = "number | null")]
    pub foreground_hwnd: Option<isize>,
    pub bypass_hooks: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "lowercase")]
pub enum MaximizedDockBehavior {
    #[default]
    AutoHide,
    WorkArea,
    Float,
}

fn default_enable_custom_hooks() -> bool {
    true
}

fn default_suppress_native_toasts() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaskbarSettings {
    pub hide_taskbar: bool,
    pub maximized_behavior: MaximizedDockBehavior,
    #[serde(default = "default_enable_custom_hooks")]
    pub enable_custom_hooks: bool,
    #[serde(default = "default_suppress_native_toasts")]
    pub suppress_native_toasts: bool,
}

impl Default for TaskbarSettings {
    fn default() -> Self {
        Self {
            hide_taskbar: true,
            maximized_behavior: MaximizedDockBehavior::AutoHide,
            enable_custom_hooks: true,
            suppress_native_toasts: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SwitcherOpenEvent {
    pub windows: Vec<RunningApp>,
    #[ts(type = "number")]
    pub initial_index: usize,
    pub reverse: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SwitcherStepEvent {
    pub reverse: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub struct DockVisibilityEvent {
    pub auto_hidden: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EmergencyRestoreEvent {
    pub message: String,
}
