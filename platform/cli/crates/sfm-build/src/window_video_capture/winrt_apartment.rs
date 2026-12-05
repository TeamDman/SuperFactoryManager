use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::WinRT::RO_INIT_MULTITHREADED;
use windows::Win32::System::WinRT::RoInitialize;
use windows::Win32::System::WinRT::RoUninitialize;

#[derive(Debug)]
pub(crate) struct WinrtApartment {
    initialized: bool,
}

impl WinrtApartment {
    pub(crate) fn initialize() -> eyre::Result<Self> {
        // SAFETY: RoInitialize is called with the documented multithreaded model;
        // a matching RoUninitialize is owned below only after successful initialization.
        let result = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        match result {
            Ok(()) => Ok(Self { initialized: true }),
            Err(error) if error.code() == RPC_E_CHANGED_MODE => Ok(Self { initialized: false }),
            Err(error) => Err(error.into()),
        }
    }
}

impl Drop for WinrtApartment {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: this balances the successful RoInitialize represented by self.
            unsafe { RoUninitialize() };
        }
    }
}
