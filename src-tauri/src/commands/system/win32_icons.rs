use std::mem::size_of;
use std::path::Path;
use std::sync::Mutex;

use tauri::{AppHandle, Manager};
use windows::core::{Interface, BSTR, GUID, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Imaging::IWICImagingFactory;
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};
use windows::Win32::UI::Shell::{
    ExtractIconExW, IShellItem, IShellItemImageFactory, IShellLinkW, SHCreateItemFromParsingName,
    SHGetFileInfoW, ShellLink, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SIIGBF_ICONONLY,
    SIIGBF_RESIZETOFIT, SLGP_RAWPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassLongPtrW, SendMessageTimeoutW, GCLP_HICON, GCLP_HICONSM, HICON, ICON_BIG, ICON_SMALL,
    ICON_SMALL2, SMTO_ABORTIFHUNG, WM_GETICON,
};

use crate::models::WindowsPinnedApp;
use crate::os::wic::{
    hbitmap_to_png_bytes_with_factory, hicon_to_png_bytes, png_bytes_to_data_uri, to_wide_null,
};

use super::allowlist::{resolve_executable_on_path, strip_apps_folder_prefix};
use super::apps::{clean_shortcut_display_name, resolve_pin_target_and_key};
use super::icon_cache::BoundedIconCache;
use super::{
    expand_windows_env_vars, wide_buf_to_string, AppsSharedState, OwnedBitmapGuard, OwnedIconGuard,
};

const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};

pub(crate) fn extract_shell_item_image_png_bytes(
    item: &IShellItem,
    max_dim: u32,
    wic_factory: Option<&IWICImagingFactory>,
) -> Option<Vec<u8>> {
    let factory: IShellItemImageFactory = item.cast().ok()?;
    let size = SIZE {
        cx: max_dim as i32,
        cy: max_dim as i32,
    };
    let hbm = unsafe {
        factory
            .GetImage(size, SIIGBF_ICONONLY | SIIGBF_RESIZETOFIT)
            .or_else(|_| factory.GetImage(size, SIIGBF_RESIZETOFIT))
            .ok()?
    };
    let _bmp_guard = OwnedBitmapGuard(hbm);
    hbitmap_to_png_bytes_with_factory(wic_factory, hbm, max_dim)
}

fn extract_apps_folder_icon_png_bytes(aumid: &str) -> Option<Vec<u8>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let parsing_path = format!("shell:AppsFolder\\{aumid}");
    let wide = to_wide_null(&parsing_path);
    let item: IShellItem =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()? };
    extract_shell_item_image_png_bytes(&item, 48, None)
}

pub(crate) fn extract_shell_icon_png_bytes(path: &str) -> Option<Vec<u8>> {
    if let Some(aumid) = strip_apps_folder_prefix(path) {
        return extract_apps_folder_icon_png_bytes(aumid);
    }
    let resolved = resolve_executable_on_path(path);
    let target = resolved.as_deref().and_then(|p| p.to_str()).unwrap_or(path);
    let wide = to_wide_null(target);
    let mut shfi = SHFILEINFOW::default();
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok == 0 || shfi.hIcon.is_invalid() {
        return None;
    }
    let _icon_guard = OwnedIconGuard(shfi.hIcon);
    hicon_to_png_bytes(shfi.hIcon, 48)
}

fn extract_hwnd_borrowed_icon_png_bytes(hwnd: HWND) -> Option<Vec<u8>> {
    for icon_kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
        let mut result: usize = 0;
        let sent = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                WPARAM(icon_kind as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                40,
                Some(&mut result),
            )
        };
        if sent.0 != 0 && result != 0 {
            let hicon = HICON(result as *mut _);
            if let Some(bytes) = hicon_to_png_bytes(hicon, 48) {
                return Some(bytes);
            }
        }
    }

    for gclp in [GCLP_HICON, GCLP_HICONSM] {
        let raw = unsafe { GetClassLongPtrW(hwnd, gclp) };
        if raw != 0 {
            let hicon = HICON(raw as *mut _);
            if let Some(bytes) = hicon_to_png_bytes(hicon, 48) {
                return Some(bytes);
            }
        }
    }
    None
}

pub(crate) fn get_or_extract_icon(
    cache_opt: Option<&Mutex<BoundedIconCache>>,
    hwnd: Option<HWND>,
    exe_path: Option<&str>,
) -> Option<String> {
    let cache_key = exe_path
        .filter(|p| !p.trim().is_empty())
        .map(|p| p.to_ascii_lowercase());

    if let (Some(cache), Some(key)) = (cache_opt, cache_key.as_ref()) {
        if let Ok(mut guard) = cache.lock() {
            if let Some(Some(uri)) = guard.get_data_uri(key) {
                return Some(uri);
            }
        }
    }

    let extracted = exe_path
        .and_then(extract_shell_icon_png_bytes)
        .or_else(|| hwnd.and_then(extract_hwnd_borrowed_icon_png_bytes));

    let uri = extracted.as_deref().map(png_bytes_to_data_uri);

    if let (Some(cache), Some(key)) = (cache_opt, cache_key) {
        if let Ok(mut guard) = cache.lock() {
            guard.insert_png_bytes(key, extracted);
        }
    }

    uri
}

