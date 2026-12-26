use std::path::Path;
use std::sync::Mutex;

pub(crate) use limzshell_core::services::apps::{
    extract_icon_from_location_png_bytes, extract_shell_icon_png_bytes,
    extract_shell_item_image_png_bytes, get_or_extract_icon_data_uri as get_or_extract_icon,
    ParsedLnkMetadata,
};

use super::icon_cache::BoundedIconCache;

pub(crate) fn parse_taskbar_lnk_pin_ex(
    lnk_path: &Path,
    icon_cache: Option<&Mutex<BoundedIconCache>>,
    extract_icon: bool,
) -> Option<ParsedLnkMetadata> {
    limzshell_core::services::apps::parse_taskbar_lnk_pin_ex(
        lnk_path,
        icon_cache,
        extract_icon,
        true,
    )
}
