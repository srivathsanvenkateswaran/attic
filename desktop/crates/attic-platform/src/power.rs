//! Whether the machine is drawing from mains power.
//!
//! Analysis waits for mains power on every OS. macOS reads `pmset -g batt`, Windows asks the power
//! manager and Linux reads `/sys/class/power_supply`. `None` means the machine gave no usable
//! answer; the caller decides whether to wait or to run anyway.

/// True on mains power, false on battery, `None` when the answer is unavailable.
pub fn on_ac_power() -> Option<bool> {
    #[cfg(target_os = "macos")]
    {
        macos_on_ac_power()
    }
    #[cfg(target_os = "windows")]
    {
        windows_on_ac_power()
    }
    #[cfg(target_os = "linux")]
    {
        linux_on_ac_power()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        None
    }
}

// `pmset` names the source in its output. A failed probe gives no answer, so the caller can choose
// to run rather than wait forever.
#[cfg(target_os = "macos")]
fn macos_on_ac_power() -> Option<bool> {
    let output = std::process::Command::new("pmset")
        .args(["-g", "batt"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(pmset_on_ac(&String::from_utf8_lossy(&output.stdout)))
}

/// Reads the source named by `pmset -g batt`. A machine with no battery reports AC power.
#[cfg(any(test, target_os = "macos"))]
fn pmset_on_ac(text: &str) -> bool {
    !text.contains("'Battery Power'")
}

#[cfg(target_os = "windows")]
fn windows_on_ac_power() -> Option<bool> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is an initialised struct that stays alive through the call.
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return None;
    }
    power_status_on_ac(status.ACLineStatus, status.BatteryFlag)
}

/// Reads Win32's `ACLineStatus` (1 mains, 0 battery, 255 unknown) and `BatteryFlag`. Bit 0x80 means
/// there is no battery, which counts as mains even when the line status is unknown.
#[cfg(any(test, target_os = "windows"))]
fn power_status_on_ac(ac_line_status: u8, battery_flag: u8) -> Option<bool> {
    match ac_line_status {
        1 => Some(true),
        0 => Some(false),
        _ if battery_flag & 0x80 != 0 => Some(true),
        _ => None,
    }
}

#[cfg(any(test, target_os = "linux"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SupplyKind {
    Mains,
    Usb,
    Battery,
    Other,
}

/// Reads a sysfs `type` file. AC adapters, mains supplies and USB chargers count as mains.
#[cfg(any(test, target_os = "linux"))]
fn supply_kind(text: &str) -> SupplyKind {
    match text.trim() {
        "AC" | "Mains" => SupplyKind::Mains,
        "USB" | "USB_PD" => SupplyKind::Usb,
        "Battery" => SupplyKind::Battery,
        _ => SupplyKind::Other,
    }
}

/// Peripheral batteries have `scope=Device`; they say nothing about the machine's own power.
#[cfg(any(test, target_os = "linux"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SupplyScope {
    System,
    Device,
}

#[cfg(any(test, target_os = "linux"))]
fn supply_scope(text: &str) -> SupplyScope {
    match text.trim() {
        "Device" => SupplyScope::Device,
        _ => SupplyScope::System,
    }
}

