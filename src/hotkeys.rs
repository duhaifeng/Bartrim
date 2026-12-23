use std::ffi::c_void;
use std::sync::Mutex;

type HotkeyCallback = fn(u32);

static CALLBACK: Mutex<Option<HotkeyCallback>> = Mutex::new(None);

#[repr(C)]
struct EventTypeSpec {
    event_class: u32,
    event_kind: u32,
}

#[repr(C)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn RegisterEventHotKey(
        hot_key_code: u32,
        hot_key_modifiers: u32,
        hot_key_id: EventHotKeyID,
        target: *mut c_void,
        options: u32,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32,
        num_types: u32,
        list: *const EventTypeSpec,
        user_data: *mut c_void,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        desired_type: u32,
        actual_type: *mut u32,
        size: u32,
        actual_size: *mut u32,
        data: *mut c_void,
    ) -> i32;
}

const CMD_KEY: u32 = 256;
const OPTION_KEY: u32 = 2048;
const K_EVENT_CLASS_KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const K_EVENT_HOT_KEY_PRESSED: u32 = 5;
const K_EVENT_PARAM_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
const TYPE_EVENT_HOT_KEY_ID: u32 = u32::from_be_bytes(*b"hkid");

pub const HOTKEY_TOGGLE: u32 = 1;
pub const HOTKEY_SEARCH: u32 = 2;
pub const HOTKEY_ALWAYS_HIDDEN: u32 = 3;

pub fn install(callback: HotkeyCallback) {
    *CALLBACK.lock().unwrap() = Some(callback);
    unsafe {
        let spec = EventTypeSpec {
            event_class: K_EVENT_CLASS_KEYBOARD,
            event_kind: K_EVENT_HOT_KEY_PRESSED,
        };
        let mut handler_ref = std::ptr::null_mut();
        InstallEventHandler(
            GetApplicationEventTarget(),
            handle_hotkey,
            1,
            &spec,
            std::ptr::null_mut(),
            &mut handler_ref,
        );
        register(11, HOTKEY_TOGGLE); // B
        register(3, HOTKEY_SEARCH); // F
        register(0, HOTKEY_ALWAYS_HIDDEN); // A
    }
}

unsafe fn register(key_code: u32, id: u32) {
    let mut hotkey_ref = std::ptr::null_mut();
    let hotkey_id = EventHotKeyID {
        signature: u32::from_be_bytes(*b"btrm"),
        id,
    };
    unsafe {
        RegisterEventHotKey(
            key_code,
            CMD_KEY | OPTION_KEY,
            hotkey_id,
            GetApplicationEventTarget(),
            0,
            &mut hotkey_ref,
        );
    }
}

unsafe extern "C" fn handle_hotkey(
    _next: *mut c_void,
    event: *mut c_void,
    _user_data: *mut c_void,
) -> i32 {
    let mut hotkey_id = EventHotKeyID {
        signature: 0,
        id: 0,
    };
    let status = unsafe {
        GetEventParameter(
            event,
            K_EVENT_PARAM_DIRECT_OBJECT,
            TYPE_EVENT_HOT_KEY_ID,
            std::ptr::null_mut(),
            std::mem::size_of::<EventHotKeyID>() as u32,
            std::ptr::null_mut(),
            &mut hotkey_id as *mut _ as *mut c_void,
        )
    };
    if status == 0 {
        if let Some(callback) = *CALLBACK.lock().unwrap() {
            callback(hotkey_id.id);
        }
    }
    0
}
