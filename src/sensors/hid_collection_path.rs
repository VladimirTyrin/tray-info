use super::BluetoothAddress;

/// Bluetooth LE HID service (HID over GATT) that Windows exposes HID collections for.
const HID_OVER_GATT: &str = "{00001812-0000-1000-8000-00805f9b34fb}";
/// Logitech's Bluetooth vendor id as it appears in the hardware id.
const LOGITECH_VENDOR: &str = "_dev_vid&02046d_";

/// Address of the Logitech Bluetooth LE device a HID collection interface path belongs to, e.g.
/// `\\?\hid#{00001812-…}_dev_vid&02046d_pid&b378_rev&0015_d74905fbfab4&col05#…#{4d1e55b2-…}`.
pub fn logitech_ble_address(path: &str) -> Option<BluetoothAddress> {
    let hardware = path.split('#').nth(1)?.to_ascii_lowercase();
    if !hardware.starts_with(HID_OVER_GATT) || !hardware.contains(LOGITECH_VENDOR) {
        return None;
    }
    let device = hardware.split("&col").next()?;
    BluetoothAddress::parse_hex(device.rsplit('_').next()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_address_of_logitech_keyboard_collection() {
        let path = r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&02046d_PID&b378_REV&0015_d74905fbfab4&Col05#9&18113f84&0&0004#{4d1e55b2-f16f-11cf-88cb-001111000030}";

        assert_eq!(
            logitech_ble_address(path),
            BluetoothAddress::parse_hex("D74905FBFAB4")
        );
    }

    #[test]
    fn ignores_other_vendors_and_usb_devices() {
        let other_vendor = r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&02054c_PID&0ce6_REV&0100_88c9e8f57d2e&Col01#a&1&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let usb_receiver = r"\\?\HID#VID_046D&PID_C548&MI_02&Col01#a&1cd2d80a&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";

        assert_eq!(logitech_ble_address(other_vendor), None);
        assert_eq!(logitech_ble_address(usb_receiver), None);
    }
}
