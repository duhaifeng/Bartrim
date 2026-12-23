use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSButton, NSScreen, NSTextField,
    NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use crate::prefs::ns;
use crate::scanner::{MenuBarItem, MenuBarSection};

pub fn make_window(
    mtm: MainThreadMarker,
    title: &str,
    width: f64,
    height: f64,
) -> Retained<NSWindow> {
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, height)),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&ns(title));
    window.center();
    window
}

pub fn fill_hidden_bar(
    mtm: MainThreadMarker,
    window: &NSWindow,
    items: &[MenuBarItem],
    target: &AnyObject,
) {
    let Some(view) = window.contentView() else {
        return;
    };
    clear_subviews(&view);
    let hidden: Vec<_> = items
        .iter()
        .filter(|item| item.section != MenuBarSection::Visible)
        .collect();
    if hidden.is_empty() {
        add_label(mtm, &view, "没有隐藏图标", 12.0, 10.0, 200.0, 22.0);
        return;
    }
    let mut x = 12.0;
    for item in hidden {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &ns(&item.owner_name),
                Some(target),
                Some(sel!(activateHiddenBarItem:)),
                mtm,
            )
        };
        button.setTag(item.id as isize);
        button.setFrame(NSRect::new(NSPoint::new(x, 8.0), NSSize::new(88.0, 24.0)));
        view.addSubview(&button);
        x += 94.0;
    }
}

pub fn place_hidden_bar(mtm: MainThreadMarker, window: &NSWindow) {
    let mouse = objc2_app_kit::NSEvent::mouseLocation();
    let screen = crate::geometry::screen_for_point(mtm, mouse)
        .or_else(|| NSScreen::mainScreen(mtm));
    let Some(screen) = screen else {
        return;
    };
    let frame = screen.frame();
    let visible = screen.visibleFrame();
    let width = 520.0;
    let height = 40.0;
    let x = frame.origin.x + (frame.size.width - width) / 2.0;
    let y = visible.origin.y + visible.size.height - height - 8.0;
    window.setFrame_display(NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)), true);
}

fn add_label(
    mtm: MainThreadMarker,
    view: &NSView,
    text: &str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) {
    let label = NSTextField::labelWithString(&ns(text), mtm);
    label.setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)));
    view.addSubview(&label);
}

fn clear_subviews(view: &NSView) {
    let subviews = view.subviews();
    for i in (0..subviews.count()).rev() {
        subviews.objectAtIndex(i).removeFromSuperview();
    }
}
