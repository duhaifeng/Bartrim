//! The layout and search windows, which both list menu bar items.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, msg_send, sel};
use objc2_app_kit::{
    NSButton, NSColor, NSRunningApplication, NSScrollView, NSSearchField, NSTextAlignment, NSWindow,
};
use objc2_foundation::{NSPoint, NSSize};

use crate::page::{CARD_WIDTH, FlippedView, MARGIN, PADDING, Page, Style, WIDTH, rect};
use crate::prefs::ns;
use crate::scanner::{MenuBarItem, MenuBarSection};

pub const LAYOUT_HEIGHT: f64 = 600.0;
pub const SEARCH_HEIGHT: f64 = 480.0;

const ROW: f64 = 40.0;

pub struct SearchView {
    pub field: Retained<NSSearchField>,
    pub results: Retained<NSScrollView>,
}

// MARK: Layout

pub fn build_layout(
    mtm: MainThreadMarker,
    window: &NSWindow,
    target: &AnyObject,
) -> Retained<NSScrollView> {
    let root = FlippedView::new(mtm, LAYOUT_HEIGHT);
    let mut page = Page {
        mtm,
        view: &root,
        target,
        y: 22.0,
    };
    page.heading(
        "每个图标在哪个区",
        "按住 ⌘ 在菜单栏上拖动图标，就能换到别的区，这里会自动更新。",
    );
    let scroll = scroll_view(mtm, page.y, LAYOUT_HEIGHT);
    root.addSubview(&scroll);
    window.setContentView(Some(&root));
    scroll
}

pub fn fill_layout(
    mtm: MainThreadMarker,
    scroll: &NSScrollView,
    items: &[MenuBarItem],
    always_hidden: bool,
    target: &AnyObject,
) {
    let position = scroll.contentView().bounds().origin;
    let content = FlippedView::new(mtm, LAYOUT_HEIGHT);
    let mut page = Page {
        mtm,
        view: &content,
        target,
        y: 4.0,
    };
    for section in [
        MenuBarSection::Hidden,
        MenuBarSection::AlwaysHidden,
        MenuBarSection::Visible,
    ] {
        if section == MenuBarSection::AlwaysHidden && !always_hidden {
            continue;
        }
        let members: Vec<_> = items.iter().filter(|item| item.section == section).collect();
        page.filled_box(rect(MARGIN + 2.0, page.y + 4.0, 8.0, 8.0), 4.0, &section_color(section));
        let title = format!("{}（{}）", section.title(), members.len());
        page.y += page.text(&title, MARGIN + 16.0, page.y, 300.0, Style::Section) + 8.0;

        let rows = members.len().max(1);
        page.card(page.y, rows as f64 * ROW);
        if members.is_empty() {
            let hint = match section {
                MenuBarSection::Hidden => "还没有图标。按住 ⌘ 把图标拖到 │ 的左边。",
                MenuBarSection::AlwaysHidden => "还没有图标。按住 ⌘ 把图标拖到 ┊ 的左边。",
                MenuBarSection::Visible => "没有找到图标。",
            };
            page.text(hint, MARGIN + PADDING, page.y + 12.0, CARD_WIDTH - 32.0, Style::Detail);
        }
        for (index, item) in members.iter().enumerate() {
            item_row(&page, item, page.y + index as f64 * ROW, index > 0);
        }
        page.y += rows as f64 * ROW + 20.0;
    }
    set_document(scroll, &content, page.y);
    content.scrollPoint(position);
}

// MARK: Search

