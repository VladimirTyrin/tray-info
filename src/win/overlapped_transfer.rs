use anyhow::{Context, Result};
use windows::Win32::Foundation::{
    ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, ERROR_OPERATION_ABORTED, HANDLE,
};
use windows::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, ResetEvent};
use windows::core::PCWSTR;

use super::{OwnedHandle, debug_log};

/// One asynchronous read or write on a file opened with `FILE_FLAG_OVERLAPPED`, signalling an
/// event on completion so the UI thread can wait for it next to window messages.
///
/// The kernel keeps pointers to `overlapped` and `buffer` while a transfer is pending, so the
/// value lives in a `Box` and must be cancelled (see [`Self::cancel`]) before it is dropped.
pub struct OverlappedTransfer {
    overlapped: OVERLAPPED,
    event: OwnedHandle,
    buffer: Vec<u8>,
    pending: bool,
}

impl OverlappedTransfer {
    pub fn new(length: usize) -> Result<Box<Self>> {
        // Manual reset: the event stays signalled until the next transfer starts, so a
        // completion is never lost between the wait and the poll.
        let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
            .context("CreateEventW failed")?;
        let mut transfer = Box::new(Self {
            overlapped: OVERLAPPED::default(),
            event: OwnedHandle::new(event),
            buffer: vec![0; length],
            pending: false,
        });
        transfer.overlapped.hEvent = transfer.event.get();
        Ok(transfer)
    }

    pub fn event(&self) -> HANDLE {
        self.event.get()
    }

    pub fn is_pending(&self) -> bool {
        self.pending
    }

    pub fn start_read(&mut self, file: HANDLE) -> Result<()> {
        self.prepare()?;
        let result = unsafe {
            ReadFile(
                file,
                Some(&mut self.buffer),
                None,
                Some(&mut self.overlapped),
            )
        };
        self.started(result).context("ReadFile failed")
    }

    pub fn start_write(&mut self, file: HANDLE, data: &[u8]) -> Result<()> {
        self.prepare()?;
        self.buffer.clear();
        self.buffer.extend_from_slice(data);
        let result =
            unsafe { WriteFile(file, Some(&self.buffer), None, Some(&mut self.overlapped)) };
        self.started(result).context("WriteFile failed")
    }

    /// The transferred bytes once the transfer has completed; `None` while it is in progress
    /// or when none was started.
    pub fn poll(&mut self, file: HANDLE) -> Result<Option<&[u8]>> {
        if !self.pending {
            return Ok(None);
        }
        let mut transferred = 0u32;
        match unsafe { GetOverlappedResult(file, &self.overlapped, &mut transferred, false) } {
            Ok(()) => {
                self.pending = false;
                Ok(Some(&self.buffer[..transferred as usize]))
            }
            Err(error) if error.code() == ERROR_IO_INCOMPLETE.to_hresult() => Ok(None),
            Err(error) => {
                self.pending = false;
                Err(error).context("overlapped transfer failed")
            }
        }
    }

    /// Cancels a pending transfer and waits until the kernel has let go of the buffers.
    pub fn cancel(&mut self, file: HANDLE) {
        if !self.pending {
            return;
        }
        if let Err(error) = unsafe { CancelIoEx(file, Some(&self.overlapped)) } {
            debug_log(&format!("CancelIoEx failed: {error}"));
        }
        let mut transferred = 0u32;
        // Waiting is required even after a failed cancel: freeing the buffer while the kernel
        // may still write to it would corrupt memory.
        let result = unsafe { GetOverlappedResult(file, &self.overlapped, &mut transferred, true) };
        match result {
            Err(error) if error.code() != ERROR_OPERATION_ABORTED.to_hresult() => {
                debug_log(&format!("cancelled transfer failed: {error}"));
            }
            // Completed before the cancel took effect, or aborted as asked.
            _ => {}
        }
        self.pending = false;
    }

    fn prepare(&mut self) -> Result<()> {
        debug_assert!(!self.pending, "transfer started while another is pending");
        unsafe { ResetEvent(self.event.get()) }.context("ResetEvent failed")
    }

    fn started(&mut self, result: windows::core::Result<()>) -> Result<()> {
        match result {
            // Completed at once: the event is set too, so `poll` picks the result up.
            Ok(()) => {
                self.pending = true;
                Ok(())
            }
            Err(error) if error.code() == ERROR_IO_PENDING.to_hresult() => {
                self.pending = true;
                Ok(())
            }
            Err(error) => Err(error.into()),
        }
    }
}
