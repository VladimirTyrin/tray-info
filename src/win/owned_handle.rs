use windows::Win32::Foundation::{CloseHandle, HANDLE};

use super::debug_log;

/// A kernel handle closed when dropped.
#[derive(Debug)]
pub struct OwnedHandle(HANDLE);

impl OwnedHandle {
    pub fn new(handle: HANDLE) -> Self {
        Self(handle)
    }

    pub fn get(&self) -> HANDLE {
        self.0
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if let Err(error) = unsafe { CloseHandle(self.0) } {
            debug_log(&format!("CloseHandle failed: {error}"));
        }
    }
}