/// Reads a sysfs `online` file. An absent or unreadable value is no answer.
#[cfg(any(test, target_os = "linux"))]
fn supply_online(text: &str) -> Option<bool> {
    match text.trim() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

/// Mains or USB power online wins; an offline mains line or a system battery means the machine is
/// on battery. Device-scoped supplies and supplies that say nothing give no answer.
#[cfg(any(test, target_os = "linux"))]
fn supplies_on_ac(supplies: &[(SupplyKind, SupplyScope, Option<bool>)]) -> Option<bool> {
    let system: Vec<_> = supplies
        .iter()
        .filter(|(_, scope, _)| *scope == SupplyScope::System)
        .collect();
    if system.iter().any(|(kind, _, online)| {
        (*kind == SupplyKind::Mains || *kind == SupplyKind::Usb) && *online == Some(true)
    }) {
        return Some(true);
    }
    if system
        .iter()
        .any(|(kind, _, online)| *kind == SupplyKind::Mains && online.is_some())
        || system
            .iter()
            .any(|(kind, _, _)| *kind == SupplyKind::Battery)
    {
        return Some(false);
    }
    None
}

#[cfg(any(test, target_os = "linux"))]
fn supplies_from_dir(
    root: &std::path::Path,
) -> Option<Vec<(SupplyKind, SupplyScope, Option<bool>)>> {
    use std::fs;

    let mut supplies = Vec::new();
    for entry in fs::read_dir(root).ok()?.flatten() {
        let path = entry.path();
        let kind = supply_kind(&fs::read_to_string(path.join("type")).unwrap_or_default());
        let scope = supply_scope(&fs::read_to_string(path.join("scope")).unwrap_or_default());
        let online = supply_online(&fs::read_to_string(path.join("online")).unwrap_or_default());
        supplies.push((kind, scope, online));
    }
    Some(supplies)
}

#[cfg(target_os = "linux")]
fn linux_on_ac_power() -> Option<bool> {
    let supplies = supplies_from_dir(std::path::Path::new("/sys/class/power_supply"))?;
    supplies_on_ac(&supplies)
}

#[cfg(test)]
mod tests {
    use super::{
        SupplyKind, pmset_on_ac, power_status_on_ac, supplies_from_dir, supplies_on_ac,
        supply_kind, supply_online,
    };

    #[test]
    fn pmset_names_the_power_source() {
        assert!(pmset_on_ac("Now drawing from 'AC Power'\n"));
        assert!(!pmset_on_ac("Now drawing from 'Battery Power'\n"));
        assert!(pmset_on_ac(""));
    }

    #[test]
    fn win32_status_reads_mains_and_battery() {
        assert_eq!(power_status_on_ac(1, 0), Some(true));
        assert_eq!(power_status_on_ac(0, 1), Some(false));
        assert_eq!(power_status_on_ac(255, 0x80), Some(true));
        assert_eq!(power_status_on_ac(255, 1), None);
    }

    #[test]
    fn sysfs_type_and_online_are_trimmed() {
        assert_eq!(supply_kind("AC\n"), SupplyKind::Mains);
        assert_eq!(supply_kind("Mains\n"), SupplyKind::Mains);
        assert_eq!(supply_kind("Battery\n"), SupplyKind::Battery);
        assert_eq!(supply_kind("USB\n"), SupplyKind::Usb);
        assert_eq!(supply_online("1\n"), Some(true));
        assert_eq!(supply_online("0\n"), Some(false));
        assert_eq!(supply_online(""), None);
    }

    #[test]
    fn mains_online_wins_over_a_battery() {
        use super::SupplyScope::System;
        use SupplyKind::{Battery, Mains, Other};
        assert_eq!(
            supplies_on_ac(&[(Battery, System, Some(false)), (Mains, System, Some(true))]),
            Some(true)
        );
        assert_eq!(
            supplies_on_ac(&[(Battery, System, Some(true)), (Mains, System, Some(false))]),
            Some(false)
        );
        assert_eq!(
            supplies_on_ac(&[(Battery, System, Some(true))]),
            Some(false)
        );
        assert_eq!(supplies_on_ac(&[(Mains, System, Some(false))]), Some(false));
        assert_eq!(
            supplies_on_ac(&[(Mains, System, None), (Other, System, None)]),
            None
        );
        assert_eq!(supplies_on_ac(&[]), None);
    }

    #[test]
    fn device_scoped_batteries_are_not_the_desktop_battery() {
        use super::SupplyScope::{Device, System};
        use SupplyKind::{Battery, Mains};
        // A Bluetooth mouse or a controller must not stop analysis on a plugged-in desktop.
        assert_eq!(
            supplies_on_ac(&[(Battery, Device, Some(true)), (Mains, System, Some(true))]),
            Some(true)
        );
        assert_eq!(supplies_on_ac(&[(Battery, Device, Some(true))]), None);
    }

    #[test]
    fn online_usb_supplies_count_as_mains() {
        use super::SupplyScope::System;
        use SupplyKind::Usb;
        assert_eq!(supply_kind("USB\n"), Usb);
        assert_eq!(supply_kind("USB_PD\n"), Usb);
        assert_eq!(supplies_on_ac(&[(Usb, System, Some(true))]), Some(true));
        assert_eq!(supplies_on_ac(&[(Usb, System, Some(false))]), None);
    }

    #[test]
    fn fake_sysfs_trees_report_mains_and_battery() {
        use std::fs;

        fn supply(root: &std::path::Path, name: &str, files: &[(&str, &str)]) {
            let dir = root.join(name);
            fs::create_dir_all(&dir).unwrap();
            for (file, text) in files {
                fs::write(dir.join(file), text).unwrap();
            }
        }

        let root = tempfile::tempdir().unwrap();
        supply(
            root.path(),
            "mouse",
            &[("type", "Battery\n"), ("scope", "Device\n")],
        );
        supply(
            root.path(),
            "AC",
            &[
                ("type", "Mains\n"),
                ("scope", "System\n"),
                ("online", "1\n"),
            ],
        );
        let supplies = supplies_from_dir(root.path()).unwrap();
        assert_eq!(supplies_on_ac(&supplies), Some(true));

        let root = tempfile::tempdir().unwrap();
        supply(
            root.path(),
            "BAT0",
            &[("type", "Battery\n"), ("scope", "System\n")],
        );
        supply(
            root.path(),
            "AC",
            &[
                ("type", "Mains\n"),
                ("scope", "System\n"),
                ("online", "0\n"),
            ],
        );
        let supplies = supplies_from_dir(root.path()).unwrap();
        assert_eq!(supplies_on_ac(&supplies), Some(false));
    }
}
