use core::ffi::c_void;
use windows::Win32::Foundation::HWND;

#[derive(Clone, Debug)]
pub(crate) struct DiscoveredWindow {
    pub(crate) title: String,
    pub(crate) pid: u32,
    pub(crate) hwnd: isize,
    pub(crate) client_width: u32,
    pub(crate) client_height: u32,
}

impl DiscoveredWindow {
    pub(crate) fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut c_void)
    }

    pub(crate) fn client_area(&self) -> u64 {
        u64::from(self.client_width) * u64::from(self.client_height)
    }
}
