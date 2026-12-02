//! Logitech HID++ 2.0 `UNIFIED_BATTERY` (feature 0x1004) over a device's vendor HID collection.
//!
//! Every message is a 20-byte "long" report: report id, device index, feature index,
//! function << 4 | software id, then parameters. Feature indexes differ per device, so the
//! index is first looked up through the root feature.

use super::{BatteryLevel, BatteryReading, ChargingState};

pub const REPORT_LENGTH: usize = 20;
const LONG_REPORT: u8 = 0x11;
/// Index of a device connected directly (Bluetooth) rather than through a receiver.
const DIRECT_DEVICE: u8 = 0xFF;
const ROOT_FEATURE: u8 = 0x00;
const ROOT_GET_FEATURE: u8 = 0;
const UNIFIED_BATTERY_ID: u16 = 0x1004;
const GET_STATUS: u8 = 1;
/// Status broadcast the device sends on its own when the battery state changes.
const STATUS_EVENT: u8 = 0;
/// Tags our requests so replies to other programs (Logi Options+) are ignored; events use 0.
const SOFTWARE_ID: u8 = 0x0A;
const ERROR_FEATURE: u8 = 0xFF;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lookup {
    Pending,
    Found(u8),
    Unsupported,
}

/// What a received report meant for the battery state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportOutcome {
    /// Not addressed to us or not about the battery.
    Ignored,
    /// The feature index is known now: send [`UnifiedBattery::next_request`] right away.
    FeatureFound,
    Reading(BatteryReading),
}

/// Request/reply state of the battery feature on one device.
#[derive(Debug)]
pub struct UnifiedBattery {
    lookup: Lookup,
}

impl UnifiedBattery {
    pub fn new() -> Self {
        Self {
            lookup: Lookup::Pending,
        }
    }

    /// The request to send now: the feature lookup until it is answered, then the status.
    /// `None` when the device has no such feature.
    pub fn next_request(&self) -> Option<[u8; REPORT_LENGTH]> {
        match self.lookup {
            Lookup::Pending => Some(request(
                ROOT_FEATURE,
                ROOT_GET_FEATURE,
                &UNIFIED_BATTERY_ID.to_be_bytes(),
            )),
            Lookup::Found(index) => Some(request(index, GET_STATUS, &[])),
            Lookup::Unsupported => None,
        }
    }

    pub fn on_report(&mut self, report: &[u8]) -> ReportOutcome {
        if report.len() < 8 || report[0] != LONG_REPORT || report[1] != DIRECT_DEVICE {
            return ReportOutcome::Ignored;
        }
        let feature = report[2];
        let function = report[3] >> 4;
        let software_id = report[3] & 0x0F;
        if feature == ERROR_FEATURE {
            // Error layout: 0xFF, failed feature index, failed function | software id, code.
            if report[3] == ROOT_FEATURE && report[4] & 0x0F == SOFTWARE_ID {
                self.lookup = Lookup::Unsupported;
            }
            return ReportOutcome::Ignored;
        }
        match self.lookup {
            Lookup::Pending
                if feature == ROOT_FEATURE
                    && function == ROOT_GET_FEATURE
                    && software_id == SOFTWARE_ID =>
            {
                // Index 0 means the device does not implement the feature.
                if report[4] == 0 {
                    self.lookup = Lookup::Unsupported;
                    ReportOutcome::Ignored
                } else {
                    self.lookup = Lookup::Found(report[4]);
                    ReportOutcome::FeatureFound
                }
            }
            Lookup::Found(index)
                if feature == index
                    && ((function == GET_STATUS && software_id == SOFTWARE_ID)
                        || (function == STATUS_EVENT && software_id == 0)) =>
            {
                ReportOutcome::Reading(parse_status(report[4], report[5], report[6]))
            }
            _ => ReportOutcome::Ignored,
        }
    }
}

fn request(feature: u8, function: u8, parameters: &[u8]) -> [u8; REPORT_LENGTH] {
    let mut report = [0u8; REPORT_LENGTH];
    report[0] = LONG_REPORT;
    report[1] = DIRECT_DEVICE;
    report[2] = feature;
    report[3] = (function << 4) | SOFTWARE_ID;
    report[4..4 + parameters.len()].copy_from_slice(parameters);
    report
}

