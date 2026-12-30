use super::explain;
use crate::Display;
use anyhow::{Result, bail};
use recap_lang::{tr, trf};
use std::collections::HashMap;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{EDD_GET_DEVICE_INTERFACE_NAME, MONITORINFOF_PRIMARY};
use windows::core::{BOOL, PCWSTR};

pub struct Monitor {
    pub handle: HMONITOR,
    /// Made from the path of the device, so it stays the same when other screens come and go.
    pub id: u32,
    /// \\.\DISPLAY1
    source: String,
    pub main: bool,
    width: u32,
    height: u32,
}

fn text(units: &[u16]) -> String {
    String::from_utf16_lossy(&units[..units.iter().position(|u| *u == 0).unwrap_or(units.len())])
}

pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn add(handle: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        unsafe { &mut *(list.0 as *mut Vec<HMONITOR>) }.push(handle);
        true.into()
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut handles as isize)) };
    handles.into_iter().filter_map(describe).collect()
}

fn describe(handle: HMONITOR) -> Option<Monitor> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // None when the screen was disconnected a moment ago.
    unsafe { GetMonitorInfoW(handle, (&raw mut info).cast()) }.ok().ok()?;
    let name = PCWSTR(info.szDevice.as_ptr());
    // Real pixels, whatever scaling the app is told about.
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe { EnumDisplaySettingsW(name, ENUM_CURRENT_SETTINGS, &mut mode) }.ok().ok()?;
    let mut device = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    let source = text(&info.szDevice);
    let has_path = unsafe { EnumDisplayDevicesW(name, 0, &mut device, EDD_GET_DEVICE_INTERFACE_NAME) }.as_bool();
    let path = if has_path { text(&device.DeviceID) } else { source.clone() };
    // FNV-1a.
    let id = path.bytes().fold(0x811C_9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)).max(1);
    let main = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
    Some(Monitor { handle, id, source, main, width: mode.dmPelsWidth, height: mode.dmPelsHeight })
}

/// `None`: the main display.
pub fn find(id: Option<u32>) -> Option<Monitor> {
    monitors().into_iter().find(|m| id.map_or(m.main, |id| m.id == id))
}

pub fn list() -> Result<Vec<Display>> {
    let monitors = monitors();
    if monitors.is_empty() {
        bail!(tr!("No screen was found.", "Không tìm thấy màn hình nào."));
    }
    let names = names().unwrap_or_default();
    Ok(monitors
        .iter()
        .enumerate()
        .map(|(i, m)| Display {
            id: m.id,
            name: names.get(&m.source).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| trf!("Screen {}", "Màn hình {}", i + 1)),
            width: m.width,
            height: m.height,
            is_main: m.main,
        })
        .collect())
}

/// \\.\DISPLAY1 to the name on the box, such as "DELL S2721DS". Built-in screens usually have none.
fn names() -> Result<HashMap<String, String>> {
    let (mut path_count, mut mode_count) = (0, 0);
    let what = tr!("Could not read the screen names", "Không đọc được tên màn hình");
    unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) }.ok().map_err(|e| explain(what, e))?;
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
    unsafe { QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut path_count, paths.as_mut_ptr(), &mut mode_count, modes.as_mut_ptr(), None) }
        .ok()
        .map_err(|e| explain(what, e))?;
    paths.truncate(path_count as usize);
    let mut out = HashMap::new();
    for path in paths {
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        source.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of_val(&source) as u32,
            adapterId: path.sourceInfo.adapterId,
            id: path.sourceInfo.id,
        };
        let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
        target.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: size_of_val(&target) as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
        };
        // The header is the first field, and Windows fills the whole structure behind it.
        let found = unsafe { DisplayConfigGetDeviceInfo((&raw mut source).cast()) == 0 && DisplayConfigGetDeviceInfo((&raw mut target).cast()) == 0 };
        if found {
            out.entry(text(&source.viewGdiDeviceName)).or_insert_with(|| text(&target.monitorFriendlyDeviceName));
        }
    }
    Ok(out)
}
