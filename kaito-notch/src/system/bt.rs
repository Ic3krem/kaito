//! Paired Bluetooth devices from their device nodes (one PnP query, ~50 ms; the association-endpoint query takes ~30 s):
//! BTHENUM\DEV_* / BTHLE\DEV_* are the devices, DEVPKEY_Device_IsConnected says connected, and DEVPKEY_Bluetooth_Battery
//! sits on a child node of the same container when the device reports it. Blocking: call off the UI thread.
use windows::core::{Interface, GUID, HSTRING};
use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationKind};
use windows::Foundation::IReference;

#[derive(Clone, Debug, PartialEq)]
pub struct BtDevice { pub name: String, pub connected: bool, pub battery: Option<u8> }

const BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
const CONNECTED: &str = "{83DA6326-97A6-4088-9453-A1923F573B29} 15";
const ID: &str = "System.Devices.DeviceInstanceId";
const CONTAINER: &str = "System.Devices.ContainerId";

fn get<T: windows::core::RuntimeType + 'static>(d: &DeviceInformation, key: &str) -> Option<T>
where IReference<T>: Interface {
    d.Properties().ok()?.Lookup(&HSTRING::from(key)).ok()?.cast::<IReference<T>>().ok()?.Value().ok()
}

fn text(d: &DeviceInformation, key: &str) -> Option<String> {
    d.Properties().ok()?.Lookup(&HSTRING::from(key)).ok()?.cast::<IReference<HSTRING>>().ok()?.Value().ok().map(|h| h.to_string())
}

pub fn devices() -> Vec<BtDevice> {
    let keys: Vec<HSTRING> = [BATTERY, CONNECTED, ID, CONTAINER].iter().map(|k| HSTRING::from(*k)).collect();
    let keys: windows_collections::IIterable<HSTRING> = keys.into();
    let Ok(nodes) = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(&HSTRING::from(r#"System.Devices.DeviceInstanceId:~<"BTH""#), &keys, DeviceInformationKind::Device)
        .and_then(|o| o.join()) else { return Vec::new() };
    let nodes: Vec<DeviceInformation> = nodes.into_iter().collect();
    let battery: Vec<(GUID, u8)> = nodes.iter().filter_map(|n| Some((get::<GUID>(n, CONTAINER)?, get::<u8>(n, BATTERY)?))).collect();
    let mut out: Vec<BtDevice> = nodes.iter().filter(|n| {
        let id = text(n, ID).unwrap_or_default().to_ascii_uppercase();
        id.starts_with(r"BTHENUM\DEV_") || id.starts_with(r"BTHLE\DEV_")
    }).filter_map(|n| {
        let c = get::<GUID>(n, CONTAINER);
        Some(BtDevice {
            name: n.Name().ok()?.to_string(),
            connected: get::<bool>(n, CONNECTED).unwrap_or(false),
            battery: c.and_then(|c| battery.iter().find(|(g, _)| *g == c).map(|(_, b)| (*b).min(100))),
        })
    }).collect();
    // one row per device (its classic and LE nodes), connected first
    out.sort_by(|a, b| a.name.cmp(&b.name).then(b.connected.cmp(&a.connected)));
    out.dedup_by(|a, b| a.name == b.name);
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.cmp(&b.name)));
    out
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore] // live read of this PC
    fn live_devices() { eprintln!("{:#?}", super::devices()); }
}
