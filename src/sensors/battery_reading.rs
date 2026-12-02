use super::{BatteryLevel, ChargingState};

/// Battery state reported by the device itself (Logitech HID++), fresher and richer than the
/// level Windows caches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryReading {
    /// `None` when the device reported neither a percentage nor a level range.
    pub level: Option<BatteryLevel>,
    pub charging: ChargingState,
}
