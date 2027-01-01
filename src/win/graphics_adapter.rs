use anyhow::{Context, Result};
use windows::Wdk::Graphics::Direct3D::{
    D3DKMT_ADAPTER_PERFDATA, D3DKMT_ADAPTERINFO, D3DKMT_CLOSEADAPTER, D3DKMT_ENUMADAPTERS2,
    D3DKMT_QUERYADAPTERINFO, D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo,
    KMTQAITYPE_ADAPTERPERFDATA,
};

use super::debug_log;

/// A graphics adapter opened through the kernel-mode thunks of the Windows display stack, the
/// interface Task Manager takes its GPU readings from.
pub struct GraphicsAdapter {
    handle: u32,
}

impl GraphicsAdapter {
    /// Opens every adapter of the machine, software and virtual ones included.
    pub fn open_all() -> Result<Vec<Self>> {
        let mut request = D3DKMT_ENUMADAPTERS2::default();
        unsafe { D3DKMTEnumAdapters2(&mut request) }
            .ok()
            .context("cannot count graphics adapters")?;
        let mut adapters = vec![D3DKMT_ADAPTERINFO::default(); request.NumAdapters as usize];
        request.pAdapters = adapters.as_mut_ptr();
        unsafe { D3DKMTEnumAdapters2(&mut request) }
            .ok()
            .context("cannot enumerate graphics adapters")?;
        // The first call returns an upper bound, the second one the number actually opened.
        adapters.truncate(request.NumAdapters as usize);
        Ok(adapters
            .iter()
            .map(|adapter| Self {
                handle: adapter.hAdapter,
            })
            .collect())
    }

    /// Temperature in tenths of a degree Celsius as the driver reports it; drivers without a
    /// sensor report 0. `None` when the adapter has no performance data at all, which is normal
    /// for software adapters.
    pub fn temperature_decicelsius(&self) -> Option<u32> {
        let mut data = D3DKMT_ADAPTER_PERFDATA::default();
        let mut query = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.handle,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: (&raw mut data).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
        };
        unsafe { D3DKMTQueryAdapterInfo(&mut query) }
            .is_ok()
            .then_some(data.Temperature)
    }
}

impl Drop for GraphicsAdapter {
    fn drop(&mut self) {
        let request = D3DKMT_CLOSEADAPTER {
            hAdapter: self.handle,
        };
        if let Err(error) = unsafe { D3DKMTCloseAdapter(&request) }.ok() {
            debug_log(&format!("D3DKMTCloseAdapter failed: {error}"));
        }
    }
}
