use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSRunningApplication;
use objc2_core_foundation::CFArray;
use objc2_core_graphics::{
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGNullWindowID, kCGWindowBounds,
    kCGWindowIsOnscreen, kCGWindowLayer, kCGWindowName, kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString};

const MAX_ITEM_HEIGHT: f64 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuBarSection {
    Visible,
    Hidden,
    AlwaysHidden,
}

impl MenuBarSection {
    pub fn title(self) -> &'static str {
        match self {
            Self::Visible => "常显",
            Self::Hidden => "隐藏",
            Self::AlwaysHidden => "始终隐藏",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuBarItem {
    pub id: u32,
    pub title: String,
    pub owner_name: String,
    pub owner_pid: i32,
    pub bundle_id: Option<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub section: MenuBarSection,
}

impl MenuBarItem {
    /// A readable name. macOS reports internal names such as "BentoBox" or "Item-0".
    pub fn display_name(&self) -> String {
        if let Some((name, _)) = self.system_item() {
            return name.to_string();
        }
        let title = self.title.rsplit('.').next().unwrap_or_default().trim();
        if title.is_empty() || title.starts_with("Item-") || title == self.owner_name {
            self.owner_name.clone()
        } else {
            format!("{} · {title}", self.owner_name)
        }
    }

    pub fn symbol(&self) -> Option<&'static str> {
        self.system_item().map(|(_, symbol)| symbol)
    }

    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        self.display_name().to_lowercase().contains(&query)
            || self.owner_name.to_lowercase().contains(&query)
            || self.title.to_lowercase().contains(&query)
    }

    fn system_item(&self) -> Option<(&'static str, &'static str)> {
        match self.bundle_id.as_deref()? {
            "com.apple.controlcenter" => Some(match self.title.as_str() {
                "WiFi" => ("Wi-Fi", "wifi"),
                "Battery" => ("电池", "battery.75percent"),
                "Clock" => ("时钟", "clock"),
                "Sound" => ("声音", "speaker.wave.2"),
                "Bluetooth" => ("蓝牙", "dot.radiowaves.right"),
                "BentoBox" => ("控制中心", "switch.2"),
                "FocusModes" => ("专注模式", "moon"),
                "ScreenMirroring" => ("屏幕镜像", "rectangle.on.rectangle"),
                "AccessibilityShortcuts" => ("辅助功能快捷键", "accessibility"),
                "AudioVideoModule" => ("麦克风与摄像头", "video"),
                "NowPlaying" => ("播放中", "play.circle"),
                "Display" => ("显示器", "sun.max"),
                _ => return None,
            }),
            "com.apple.TextInputMenuAgent" => Some(("输入法", "keyboard")),
            "com.apple.Spotlight" => Some(("聚焦搜索", "magnifyingglass")),
            _ => None,
        }
    }
}

pub fn scan_items(
    hidden_separator_x: Option<f64>,
    always_hidden_separator_x: Option<f64>,
) -> Vec<MenuBarItem> {
    let options = CGWindowListOption::OptionAll | CGWindowListOption::ExcludeDesktopElements;
    let Some(list) = CGWindowListCopyWindowInfo(options, kCGNullWindowID) else {
        return Vec::new();
    };

    let mut items = Vec::new();
    for dict in ns_window_dicts(&list) {
        let layer = dict_i64(&dict, unsafe { kCGWindowLayer }).unwrap_or(-1);
        if layer != 25 {
            continue;
        }
        let Some((x, y, width, height)) = dict_bounds(&dict) else {
            continue;
        };
        // Status items sit at the very top of the main display. Taller windows are
        // popovers, and other rows are copies for further displays.
        if width < 4.0 || !(4.0..=MAX_ITEM_HEIGHT).contains(&height) || y.abs() > 1.0 {
            continue;
        }
        // Collapsed items are pushed to negative x. Anything else off screen is inactive.
        let on_screen = dict_i64(&dict, unsafe { kCGWindowIsOnscreen }).unwrap_or(0) != 0;
        if !on_screen && x >= 0.0 {
            continue;
        }
        let owner_pid = dict_i64(&dict, unsafe { kCGWindowOwnerPID }).unwrap_or(0) as i32;
        let owner_name = dict_string(&dict, unsafe { kCGWindowOwnerName }).unwrap_or_default();
        let title = dict_string(&dict, unsafe { kCGWindowName }).unwrap_or_default();
        if owner_name == "Bartrim" || title.starts_with("Bartrim") {
            continue;
        }
        let bundle_id = NSRunningApplication::runningApplicationWithProcessIdentifier(owner_pid)
            .and_then(|app| app.bundleIdentifier())
            .map(|s| s.to_string());
        let section = classify(x + width / 2.0, hidden_separator_x, always_hidden_separator_x);
        items.push(MenuBarItem {
            id: dict_i64(&dict, unsafe { kCGWindowNumber }).unwrap_or(0) as u32,
            title,
            owner_name,
            owner_pid,
            bundle_id,
            x,
            y,
            width,
            height,
            section,
        });
    }
    items.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
    items
}

