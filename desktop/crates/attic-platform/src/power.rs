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
    Battery,
    Other,
}

/// Reads a sysfs `type` file. AC adapters and mains supplies count as mains.
#[cfg(any(test, target_os = "linux"))]
fn supply_kind(text: &str) -> SupplyKind {
    match text.trim() {
        "AC" | "Mains" => SupplyKind::Mains,
        "Battery" => SupplyKind::Battery,
        _ => SupplyKind::Other,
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

/// Mains online wins; an offline mains line or a battery means the machine is on battery. Supplies
/// that say nothing give no answer.
#[cfg(any(test, target_os = "linux"))]
fn supplies_on_ac(supplies: &[(SupplyKind, Option<bool>)]) -> Option<bool> {
    if supplies
        .iter()
        .any(|(kind, online)| *kind == SupplyKind::Mains && *online == Some(true))
    {
        return Some(true);
    }
    if supplies
        .iter()
        .any(|(kind, online)| *kind == SupplyKind::Mains && online.is_some())
        || supplies
            .iter()
            .any(|(kind, _)| *kind == SupplyKind::Battery)
    {
        return Some(false);
    }
    None
}

#[cfg(target_os = "linux")]
fn linux_on_ac_power() -> Option<bool> {
    use std::fs;
    use std::path::Path;

    let mut supplies = Vec::new();
    for entry in fs::read_dir(Path::new("/sys/class/power_supply"))
        .ok()?
        .flatten()
    {
        let path = entry.path();
        let kind = supply_kind(&fs::read_to_string(path.join("type")).unwrap_or_default());
        let online = supply_online(&fs::read_to_string(path.join("online")).unwrap_or_default());
        supplies.push((kind, online));
    }
    supplies_on_ac(&supplies)
}

#[cfg(test)]
mod tests {
    use super::{
        SupplyKind, pmset_on_ac, power_status_on_ac, supplies_on_ac, supply_kind, supply_online,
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
        assert_eq!(supply_kind("USB\n"), SupplyKind::Other);
        assert_eq!(supply_online("1\n"), Some(true));
        assert_eq!(supply_online("0\n"), Some(false));
        assert_eq!(supply_online(""), None);
    }

    #[test]
    fn mains_online_wins_over_a_battery() {
        use SupplyKind::{Battery, Mains, Other};
        assert_eq!(
            supplies_on_ac(&[(Battery, Some(false)), (Mains, Some(true))]),
            Some(true)
        );
        assert_eq!(
            supplies_on_ac(&[(Battery, Some(true)), (Mains, Some(false))]),
            Some(false)
        );
        assert_eq!(supplies_on_ac(&[(Battery, Some(true))]), Some(false));
        assert_eq!(supplies_on_ac(&[(Mains, Some(false))]), Some(false));
        assert_eq!(supplies_on_ac(&[(Mains, None), (Other, None)]), None);
        assert_eq!(supplies_on_ac(&[]), None);
    }
}
