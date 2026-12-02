use anyhow::{Context, Result, bail};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetPreparsedData, HidP_GetCaps,
    PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::core::HSTRING;

use super::{OverlappedTransfer, OwnedHandle, debug_log};

/// A HID top-level collection opened for asynchronous report exchange. One read is kept
/// outstanding so incoming reports signal [`Self::read_event`].
pub struct HidDevice {
    // `Drop` cancels both transfers while the handle is still open; only then do the fields drop.
    read: Box<OverlappedTransfer>,
    write: Box<OverlappedTransfer>,
    handle: OwnedHandle,
}

impl HidDevice {
    /// Opens the collection if its usage page is `usage_page` and its input and output reports
    /// are `report_length` bytes; `None` for any other collection.
    pub fn open(path: &str, usage_page: u16, report_length: usize) -> Result<Option<Self>> {
        let path = HSTRING::from(path);
        // No access rights are needed to read the capabilities, and asking for none also works
        // on collections the system holds exclusively (keyboards, mice).
        let probe = open_file(&path, 0, FILE_FLAGS_AND_ATTRIBUTES(0))?;
        let caps = capabilities(probe.get())?;
        if caps.UsagePage != usage_page
            || usize::from(caps.InputReportByteLength) != report_length
            || usize::from(caps.OutputReportByteLength) != report_length
        {
            return Ok(None);
        }
        drop(probe);
        let handle = open_file(
            &path,
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_FLAG_OVERLAPPED,
        )?;
        let mut device = Self {
            read: OverlappedTransfer::new(report_length)?,
            write: OverlappedTransfer::new(report_length)?,
            handle,
        };
        device.read.start_read(device.handle.get())?;
        Ok(Some(device))
    }

    pub fn read_event(&self) -> HANDLE {
        self.read.event()
    }

    /// The next input report if one has arrived; starts the following read right away.
    pub fn take_report(&mut self) -> Result<Option<Vec<u8>>> {
        let handle = self.handle.get();
        let Some(report) = self.read.poll(handle)?.map(<[u8]>::to_vec) else {
            return Ok(None);
        };
        self.read.start_read(handle)?;
        Ok(Some(report))
    }

    /// Sends an output report. Returns `false` without sending when the previous report is
    /// still on its way; the caller simply tries again later.
    pub fn send(&mut self, report: &[u8]) -> Result<bool> {
        let handle = self.handle.get();
        if self.write.is_pending() && self.write.poll(handle)?.is_none() {
            return Ok(false);
        }
        self.write.start_write(handle, report)?;
        Ok(true)
    }
}

impl Drop for HidDevice {
    fn drop(&mut self) {
        let handle = self.handle.get();
        self.read.cancel(handle);
        self.write.cancel(handle);
    }
}

fn open_file(path: &HSTRING, access: u32, flags: FILE_FLAGS_AND_ATTRIBUTES) -> Result<OwnedHandle> {
    let handle = unsafe {
        CreateFileW(
            path,
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            flags,
            None,
        )
    }
    .with_context(|| format!("cannot open HID collection {path}"))?;
    Ok(OwnedHandle::new(handle))
}

fn capabilities(handle: HANDLE) -> Result<HIDP_CAPS> {
    let mut data = PHIDP_PREPARSED_DATA::default();
    if !unsafe { HidD_GetPreparsedData(handle, &mut data) } {
        bail!("HidD_GetPreparsedData failed");
    }
    let mut caps = HIDP_CAPS::default();
    let status = unsafe { HidP_GetCaps(data, &mut caps) };
    if !unsafe { HidD_FreePreparsedData(data) } {
        debug_log("HidD_FreePreparsedData failed");
    }
    if status != HIDP_STATUS_SUCCESS {
        bail!("HidP_GetCaps failed with status {:#x}", status.0);
    }
    Ok(caps)
}
