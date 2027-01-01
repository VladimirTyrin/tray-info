use super::{Celsius, TemperatureReading};
use crate::win::{GraphicsAdapter, debug_log};

/// Readings outside this range (tenths of a degree) are not temperatures: adapters without a
/// sensor report 0.
const PLAUSIBLE_DECICELSIUS: std::ops::RangeInclusive<u32> = 1..=1500;

/// Temperature of the hottest GPU, from the Windows display stack; any vendor, no admin rights.
#[derive(Default)]
pub struct GpuTemperatureSensor {
    /// Some GPU has reported a temperature since the start, so a missing value is a pause
    /// (GPU powered down, driver restarting) and not a machine without the sensor.
    detected: bool,
}

impl GpuTemperatureSensor {
    /// Opens the adapters anew each time. It is cheap, needs no recovery when a driver restarts
    /// or a GPU comes and goes, and keeps no handle to a GPU that wants to power down.
    pub fn read(&mut self) -> TemperatureReading {
        let adapters = GraphicsAdapter::open_all().unwrap_or_else(|error| {
            debug_log(&format!("GPU temperature read failed: {error:#}"));
            Vec::new()
        });
        self.interpret(
            adapters
                .iter()
                .filter_map(GraphicsAdapter::temperature_decicelsius),
        )
    }

    fn interpret(&mut self, decicelsius: impl Iterator<Item = u32>) -> TemperatureReading {
        let hottest = decicelsius
            .filter(|value| PLAUSIBLE_DECICELSIUS.contains(value))
            .max();
        match hottest {
            Some(value) => {
                self.detected = true;
                TemperatureReading::Value(Celsius(f64::from(value) / 10.0))
            }
            None if self.detected => TemperatureReading::Unavailable,
            None => TemperatureReading::Unsupported,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_hottest_gpu_and_skips_adapters_without_sensor() {
        let mut sensor = GpuTemperatureSensor::default();

        assert_eq!(
            sensor.interpret([0, 617, 480].into_iter()),
            TemperatureReading::Value(Celsius(61.7))
        );
    }

    #[test]
    fn machine_without_gpu_sensor_is_unsupported() {
        let mut sensor = GpuTemperatureSensor::default();

        assert_eq!(
            sensor.interpret([0, 0].into_iter()),
            TemperatureReading::Unsupported
        );
    }

    #[test]
    fn gpu_that_stops_reporting_is_unavailable_until_it_returns() {
        let mut sensor = GpuTemperatureSensor::default();
        sensor.interpret([550].into_iter());

        assert_eq!(
            sensor.interpret([0].into_iter()),
            TemperatureReading::Unavailable
        );
        assert_eq!(
            sensor.interpret([560].into_iter()),
            TemperatureReading::Value(Celsius(56.0))
        );
    }
}
