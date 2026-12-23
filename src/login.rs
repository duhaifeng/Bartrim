use objc2::msg_send;
use objc2::runtime::{AnyClass, AnyObject};

pub fn set_enabled(enabled: bool) {
    unsafe {
        let Some(cls) = AnyClass::get(c"SMAppService") else {
            return;
        };
        let service: *mut AnyObject = msg_send![cls, mainAppService];
        if service.is_null() {
            return;
        }
        let mut error: *mut AnyObject = std::ptr::null_mut();
        if enabled {
            let _: bool = msg_send![service, registerAndReturnError: &mut error];
        } else {
            let _: bool = msg_send![service, unregisterAndReturnError: &mut error];
        }
    }
}
