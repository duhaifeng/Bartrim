use objc2_app_kit::NSWorkspace;
use objc2_application_services::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFString};
use objc2_foundation::NSURL;

pub fn has_accessibility() -> bool {
    unsafe { AXIsProcessTrusted() }
}

pub fn prompt_accessibility() {
    let key: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
    let yes: &CFBoolean = CFBoolean::new(true);
    let options = CFDictionary::<CFString, CFBoolean>::from_slices(&[key], &[yes]);
    unsafe {
        AXIsProcessTrustedWithOptions(Some(options.as_opaque()));
    }
}

pub fn open_accessibility_settings() {
    open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility");
}

fn open_url(url: &str) {
    if let Some(nsurl) = NSURL::URLWithString(&crate::prefs::ns(url)) {
        NSWorkspace::sharedWorkspace().openURL(&nsurl);
    }
}
