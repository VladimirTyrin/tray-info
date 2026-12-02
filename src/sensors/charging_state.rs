/// What a device reports about its charger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargingState {
    Discharging,
    Charging,
    /// Plugged in and fully charged.
    Full,
}
