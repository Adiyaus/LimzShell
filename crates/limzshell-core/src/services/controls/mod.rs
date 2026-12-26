pub mod audio;
pub mod connectivity;
pub mod power;

pub use audio::*;
pub use connectivity::*;
pub use power::*;

use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

pub fn clamp_percent(value: u8) -> u8 {
    value.min(100)
}

pub(crate) struct ComMtaGuard {
    should_uninit: bool,
}

impl Drop for ComMtaGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

pub(crate) fn enter_com_mta() -> ComMtaGuard {
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    ComMtaGuard {
        should_uninit: hr.is_ok(),
    }
}