fn classify(
    mid_x: f64,
    hidden_separator_x: Option<f64>,
    always_hidden_separator_x: Option<f64>,
) -> MenuBarSection {
    if let Some(always_x) = always_hidden_separator_x {
        if mid_x < always_x {
            return MenuBarSection::AlwaysHidden;
        }
    }
    if let Some(hidden_x) = hidden_separator_x {
        if mid_x < hidden_x {
            return MenuBarSection::Hidden;
        }
    }
    MenuBarSection::Visible
}

fn ns_window_dicts(list: &CFArray) -> Vec<Retained<NSDictionary<NSString, AnyObject>>> {
    // CFArray is toll-free bridged with NSArray. Cast the CFArray object itself,
    // not the CFRetained wrapper.
    let array: &objc2_foundation::NSArray<NSDictionary<NSString, AnyObject>> =
        unsafe { &*(list as *const CFArray as *const _) };
    (0..array.count())
        .map(|i| array.objectAtIndex(i))
        .collect()
}

fn dict_i64(dict: &NSDictionary<NSString, AnyObject>, key: &objc2_core_foundation::CFString) -> Option<i64> {
    let key = cf_key(key);
    let value = dict.objectForKey(&key)?;
    let number = value.downcast::<NSNumber>().ok()?;
    Some(number.integerValue() as i64)
}

fn dict_string(
    dict: &NSDictionary<NSString, AnyObject>,
    key: &objc2_core_foundation::CFString,
) -> Option<String> {
    let key = cf_key(key);
    let value = dict.objectForKey(&key)?;
    let string = value.downcast::<NSString>().ok()?;
    Some(string.to_string())
}

fn dict_bounds(dict: &NSDictionary<NSString, AnyObject>) -> Option<(f64, f64, f64, f64)> {
    let key = cf_key(unsafe { kCGWindowBounds });
    let value = dict.objectForKey(&key)?;
    let bounds = value.downcast::<NSDictionary>().ok()?;
    let x = nested_f64(&bounds, "X")?;
    let y = nested_f64(&bounds, "Y")?;
    let width = nested_f64(&bounds, "Width")?;
    let height = nested_f64(&bounds, "Height")?;
    Some((x, y, width, height))
}

fn nested_f64(dict: &NSDictionary, key: &str) -> Option<f64> {
    let value = dict.objectForKey(&crate::prefs::ns(key))?;
    let number = value.downcast::<NSNumber>().ok()?;
    Some(number.doubleValue())
}

fn cf_key(key: &objc2_core_foundation::CFString) -> Retained<NSString> {
    unsafe { Retained::retain(key as *const _ as *mut NSString).unwrap() }
}

pub fn click_item(item: &MenuBarItem) {
    // CGWindow bounds and CGEvent share the same top-left origin.
    post_click(item.x + item.width / 2.0, item.y + item.height / 2.0);
}

fn post_click(x: f64, y: f64) {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventCreateMouseEvent(
            source: *const std::ffi::c_void,
            mouse_type: u32,
            point: CGPoint,
            button: u32,
        ) -> *mut std::ffi::c_void;
        fn CGEventPost(tap: u32, event: *mut std::ffi::c_void);
        fn CFRelease(cf: *mut std::ffi::c_void);
    }
    unsafe {
        let point = CGPoint { x, y };
        let down = CGEventCreateMouseEvent(std::ptr::null(), 1, point, 0); // kCGEventLeftMouseDown
        let up = CGEventCreateMouseEvent(std::ptr::null(), 2, point, 0); // kCGEventLeftMouseUp
        if !down.is_null() {
            CGEventPost(0, down); // kCGHIDEventTap
            CFRelease(down);
        }
        if !up.is_null() {
            CGEventPost(0, up);
            CFRelease(up);
        }
    }
}
