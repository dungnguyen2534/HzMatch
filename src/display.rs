//! Monitors, their supported refresh rates, and switching the rate (Win32).

use crate::engine::MonitorState;
use crate::rates::{rates_for, Mode};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Devices::Display::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// Stable device interface path of the monitor (survives reboots / reordering).
    pub id: String,
    /// GDI device name, e.g. `\\.\DISPLAY1` (runtime handle).
    pub device: String,
    /// Friendly name from EDID, e.g. `DELL U2720Q`.
    pub name: String,
    pub w: u32,
    pub h: u32,
    pub bpp: u32,
    pub hz: u32,
    /// The rate saved as the Windows default (registry). Dynamic switches don't change it.
    pub reg_hz: u32,
    pub rates: Vec<u32>,
    pub primary: bool,
}

impl Monitor {
    pub fn state(&self) -> MonitorState {
        MonitorState { id: self.id.clone(), name: self.name.clone(), current_hz: self.hz, registry_hz: self.reg_hz, available: self.rates.clone() }
    }

    /// Label used in menus, e.g. `DELL U2720Q — 2560×1440 @ 144 Hz`.
    pub fn label(&self) -> String {
        format!("{} — {}×{} @ {} Hz", self.name, self.w, self.h, self.hz)
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

struct PathName {
    internal: bool,
    gdi: String,
    friendly: String,
    path: String,
}

/// Active display paths: GDI source name -> monitor friendly name + device path.
fn query_paths() -> Vec<PathName> {
    let mut out = Vec::new();
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != ERROR_SUCCESS {
            return out;
        }
        let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = vec![zeroed(); np as usize];
        let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = vec![zeroed(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), null_mut())
            != ERROR_SUCCESS
        {
            return out;
        }
        for p in paths.iter().take(np as usize) {
            let mut src: DISPLAYCONFIG_SOURCE_DEVICE_NAME = zeroed();
            src.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            src.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            src.header.adapterId = p.sourceInfo.adapterId;
            src.header.id = p.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut src.header) != 0 {
                continue;
            }
            let mut tgt: DISPLAYCONFIG_TARGET_DEVICE_NAME = zeroed();
            tgt.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            tgt.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            tgt.header.adapterId = p.targetInfo.adapterId;
            tgt.header.id = p.targetInfo.id;
            let (friendly, path, internal) = if DisplayConfigGetDeviceInfo(&mut tgt.header) == 0 {
                let tech = tgt.outputTechnology;
                let internal = tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
                    || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
                    || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED;
                (from_wide(&tgt.monitorFriendlyDeviceName), from_wide(&tgt.monitorDevicePath), internal)
            } else {
                (String::new(), String::new(), false)
            };
            out.push(PathName { internal, gdi: from_wide(&src.viewGdiDeviceName), friendly, path });
        }
    }
    out
}

fn mode(device: &[u16], which: u32) -> Option<DEVMODEW> {
    unsafe {
        let mut dm: DEVMODEW = zeroed();
        dm.dmSize = size_of::<DEVMODEW>() as u16;
        (EnumDisplaySettingsExW(device.as_ptr(), which, &mut dm, 0) != 0).then_some(dm)
    }
}

fn current_mode(device: &[u16]) -> Option<DEVMODEW> {
    mode(device, ENUM_CURRENT_SETTINGS)
}

fn all_modes(device: &[u16]) -> Vec<Mode> {
    let mut v = Vec::new();
    unsafe {
        let mut i = 0u32;
        loop {
            let mut dm: DEVMODEW = zeroed();
            dm.dmSize = size_of::<DEVMODEW>() as u16;
            if EnumDisplaySettingsExW(device.as_ptr(), i, &mut dm, 0) == 0 {
                break;
            }
            v.push(Mode { w: dm.dmPelsWidth, h: dm.dmPelsHeight, bpp: dm.dmBitsPerPel, hz: dm.dmDisplayFrequency });
            i += 1;
        }
    }
    v
}