pub(crate) fn resolve_app_icon_for_exe(app: &AppHandle, exe_path: &str) -> Option<String> {
    let state = app.try_state::<AppsSharedState>();
    let cache = state.as_ref().map(|s| &s.icon_cache);
    get_or_extract_icon(cache, None, Some(exe_path))
}

pub(crate) fn extract_icon_from_location_png_bytes(
    icon_path: &str,
    icon_index: i32,
) -> Option<Vec<u8>> {
    let expanded = expand_windows_env_vars(icon_path);
    if expanded.is_empty() {
        return None;
    }
    let resolved = resolve_executable_on_path(&expanded);
    let target = resolved
        .as_deref()
        .and_then(|p| p.to_str())
        .unwrap_or(&expanded);
    let wide = to_wide_null(target);
    let mut large_icon = HICON::default();
    let extracted = unsafe {
        ExtractIconExW(
            PCWSTR(wide.as_ptr()),
            icon_index,
            Some(&mut large_icon),
            None,
            1,
        )
    };
    if extracted == 0 || large_icon.is_invalid() {
        return None;
    }
    let _guard = OwnedIconGuard(large_icon);
    hicon_to_png_bytes(large_icon, 48)
}

pub(crate) struct ParsedLnkMetadata {
    pub pin: WindowsPinnedApp,
    pub icon_location: Option<(String, i32)>,
}

pub(crate) fn parse_taskbar_lnk_pin_ex(
    lnk_path: &Path,
    icon_cache: Option<&Mutex<BoundedIconCache>>,
    extract_icon: bool,
) -> Option<ParsedLnkMetadata> {
    let lnk_str = lnk_path.to_str()?;
    let stem = lnk_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("App");
    let display_name = clean_shortcut_display_name(stem);

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let shell_link: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()? };
    let persist: IPersistFile = shell_link.cast().ok()?;
    let lnk_wide = to_wide_null(lnk_str);
    unsafe {
        persist.Load(PCWSTR(lnk_wide.as_ptr()), STGM_READ).ok()?;
    }

    let mut path_buf = [0u16; 1024];
    let _ =
        unsafe { shell_link.GetPath(&mut path_buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32) };
    let mut target_path = expand_windows_env_vars(&wide_buf_to_string(&path_buf));
    if target_path.is_empty() {
        path_buf.fill(0);
        let _ = unsafe { shell_link.GetPath(&mut path_buf, std::ptr::null_mut(), 0) };
        target_path = expand_windows_env_vars(&wide_buf_to_string(&path_buf));
    }

    let mut args_buf = [0u16; 1024];
    let _ = unsafe { shell_link.GetArguments(&mut args_buf) };
    let args_str = wide_buf_to_string(&args_buf);
    let args = if args_str.is_empty() {
        None
    } else {
        Some(args_str)
    };

    let mut icon_buf = [0u16; 1024];
    let mut icon_index = 0i32;
    let _ = unsafe { shell_link.GetIconLocation(&mut icon_buf, &mut icon_index) };
    let icon_loc = wide_buf_to_string(&icon_buf);

    let aumid: Option<String> = shell_link.cast::<IPropertyStore>().ok().and_then(|store| {
        let pv = unsafe { store.GetValue(&PKEY_APP_USER_MODEL_ID).ok()? };
        BSTR::try_from(&pv)
            .ok()
            .map(|b| b.to_string().trim().to_string())
            .filter(|s| !s.is_empty())
    });

    let (launch_path, app_key) =
        resolve_pin_target_and_key(&target_path, aumid.as_deref(), &display_name)?;

    let icon_location = (!icon_loc.is_empty()).then(|| (icon_loc.clone(), icon_index));

    let icon_base64 = if extract_icon {
        let cache_key = launch_path.to_ascii_lowercase();
        let cached_icon = icon_cache.and_then(|cache| {
            cache
                .lock()
                .ok()
                .and_then(|mut g| g.get_data_uri(&cache_key))
                .flatten()
        });

        cached_icon.or_else(|| {
            let extracted = extract_icon_from_location_png_bytes(&icon_loc, icon_index)
                .or_else(|| extract_shell_icon_png_bytes(lnk_str))
                .or_else(|| {
                    if !target_path.is_empty() {
                        extract_shell_icon_png_bytes(&target_path)
                    } else {
                        extract_shell_icon_png_bytes(&launch_path)
                    }
                });
            let uri = extracted.as_deref().map(png_bytes_to_data_uri);

            if let Some(cache) = icon_cache {
                if let Ok(mut guard) = cache.lock() {
                    guard.insert_png_bytes(cache_key, extracted);
                }
            }
            uri
        })
    } else {
        None
    };

    Some(ParsedLnkMetadata {
        pin: WindowsPinnedApp {
            id: format!("winpin-{app_key}"),
            app_key,
            name: display_name,
            launch_path,
            args,
            icon_base64,
        },
        icon_location,
    })
}

pub(crate) fn parse_taskbar_lnk_pin(
    lnk_path: &Path,
    icon_cache: Option<&Mutex<BoundedIconCache>>,
) -> Option<WindowsPinnedApp> {
    parse_taskbar_lnk_pin_ex(lnk_path, icon_cache, true).map(|meta| meta.pin)
}
