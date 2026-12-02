use std::collections::{BTreeMap, BTreeSet};

use windows::Win32::Devices::HumanInterfaceDevice::GUID_DEVINTERFACE_HID;
use windows::Win32::Foundation::HANDLE;

use super::hid_collection_path::logitech_ble_address;
use super::hidpp_channel::HidPpChannel;
use super::{BatteryReading, BluetoothAddress};
use crate::win::{debug_log, present_interface_paths};

/// Battery state of connected Logitech Bluetooth devices, read from the devices themselves over
/// HID++: unlike Windows' cached level it is fresh and includes charging. The same vendor channel
/// Logi Options+ uses; the protocol tags replies, so both programs can talk at once.
///
/// Requests go out on the Bluetooth refresh; replies and the devices' own status events arrive
/// asynchronously and are picked up through [`Self::wait_handles`] by the message loop.
#[derive(Default)]
pub struct HidPpBatteries {
    channels: BTreeMap<BluetoothAddress, HidPpChannel>,
    /// Logitech collections found not to be HID++ (keys, consumer controls), remembered so they
    /// are not reopened on every refresh.
    other_paths: BTreeSet<String>,
}

impl HidPpBatteries {
    pub fn reading(&self, address: BluetoothAddress) -> Option<BatteryReading> {
        self.channels.get(&address)?.reading()
    }

    /// Opens channels of newly connected devices, closes those of gone ones and asks every
    /// device for its battery state.
    pub fn refresh(&mut self) {
        let paths = match present_interface_paths(&GUID_DEVINTERFACE_HID) {
            Ok(paths) => paths,
            Err(error) => {
                debug_log(&format!("cannot list HID collections: {error:#}"));
                return;
            }
        };
        let present: BTreeSet<&str> = paths.iter().map(String::as_str).collect();
        self.other_paths
            .retain(|path| present.contains(path.as_str()));
        self.channels
            .retain(|_, channel| present.contains(channel.path.as_str()));

        for path in paths.iter() {
            let Some(address) = logitech_ble_address(path) else {
                continue;
            };
            if self.other_paths.contains(path) {
                continue;
            }
            if let Some(channel) = self.channels.get(&address) {
                // The device's HID++ channel is open already; this is one of its other collections.
                if channel.path != *path {
                    self.other_paths.insert(path.clone());
                }
                continue;
            }
            match HidPpChannel::open(path.clone()) {
                Ok(Some(channel)) => {
                    self.channels.insert(address, channel);
                }
                Ok(None) => {
                    self.other_paths.insert(path.clone());
                }
                // Tried again on the next refresh: the device may have just been connecting.
                Err(error) => debug_log(&format!("cannot open HID++ channel: {error:#}")),
            }
        }

        self.channels.retain(|address, channel| {
            channel
                .request()
                .inspect_err(|error| {
                    debug_log(&format!("HID++ request to {address} failed: {error:#}"))
                })
                .is_ok()
        });
    }

    /// Read events to wait on next to window messages; one per channel.
    pub fn wait_handles(&self) -> Vec<HANDLE> {
        self.channels
            .values()
            .map(HidPpChannel::read_event)
            .collect()
    }

    /// Takes the replies and events that have arrived. Returns `true` when any reading changed.
    pub fn receive(&mut self) -> bool {
        let mut changed = false;
        self.channels
            .retain(|address, channel| match channel.receive() {
                Ok(channel_changed) => {
                    changed |= channel_changed;
                    true
                }
                // Typically the device went to sleep and disconnected; it is reopened when it is back.
                Err(error) => {
                    debug_log(&format!("HID++ channel to {address} closed: {error:#}"));
                    changed |= channel.reading().is_some();
                    false
                }
            });
        changed
    }
}