/// All monitors attached to the desktop, primary first.
pub fn list_monitors() -> Vec<Monitor> {
    let paths = query_paths();
    let mut out = Vec::new();
    unsafe {
        let mut i = 0u32;
        loop {
            let mut dd: DISPLAY_DEVICEW = zeroed();
            dd.cb = size_of::<DISPLAY_DEVICEW>() as u32;
            if EnumDisplayDevicesW(null(), i, &mut dd, 0) == 0 {
                break;
            }
            i += 1;
            if dd.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP == 0 {
                continue;
            }
            let device = from_wide(&dd.DeviceName);
            let dev_w = wide(&device);
            let Some(cur) = current_mode(&dev_w) else { continue };
            let pn = paths.iter().find(|p| p.gdi.eq_ignore_ascii_case(&device));
            let id = match pn {
                Some(p) if !p.path.is_empty() => p.path.to_lowercase(),
                _ => {
                    // Fallback: monitor interface name via EnumDisplayDevices.
                    let mut md: DISPLAY_DEVICEW = zeroed();
                    md.cb = size_of::<DISPLAY_DEVICEW>() as u32;
                    if EnumDisplayDevicesW(dev_w.as_ptr(), 0, &mut md, 1) != 0 {
                        from_wide(&md.DeviceID).to_lowercase()
                    } else {
                        device.to_lowercase()
                    }
                }
            };
            let n = device.trim_start_matches(r"\\.\DISPLAY").to_string();
            let name = match pn {
                Some(p) if !p.friendly.is_empty() => p.friendly.clone(),
                Some(p) if p.internal => "Built-in display".to_string(),
                _ => format!("Display {n}"),
            };
            let (w, h, bpp) = (cur.dmPelsWidth, cur.dmPelsHeight, cur.dmBitsPerPel);
            let rates = rates_for(&all_modes(&dev_w), w, h, bpp);
            out.push(Monitor {
                id,
                device,
                name,
                w,
                h,
                bpp,
                hz: cur.dmDisplayFrequency,
                reg_hz: mode(&dev_w, ENUM_REGISTRY_SETTINGS).map(|d| d.dmDisplayFrequency).unwrap_or(0),
                rates,
                primary: dd.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0,
            });
        }
    }
    // Two identical monitors share a friendly name: suffix with the display number.
    let names: Vec<String> = out.iter().map(|m| m.name.clone()).collect();
    for m in &mut out {
        if names.iter().filter(|n| **n == m.name).count() > 1 {
            let n = m.device.trim_start_matches(r"\\.\DISPLAY").to_string();
            m.name = format!("{} ({n})", m.name);
        }
    }
    out.sort_by_key(|m| !m.primary);
    out
}

/// Switch `device` to `hz` at its current resolution. Tests the mode first; never applies an
/// unsupported mode. `persist` writes it as the Windows default (registry).
pub fn set_rate(device: &str, hz: u32, persist: bool) -> Result<(), String> {
    let dev_w = wide(device);
    let mut dm = current_mode(&dev_w).ok_or_else(|| format!("cannot read mode of {device}"))?;
    if dm.dmDisplayFrequency == hz && !persist {
        return Ok(());
    }
    dm.dmDisplayFrequency = hz;
    dm.dmFields = DM_DISPLAYFREQUENCY | DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
    unsafe {
        let r = ChangeDisplaySettingsExW(dev_w.as_ptr(), &dm, null_mut(), CDS_TEST, null());
        if r != DISP_CHANGE_SUCCESSFUL {
            return Err(format!("{device} rejected {hz} Hz (test code {r})"));
        }
        let flags = if persist { CDS_UPDATEREGISTRY } else { 0 };
        let r = ChangeDisplaySettingsExW(dev_w.as_ptr(), &dm, null_mut(), flags, null());
        if r != DISP_CHANGE_SUCCESSFUL {
            return Err(format!("{device} failed to switch to {hz} Hz (code {r})"));
        }
    }
    Ok(())
}

/// GDI device name (`\\.\DISPLAYn`) of an HMONITOR.
pub fn device_of_hmonitor(h: HMONITOR) -> Option<String> {
    unsafe {
        let mut mi: MONITORINFOEXW = zeroed();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        (GetMonitorInfoW(h, &mut mi as *mut _ as *mut MONITORINFO) != 0).then(|| from_wide(&mi.szDevice))
    }
}

pub fn monitor_id_for_hmonitor(h: HMONITOR, mons: &[Monitor]) -> Option<String> {
    let dev = device_of_hmonitor(h)?;
    mons.iter().find(|m| m.device.eq_ignore_ascii_case(&dev)).map(|m| m.id.clone())
}