/// `percent` is the state of charge, or 0 when the device only reports a range in `levels`
/// (bit 0 critical, 1 low, 2 good, 3 full).
fn parse_status(percent: u8, levels: u8, charging: u8) -> BatteryReading {
    let level = if percent > 0 {
        BatteryLevel::new(percent)
    } else {
        let approximate = match levels {
            l if l & 0x08 != 0 => Some(100),
            l if l & 0x04 != 0 => Some(50),
            l if l & 0x02 != 0 => Some(20),
            l if l & 0x01 != 0 => Some(5),
            _ => None,
        };
        approximate.and_then(BatteryLevel::new)
    };
    let charging = match charging {
        1 | 2 => ChargingState::Charging,
        3 => ChargingState::Full,
        // 0 is discharging; 4 is a charging error, which means it is not charging either.
        _ => ChargingState::Discharging,
    };
    BatteryReading { level, charging }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(feature: u8, function_and_id: u8, parameters: &[u8]) -> [u8; REPORT_LENGTH] {
        let mut report = [0u8; REPORT_LENGTH];
        report[..4].copy_from_slice(&[LONG_REPORT, DIRECT_DEVICE, feature, function_and_id]);
        report[4..4 + parameters.len()].copy_from_slice(parameters);
        report
    }

    /// The battery feature found at index 8, as the MX Keys S reports it.
    fn found() -> UnifiedBattery {
        let mut battery = UnifiedBattery::new();
        let outcome = battery.on_report(&report(ROOT_FEATURE, SOFTWARE_ID, &[8, 0, 0]));
        assert_eq!(outcome, ReportOutcome::FeatureFound);
        battery
    }

    fn level(percent: u8) -> Option<BatteryLevel> {
        BatteryLevel::new(percent)
    }

    #[test]
    fn first_request_looks_up_the_feature_through_root() {
        let request = UnifiedBattery::new()
            .next_request()
            .expect("lookup request");

        assert_eq!(request[2], ROOT_FEATURE);
        assert_eq!(u16::from_be_bytes([request[4], request[5]]), 0x1004);
    }

    #[test]
    fn after_lookup_status_is_requested_from_the_found_index() {
        let request = found().next_request().expect("status request");

        assert_eq!(request[2], 8);
        assert_eq!(request[3] >> 4, GET_STATUS);
    }

    #[test]
    fn status_reply_gives_level_and_charging() {
        let mut battery = found();

        let outcome = battery.on_report(&report(8, 0x10 | SOFTWARE_ID, &[30, 0x02, 1, 1]));

        assert_eq!(
            outcome,
            ReportOutcome::Reading(BatteryReading {
                level: level(30),
                charging: ChargingState::Charging,
            })
        );
    }

    #[test]
    fn unsolicited_status_event_is_a_reading() {
        let mut battery = found();

        let outcome = battery.on_report(&report(8, 0x00, &[100, 0x08, 3, 1]));

        assert_eq!(
            outcome,
            ReportOutcome::Reading(BatteryReading {
                level: level(100),
                charging: ChargingState::Full,
            })
        );
    }

    #[test]
    fn replies_to_other_programs_are_ignored() {
        let mut battery = found();

        let outcome = battery.on_report(&report(8, 0x10 | 0x03, &[30, 0x02, 1, 1]));

        assert_eq!(outcome, ReportOutcome::Ignored);
    }

    #[test]
    fn missing_feature_stops_requests() {
        let mut battery = UnifiedBattery::new();

        battery.on_report(&report(ROOT_FEATURE, SOFTWARE_ID, &[0, 0, 0]));

        assert_eq!(battery.next_request(), None);
    }

    #[test]
    fn error_reply_to_lookup_stops_requests() {
        let mut battery = UnifiedBattery::new();

        battery.on_report(&report(ERROR_FEATURE, ROOT_FEATURE, &[SOFTWARE_ID, 0x05]));

        assert_eq!(battery.next_request(), None);
    }

    #[test]
    fn level_range_stands_in_for_missing_percentage() {
        let mut battery = found();

        let outcome = battery.on_report(&report(8, 0x10 | SOFTWARE_ID, &[0, 0x04, 0, 0]));

        assert_eq!(
            outcome,
            ReportOutcome::Reading(BatteryReading {
                level: level(50),
                charging: ChargingState::Discharging,
            })
        );
    }
}
