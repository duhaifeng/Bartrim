use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen, NSStatusBar};
use objc2_foundation::{NSPoint, NSRect};

pub fn widest_screen_width(mtm: MainThreadMarker) -> f64 {
    let screens = NSScreen::screens(mtm);
    let mut widest: f64 = 1728.0;
    for i in 0..screens.count() {
        let screen = screens.objectAtIndex(i);
        widest = widest.max(screen.frame().size.width);
    }
    widest
}

pub fn collapsed_length(mtm: MainThreadMarker) -> f64 {
    (widest_screen_width(mtm) * 2.0).clamp(500.0, 10_000.0)
}

pub fn mouse_in_menu_bar(mtm: MainThreadMarker) -> bool {
    let point = NSEvent::mouseLocation();
    screen_for_point(mtm, point)
        .map(|screen| menu_bar_rect(&screen).contains(point))
        .unwrap_or(false)
}

pub fn screen_for_point(mtm: MainThreadMarker, point: NSPoint) -> Option<objc2::rc::Retained<NSScreen>> {
    let screens = NSScreen::screens(mtm);
    for i in 0..screens.count() {
        let screen = screens.objectAtIndex(i);
        if screen.frame().contains(point) {
            return Some(screen);
        }
    }
    NSScreen::mainScreen(mtm)
}

pub fn menu_bar_rect(screen: &NSScreen) -> NSRect {
    let frame = screen.frame();
    let visible = screen.visibleFrame();
    let thickness = NSStatusBar::systemStatusBar().thickness().max(frame.size.height - visible.size.height - (visible.origin.y - frame.origin.y));
    NSRect::new(
        NSPoint::new(frame.origin.x, frame.origin.y + frame.size.height - thickness),
        objc2_foundation::NSSize::new(frame.size.width, thickness + 2.0),
    )
}

pub fn screen_has_notch(screen: &NSScreen) -> bool {
    screen.safeAreaInsets().top > 0.0 || screen.auxiliaryTopLeftArea().size.width > 0.0
}

pub fn any_screen_has_notch(mtm: MainThreadMarker) -> bool {
    let screens = NSScreen::screens(mtm);
    (0..screens.count()).any(|i| screen_has_notch(&screens.objectAtIndex(i)))
}

trait ContainsPoint {
    fn contains(&self, point: NSPoint) -> bool;
}

impl ContainsPoint for NSRect {
    fn contains(&self, point: NSPoint) -> bool {
        point.x >= self.origin.x
            && point.x <= self.origin.x + self.size.width
            && point.y >= self.origin.y
            && point.y <= self.origin.y + self.size.height
    }
}
