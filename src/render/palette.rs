//! Maps sensor readings to icon specs: what to draw and in which colours.

use super::{IconSpec, Rgb, Symbol, TaskbarTheme};
use crate::sensors::{BatteryLevel, Celsius, ChargingState, DeviceKind, TemperatureReading, Watts};

const PLACEHOLDER: &str = "--";

const CPU_LIMITS: TemperatureLimits = TemperatureLimits {
    warm: Celsius(75.0),
    hot: Celsius(90.0),
};
/// GPUs throttle earlier than CPUs, typically at 83–87 °C, so red has to start below that.
const GPU_LIMITS: TemperatureLimits = TemperatureLimits {
    warm: Celsius(75.0),
    hot: Celsius(85.0),
};
const LOW_BATTERY_PERCENT: u8 = 20;
const MEDIUM_BATTERY_PERCENT: u8 = 40;

struct TemperatureLimits {
    warm: Celsius,
    hot: Celsius,
}

struct Colors {
    foreground: Rgb,
    muted: Rgb,
    track: Rgb,
    power: Rgb,
    charging: Rgb,
    warning: Rgb,
    critical: Rgb,
}

fn colors(theme: TaskbarTheme) -> Colors {
    match theme {
        TaskbarTheme::Dark => Colors {
            foreground: Rgb::hex(0xFFFFFF),
            muted: Rgb::hex(0x8A8A8A),
            track: Rgb::hex(0x505A66),
            power: Rgb::hex(0x7CD2FF),
            charging: Rgb::hex(0x6CCB5F),
            warning: Rgb::hex(0xFFC83D),
            critical: Rgb::hex(0xFF5F5F),
        },
        TaskbarTheme::Light => Colors {
            foreground: Rgb::hex(0x1A1A1A),
            muted: Rgb::hex(0x7A7A7A),
            track: Rgb::hex(0xC4C8CC),
            power: Rgb::hex(0x005FB8),
            charging: Rgb::hex(0x0F7B0F),
            warning: Rgb::hex(0x9D5D00),
            critical: Rgb::hex(0xC42B1C),
        },
    }
}

pub fn cpu_temperature_icon(reading: TemperatureReading, theme: TaskbarTheme) -> IconSpec {
    temperature_icon(reading, Symbol::Thermometer, CPU_LIMITS, theme)
}

pub fn gpu_temperature_icon(reading: TemperatureReading, theme: TaskbarTheme) -> IconSpec {
    temperature_icon(reading, Symbol::GraphicsCard, GPU_LIMITS, theme)
}

fn temperature_icon(
    reading: TemperatureReading,
    symbol: Symbol,
    limits: TemperatureLimits,
    theme: TaskbarTheme,
) -> IconSpec {
    let colors = colors(theme);
    match reading {
        TemperatureReading::Value(celsius) => {
            let color = if celsius >= limits.hot {
                colors.critical
            } else if celsius >= limits.warm {
                colors.warning
            } else {
                colors.foreground
            };
            reading_icon(symbol, format!("{:.0}", celsius.0), color)
        }
        TemperatureReading::NeedsElevation
        | TemperatureReading::Unavailable
        | TemperatureReading::Unsupported => placeholder(symbol, &colors),
    }
}

pub fn power_icon(power: Option<Watts>, theme: TaskbarTheme) -> IconSpec {
    let colors = colors(theme);
    match power {
        Some(watts) => reading_icon(Symbol::Lightning, format!("{:.0}", watts.0), colors.power),
        None => placeholder(Symbol::Lightning, &colors),
    }
}

/// The device symbol stays neutral; the ring shows the level and turns amber, then red, when
/// the battery runs low, and green while the device is on its charger.
pub fn battery_icon(
    level: BatteryLevel,
    kind: DeviceKind,
    charging: ChargingState,
    theme: TaskbarTheme,
) -> IconSpec {
    let colors = colors(theme);
    let fill = if charging != ChargingState::Discharging {
        colors.charging
    } else if level.percent() <= LOW_BATTERY_PERCENT {
        colors.critical
    } else if level.percent() <= MEDIUM_BATTERY_PERCENT {
        colors.warning
    } else {
        colors.foreground
    };
    IconSpec::Ring {
        symbol: device_symbol(kind),
        symbol_color: colors.foreground,
        fraction: f32::from(level.percent()) / 100.0,
        fill,
        track: colors.track,
    }
}

fn device_symbol(kind: DeviceKind) -> Symbol {
    match kind {
        DeviceKind::Headphones => Symbol::Headphones,
        DeviceKind::Mouse => Symbol::Mouse,
        DeviceKind::Keyboard => Symbol::Keyboard,
        DeviceKind::Gamepad => Symbol::Gamepad,
        DeviceKind::Other => Symbol::Bluetooth,
    }
}

fn reading_icon(symbol: Symbol, text: String, color: Rgb) -> IconSpec {
    IconSpec::Reading {
        symbol,
        text,
        color,
    }
}

