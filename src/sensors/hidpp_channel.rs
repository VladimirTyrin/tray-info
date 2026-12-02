use anyhow::Result;

use super::BatteryReading;
use super::unified_battery::{REPORT_LENGTH, ReportOutcome, UnifiedBattery};
use crate::win::HidDevice;

/// Logitech's vendor usage page for HID++ long reports.
const HIDPP_USAGE_PAGE: u16 = 0xFF43;

/// The HID++ collection of one Logitech device and what it last said about its battery.
pub struct HidPpChannel {
    pub path: String,
    device: HidDevice,
    battery: UnifiedBattery,
    reading: Option<BatteryReading>,
}

impl HidPpChannel {
    /// `None` when the collection at `path` is not a HID++ one.
    pub fn open(path: String) -> Result<Option<Self>> {
        let Some(device) = HidDevice::open(&path, HIDPP_USAGE_PAGE, REPORT_LENGTH)? else {
            return Ok(None);
        };
        Ok(Some(Self {
            path,
            device,
            battery: UnifiedBattery::new(),
            reading: None,
        }))
    }

    pub fn reading(&self) -> Option<BatteryReading> {
        self.reading
    }

    pub fn read_event(&self) -> windows::Win32::Foundation::HANDLE {
        self.device.read_event()
    }

    /// Asks for the battery state (or, the first time, for where the battery feature is).
    pub fn request(&mut self) -> Result<()> {
        if let Some(request) = self.battery.next_request() {
            // A request still on its way is fine to skip: the next refresh sends another.
            self.device.send(&request)?;
        }
        Ok(())
    }

    /// Handles every report that has arrived. Returns `true` when the reading changed.
    pub fn receive(&mut self) -> Result<bool> {
        let mut changed = false;
        while let Some(report) = self.device.take_report()? {
            match self.battery.on_report(&report) {
                ReportOutcome::FeatureFound => self.request()?,
                ReportOutcome::Reading(reading) => {
                    changed |= self.reading != Some(reading);
                    self.reading = Some(reading);
                }
                ReportOutcome::Ignored => {}
            }
        }
        Ok(changed)
    }
}