pub fn build_search(mtm: MainThreadMarker, window: &NSWindow, target: &AnyObject) -> SearchView {
    let root = FlippedView::new(mtm, SEARCH_HEIGHT);
    let field = NSSearchField::initWithFrame(
        NSSearchField::alloc(mtm),
        rect(MARGIN, 20.0, CARD_WIDTH, 30.0),
    );
    field.setPlaceholderString(Some(&ns("输入应用或图标名称，按回车点击第一个")));
    field.setSendsSearchStringImmediately(true);
    unsafe {
        field.setTarget(Some(target));
        field.setAction(Some(sel!(searchChanged:)));
        let _: () = msg_send![&*field, setDelegate: target];
    }
    root.addSubview(&field);
    let results = scroll_view(mtm, 64.0, SEARCH_HEIGHT);
    root.addSubview(&results);
    window.setContentView(Some(&root));
    SearchView { field, results }
}

pub fn fill_results(
    mtm: MainThreadMarker,
    scroll: &NSScrollView,
    items: &[MenuBarItem],
    query: &str,
    target: &AnyObject,
) {
    let content = FlippedView::new(mtm, SEARCH_HEIGHT);
    let mut page = Page {
        mtm,
        view: &content,
        target,
        y: 4.0,
    };
    let found: Vec<_> = items.iter().filter(|item| item.matches(query)).collect();
    let rows = found.len().max(1);
    page.card(page.y, rows as f64 * ROW);
    if found.is_empty() {
        page.text("没有匹配的图标", MARGIN + PADDING, page.y + 12.0, 400.0, Style::Detail);
    }
    for (index, item) in found.iter().enumerate() {
        let y = page.y + index as f64 * ROW;
        item_row(&page, item, y, index > 0);

        let badge = page.label(item.section.title(), Style::Detail);
        badge.setTextColor(Some(&section_color(item.section)));
        badge.setAlignment(NSTextAlignment::Right);
        badge.setFrame(rect(WIDTH - MARGIN - PADDING - 100.0, y + 12.0, 100.0, 16.0));
        content.addSubview(&badge);

        // An invisible button over the row makes all of it clickable.
        let title = format!("{}，{}", item.display_name(), item.section.title());
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &ns(&title),
                Some(target),
                Some(sel!(activateItem:)),
                mtm,
            )
        };
        button.setTransparent(true);
        button.setTag(item.id as isize);
        button.setFrame(rect(MARGIN, y, CARD_WIDTH, ROW));
        content.addSubview(&button);
    }
    page.y += rows as f64 * ROW + 20.0;
    set_document(scroll, &content, page.y);
    content.scrollPoint(NSPoint::new(0.0, 0.0));
}

// MARK: Shared

fn item_row(page: &Page, item: &MenuBarItem, y: f64, divided: bool) {
    if divided {
        page.divider(y);
    }
    let x = MARGIN + PADDING;
    if let Some(symbol) = item.symbol() {
        page.symbol(symbol, x, y + 10.0, 20.0, &NSColor::labelColor());
    } else if let Some(icon) =
        NSRunningApplication::runningApplicationWithProcessIdentifier(item.owner_pid)
            .and_then(|app| app.icon())
    {
        page.image(&icon, x, y + 10.0, 20.0);
    }
    page.text(&item.display_name(), x + 32.0, y + 12.0, CARD_WIDTH - 180.0, Style::Body);
}

/// The same colors as the diagram in the usage guide.
fn section_color(section: MenuBarSection) -> Retained<NSColor> {
    match section {
        MenuBarSection::Visible => NSColor::systemGreenColor(),
        MenuBarSection::Hidden => NSColor::systemOrangeColor(),
        MenuBarSection::AlwaysHidden => NSColor::systemGrayColor(),
    }
}

fn scroll_view(mtm: MainThreadMarker, top: f64, bottom: f64) -> Retained<NSScrollView> {
    let scroll = NSScrollView::initWithFrame(
        NSScrollView::alloc(mtm),
        rect(0.0, top, WIDTH, bottom - top),
    );
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll
}

fn set_document(scroll: &NSScrollView, content: &FlippedView, height: f64) {
    content.setFrameSize(NSSize::new(WIDTH, height));
    scroll.setDocumentView(Some(content));
}