fn placeholder(symbol: Symbol, colors: &Colors) -> IconSpec {
    reading_icon(symbol, PLACEHOLDER.to_owned(), colors.muted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery(percent: u8) -> BatteryLevel {
        BatteryLevel::new(percent).expect("valid test level")
    }

    fn number_of(spec: IconSpec) -> (String, Rgb) {
        match spec {
            IconSpec::Reading { text, color, .. } => (text, color),
            IconSpec::Ring { .. } => panic!("expected a reading icon, got {spec:?}"),
        }
    }

    #[test]
    fn temperature_shows_rounded_degrees_with_thermometer() {
        let theme = TaskbarTheme::Dark;
        let spec = cpu_temperature_icon(TemperatureReading::Value(Celsius(71.6)), theme);

        assert_eq!(
            spec,
            IconSpec::Reading {
                symbol: Symbol::Thermometer,
                text: "72".to_owned(),
                color: colors(theme).foreground,
            }
        );
    }

    #[test]
    fn hot_cpu_is_highlighted_as_critical() {
        let theme = TaskbarTheme::Dark;
        let spec = cpu_temperature_icon(TemperatureReading::Value(Celsius(95.0)), theme);

        assert_eq!(number_of(spec).1, colors(theme).critical);
    }

    #[test]
    fn gpu_temperature_has_its_own_symbol() {
        let theme = TaskbarTheme::Dark;
        let spec = gpu_temperature_icon(TemperatureReading::Value(Celsius(61.7)), theme);

        assert_eq!(
            spec,
            IconSpec::Reading {
                symbol: Symbol::GraphicsCard,
                text: "62".to_owned(),
                color: colors(theme).foreground,
            }
        );
    }

    #[test]
    fn gpu_turns_critical_at_a_lower_temperature_than_cpu() {
        let theme = TaskbarTheme::Dark;
        let reading = TemperatureReading::Value(Celsius(86.0));

        assert_eq!(
            number_of(gpu_temperature_icon(reading, theme)).1,
            colors(theme).critical
        );
        assert_eq!(
            number_of(cpu_temperature_icon(reading, theme)).1,
            colors(theme).warning
        );
    }

    #[test]
    fn missing_temperature_shows_muted_placeholder() {
        let theme = TaskbarTheme::Light;
        let spec = cpu_temperature_icon(TemperatureReading::NeedsElevation, theme);

        assert_eq!(
            number_of(spec),
            (PLACEHOLDER.to_owned(), colors(theme).muted)
        );
    }

    #[test]
    fn power_shows_whole_watts_with_lightning() {
        let theme = TaskbarTheme::Dark;
        let spec = power_icon(Some(Watts(19.26)), theme);

        assert_eq!(
            spec,
            IconSpec::Reading {
                symbol: Symbol::Lightning,
                text: "19".to_owned(),
                color: colors(theme).power,
            }
        );
    }

    #[test]
    fn battery_ring_shows_device_and_level() {
        let theme = TaskbarTheme::Dark;
        let spec = battery_icon(
            battery(95),
            DeviceKind::Mouse,
            ChargingState::Discharging,
            theme,
        );

        assert_eq!(
            spec,
            IconSpec::Ring {
                symbol: Symbol::Mouse,
                symbol_color: colors(theme).foreground,
                fraction: 0.95,
                fill: colors(theme).foreground,
                track: colors(theme).track,
            }
        );
    }

    #[test]
    fn unknown_device_shows_bluetooth_symbol() {
        let spec = battery_icon(
            battery(50),
            DeviceKind::Other,
            ChargingState::Discharging,
            TaskbarTheme::Dark,
        );

        assert!(matches!(
            spec,
            IconSpec::Ring {
                symbol: Symbol::Bluetooth,
                ..
            }
        ));
    }

    #[test]
    fn ring_colour_follows_level() {
        let theme = TaskbarTheme::Dark;
        let cases = [
            (100, colors(theme).foreground),
            (41, colors(theme).foreground),
            (40, colors(theme).warning),
            (21, colors(theme).warning),
            (20, colors(theme).critical),
            (0, colors(theme).critical),
        ];
        for (percent, expected) in cases {
            let spec = battery_icon(
                battery(percent),
                DeviceKind::Keyboard,
                ChargingState::Discharging,
                theme,
            );
            let IconSpec::Ring { fill, .. } = spec else {
                panic!("expected a ring icon");
            };
            assert_eq!(fill, expected, "{percent}%");
        }
    }

    fn ring_fill(spec: IconSpec) -> Rgb {
        let IconSpec::Ring { fill, .. } = spec else {
            panic!("expected a ring icon, got {spec:?}");
        };
        fill
    }

    #[test]
    fn charging_ring_is_green_even_when_low() {
        let theme = TaskbarTheme::Dark;
        let spec = battery_icon(
            battery(10),
            DeviceKind::Keyboard,
            ChargingState::Charging,
            theme,
        );

        assert_eq!(ring_fill(spec), colors(theme).charging);
    }

    #[test]
    fn fully_charged_device_on_charger_stays_green() {
        let theme = TaskbarTheme::Light;
        let spec = battery_icon(battery(100), DeviceKind::Mouse, ChargingState::Full, theme);

        assert_eq!(ring_fill(spec), colors(theme).charging);
    }
}
