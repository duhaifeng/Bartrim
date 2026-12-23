use std::cell::RefCell;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSCellImagePosition,
    NSControl, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSImage, NSMenu, NSMenuItem,
    NSScreen, NSScrollView, NSSegmentedControl, NSStatusBar, NSStatusItem, NSSwitch, NSVariableStatusItemLength, NSWindow, NSWorkspace,
};
use objc2_foundation::{NSNotification, NSObject, NSObjectProtocol, NSString, NSTimer};

use crate::geometry;
use crate::items::{self, SearchView};
use crate::hotkeys::{self, HOTKEY_ALWAYS_HIDDEN, HOTKEY_SEARCH, HOTKEY_TOGGLE};
use crate::login;
use crate::permissions;
use crate::prefs::{Preferences, RehideStrategy, RuleAction, RuleTrigger, ns};
use crate::scanner::{self, MenuBarItem, MenuBarSection};
use crate::page;
use crate::settings::{self, SettingsContext};
use crate::ui;

const EXPANDED_LENGTH: f64 = 18.0;

thread_local! {
    static DELEGATE: RefCell<Option<Retained<AppDelegate>>> = const { RefCell::new(None) };
}

pub struct AppState {
    prefs: Preferences,
    toggle: Retained<NSStatusItem>,
    hidden_separator: Retained<NSStatusItem>,
    always_hidden_separator: Option<Retained<NSStatusItem>>,
    hidden_revealed: bool,
    always_hidden_revealed: bool,
    last_frontmost: Option<String>,
    /// Bundle id and name of the last frontmost app other than Bartrim.
    last_external_app: Option<(String, String)>,
    hover_armed: bool,
    monitors: Vec<Retained<AnyObject>>,
    settings_window: Option<Retained<NSWindow>>,
    settings_tab: isize,
    settings_accessibility: bool,
    layout_window: Option<Retained<NSWindow>>,
    layout_scroll: Option<Retained<NSScrollView>>,
    search_window: Option<Retained<NSWindow>>,
    search_view: Option<SearchView>,
    /// Window number of the menu bar item to click once it is back on screen.
    pending_click: Option<u32>,
    hidden_bar_window: Option<Retained<NSWindow>>,
    context_menu: Option<Retained<NSMenu>>,
    search_query: String,
    cached_items: Vec<MenuBarItem>,
    rehide_timer: Option<Retained<NSTimer>>,
    hover_timer: Option<Retained<NSTimer>>,
}

pub struct Ivars {
    state: RefCell<Option<AppState>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    pub struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            self.start();
        }
    }

    impl AppDelegate {
        #[unsafe(method(toggleClicked:))]
        fn toggle_clicked(&self, _sender: Option<&AnyObject>) {
            let option = NSApplication::sharedApplication(self.mtm())
                .currentEvent()
                .map(|event| event.modifierFlags().contains(NSEventModifierFlags::Option))
                .unwrap_or(false);
            let right = NSApplication::sharedApplication(self.mtm())
                .currentEvent()
                .map(|event| event.r#type() == NSEventType::RightMouseUp)
                .unwrap_or(false);
            if right {
                self.show_status_menu();
            } else if option {
                self.toggle_always_hidden();
            } else if self.with_prefs(|p| p.show_on_click) {
                self.toggle_hidden();
            }
        }

        #[unsafe(method(menuToggle:))]
        fn menu_toggle(&self, _sender: Option<&AnyObject>) {
            self.toggle_hidden();
        }

        #[unsafe(method(menuAlwaysHidden:))]
        fn menu_always_hidden(&self, _sender: Option<&AnyObject>) {
            self.toggle_always_hidden();
        }

        #[unsafe(method(openSettings:))]
        fn open_settings_action(&self, _sender: Option<&AnyObject>) {
            self.open_settings();
        }

        #[unsafe(method(openSearch:))]
        fn open_search_action(&self, _sender: Option<&AnyObject>) {
            self.open_search();
        }

        #[unsafe(method(openLayout:))]
        fn open_layout_action(&self, _sender: Option<&AnyObject>) {
            self.open_layout();
        }

        #[unsafe(method(quitApp:))]
        fn quit_app(&self, _sender: Option<&AnyObject>) {
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }

        #[unsafe(method(togglePref:))]
        fn toggle_pref(&self, sender: Option<&AnyObject>) {
            let Some(sender) = sender else { return };
            let Some(control) = sender.downcast_ref::<NSSwitch>() else { return };
            let on = control.state() == objc2_app_kit::NSControlStateValueOn;
            self.update_pref(control.tag(), on);
        }

        #[unsafe(method(selectSettingsTab:))]
        fn select_settings_tab(&self, sender: Option<&AnyObject>) {
            let Some(sender) = sender else { return };
            let Some(control) = sender.downcast_ref::<NSSegmentedControl>() else { return };
            let tab = control.selectedSegment();
            self.with_state_mut(|state| state.settings_tab = tab);
            self.refresh_settings_later();
        }

        #[unsafe(method(refreshSettings:))]
        fn refresh_settings_action(&self, _sender: Option<&AnyObject>) {
            self.refresh_settings();
        }

        #[unsafe(method(searchChanged:))]
        fn search_changed(&self, sender: Option<&AnyObject>) {
            let Some(sender) = sender else { return };
            let Some(field) = sender.downcast_ref::<NSControl>() else { return };
            let query = field.stringValue().to_string();
            self.with_state_mut(|state| state.search_query = query);
            self.refresh_search_results();
        }

        // Return in the search field clicks the first result. Going through the field
        // editor means Return still confirms input method text first.
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn search_command(&self, _control: &AnyObject, _editor: &AnyObject, command: Sel) -> bool {
            self.handle_search_command(command)
        }

        #[unsafe(method(clickPendingItem:))]
        fn click_pending_item(&self, _sender: Option<&AnyObject>) {
            // Positions changed while expanding, so look the item up again.
            self.refresh_items();
            let item = self.with_state_mut(|state| {
                let id = state.pending_click.take()?;
                state.cached_items.iter().find(|item| item.id == id && item.x >= 0.0).cloned()
            });
            if let Some(item) = item {
                scanner::click_item(&item);
            }
        }

        #[unsafe(method(activateItem:))]
        fn activate_item(&self, sender: Option<&AnyObject>) {
            let Some(sender) = sender else { return };
            let Some(control) = sender.downcast_ref::<NSControl>() else { return };
            self.activate_item_by_id(control.tag() as u32);
        }

        #[unsafe(method(activateHiddenBarItem:))]
        fn activate_hidden_bar_item(&self, sender: Option<&AnyObject>) {
            let Some(sender) = sender else { return };
            let Some(control) = sender.downcast_ref::<NSControl>() else { return };
            self.activate_item_by_id(control.tag() as u32);
        }

        #[unsafe(method(openAccessibility:))]
        fn open_accessibility(&self, _sender: Option<&AnyObject>) {
            permissions::prompt_accessibility();
            permissions::open_accessibility_settings();
        }

        #[unsafe(method(addFrontmostRule:))]
        fn add_frontmost_rule(&self, _sender: Option<&AnyObject>) {
            self.add_frontmost_app_rule();
        }

        #[unsafe(method(clearRules:))]
        fn clear_rules_action(&self, _sender: Option<&AnyObject>) {
            self.with_state_mut(|state| {
                state.prefs.rules.clear();
                state.prefs.save();
            });
            self.refresh_settings_later();
        }

        #[unsafe(method(rehideTimer:))]
        fn rehide_timer(&self, _timer: Option<&AnyObject>) {
            self.handle_rehide_timer();
        }

        #[unsafe(method(hoverTimer:))]
        fn hover_timer(&self, _timer: Option<&AnyObject>) {
            if geometry::mouse_in_menu_bar(self.mtm()) {
                self.reveal_hidden(false);
            }
            self.with_state_mut(|state| state.hover_armed = false);
        }

        #[unsafe(method(tick:))]
        fn tick(&self, _timer: Option<&AnyObject>) {
            self.on_tick();
        }
    }
);

impl AppDelegate {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            state: RefCell::new(None),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn start(&self) {
        let mtm = self.mtm();
        let prefs = Preferences::load();
        login::set_enabled(prefs.launch_at_login);

        let bar = NSStatusBar::systemStatusBar();
        // Create the toggle first so it sits to the right of the separators.
        let toggle = bar.statusItemWithLength(NSVariableStatusItemLength);
        let hidden = bar.statusItemWithLength(EXPANDED_LENGTH);
        let always = if prefs.always_hidden_enabled {
            Some(bar.statusItemWithLength(EXPANDED_LENGTH))
        } else {
            None
        };

        if let Some(item) = &always {
            item.setAutosaveName(Some(&ns("BartrimAlwaysHiddenSeparator")));
            if let Some(button) = item.button(mtm) {
                button.setTitle(&ns("┊"));
                button.setToolTip(Some(&ns("始终隐藏区：把几乎不用的图标拖到这条线左侧")));
            }
        }
        hidden.setAutosaveName(Some(&ns("BartrimHiddenSeparator")));
        if let Some(button) = hidden.button(mtm) {
            button.setTitle(&ns("│"));
            button.setToolTip(Some(&ns("隐藏区：把要收起的图标拖到这条线左侧")));
        }
        toggle.setAutosaveName(Some(&ns("BartrimToggle")));
        if let Some(button) = toggle.button(mtm) {
            unsafe {
                button.setTarget(Some(self));
                button.setAction(Some(sel!(toggleClicked:)));
            }
            button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
            button.setImagePosition(NSCellImagePosition::ImageOnly);
        }

        let start_collapsed = prefs.start_collapsed;
        *self.ivars().state.borrow_mut() = Some(AppState {
            prefs,
            toggle,
            hidden_separator: hidden,
            always_hidden_separator: always,
            hidden_revealed: !start_collapsed,
            always_hidden_revealed: false,
            last_frontmost: None,
            last_external_app: None,
            hover_armed: false,
            monitors: Vec::new(),
            settings_window: None,
            settings_tab: 0,
            settings_accessibility: false,
            layout_window: None,
            layout_scroll: None,
            search_window: None,
            search_view: None,
            pending_click: None,
            hidden_bar_window: None,
            context_menu: None,
            search_query: String::new(),
            cached_items: Vec::new(),
            rehide_timer: None,
            hover_timer: None,
        });

        DELEGATE.with(|slot| *slot.borrow_mut() = Some(self.retain()));
        self.apply_collapse_state();
        self.install_monitors();
        hotkeys::install(handle_hotkey);
        self.schedule_repeating(1.0, sel!(tick:));

        if !permissions::has_accessibility() {
            permissions::prompt_accessibility();
        }
        if !self.with_prefs(|p| p.did_onboard) {
            self.open_settings();
            self.with_state_mut(|state| {
                state.prefs.did_onboard = true;
                state.prefs.save();
            });
        }
    }

    fn with_state_mut<R>(&self, f: impl FnOnce(&mut AppState) -> R) -> R {
        let mut slot = self.ivars().state.borrow_mut();
        f(slot.as_mut().expect("app state"))
    }

    fn with_prefs<R>(&self, f: impl FnOnce(&Preferences) -> R) -> R {
        let slot = self.ivars().state.borrow();
        f(&slot.as_ref().expect("app state").prefs)
    }

    fn toggle_hidden(&self) {
        let revealed = self.with_state_mut(|state| {
            state.hidden_revealed = !state.hidden_revealed;
            state.hidden_revealed
        });
        self.apply_collapse_state();
        if revealed {
            self.arm_rehide();
            self.maybe_show_hidden_bar();
        } else {
            self.hide_hidden_bar();
        }
    }

    fn toggle_always_hidden(&self) {
        self.with_state_mut(|state| {
            state.always_hidden_revealed = !state.always_hidden_revealed;
            if state.always_hidden_revealed {
                state.hidden_revealed = true;
            }
        });
        self.apply_collapse_state();
        self.arm_rehide();
        self.maybe_show_hidden_bar();
    }

    fn reveal_hidden(&self, include_always: bool) {
        self.with_state_mut(|state| {
            state.hidden_revealed = true;
            if include_always {
                state.always_hidden_revealed = true;
            }
        });
        self.apply_collapse_state();
        self.arm_rehide();
        self.maybe_show_hidden_bar();
    }

    fn hide_all(&self) {
        self.with_state_mut(|state| {
            state.hidden_revealed = false;
            state.always_hidden_revealed = false;
        });
        self.apply_collapse_state();
        self.hide_hidden_bar();
    }

    fn apply_collapse_state(&self) {
        let mtm = self.mtm();
        self.with_state_mut(|state| {
            state.toggle.setVisible(true);
            state.hidden_separator.setVisible(true);
            if let Some(item) = &state.always_hidden_separator {
                item.setVisible(true);
            }

            let collapsed = geometry::collapsed_length(mtm);
            if state.hidden_revealed {
                state.hidden_separator.setLength(EXPANDED_LENGTH);
            } else {
                state.hidden_separator.setLength(collapsed);
            }

            if let Some(item) = &state.always_hidden_separator {
                if state.always_hidden_revealed {
                    item.setLength(EXPANDED_LENGTH);
                } else {
                    item.setLength(collapsed);
                }
            }

            let show_dividers = state.prefs.show_section_dividers;
            if let Some(button) = state.hidden_separator.button(mtm) {
                let title = if show_dividers && state.hidden_revealed { "│" } else { "" };
                button.setTitle(&ns(title));
            }
            if let Some(item) = &state.always_hidden_separator {
                if let Some(button) = item.button(mtm) {
                    let title = if show_dividers && state.always_hidden_revealed {
                        "┊"
                    } else {
                        ""
                    };
                    button.setTitle(&ns(title));
                }
            }
            if let Some(button) = state.toggle.button(mtm) {
                let symbol = if state.hidden_revealed {
                    "rectangle.expand.vertical"
                } else {
                    "rectangle.compress.vertical"
                };
                if let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &ns(symbol),
                    Some(&ns("Bartrim")),
                ) {
                    image.setTemplate(true);
                    button.setImage(Some(&image));
                }
                button.setToolTip(Some(&ns(if state.hidden_revealed {
                    "Bartrim：点击收起图标"
                } else {
                    "Bartrim：点击显示隐藏图标"
                })));
            }
        });
    }

    fn install_monitors(&self) {
        let mask = NSEventMask::MouseMoved
            | NSEventMask::ScrollWheel
            | NSEventMask::LeftMouseDragged
            | NSEventMask::FlagsChanged;
        let block = RcBlock::new(move |event: NonNull<NSEvent>| {
            let event = unsafe { event.as_ref() };
            DELEGATE.with(|slot| {
                if let Some(delegate) = slot.borrow().as_ref() {
                    delegate.handle_event(event);
                }
            });
        });
        if let Some(monitor) =
            NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &block)
        {
            self.with_state_mut(|state| state.monitors.push(monitor));
        }
        if let Some(monitor) = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &RcBlock::new({
                let block = block.clone();
                move |event: NonNull<NSEvent>| {
                    block.call((event,));
                    event.as_ptr()
                }
            }))
        } {
            self.with_state_mut(|state| state.monitors.push(monitor));
        }
    }

    fn handle_event(&self, event: &NSEvent) {
        let mtm = self.mtm();
        match event.r#type() {
            NSEventType::MouseMoved => {
                if NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Command) {
                    self.reveal_for_arranging();
                }
                if self.with_prefs(|p| p.show_on_hover) && geometry::mouse_in_menu_bar(mtm) {
                    let armed = self.with_state_mut(|state| {
                        if state.hover_armed {
                            true
                        } else {
                            state.hover_armed = true;
                            false
                        }
                    });
                    if !armed {
                        let delay = self.with_prefs(|p| p.hover_delay);
                        self.schedule_once(delay, sel!(hoverTimer:), true);
                    }
                }
            }
            NSEventType::ScrollWheel => {
                if self.with_prefs(|p| p.show_on_scroll) && geometry::mouse_in_menu_bar(mtm) {
                    if event.scrollingDeltaY() > 0.0 {
                        self.reveal_hidden(false);
                    } else {
                        self.hide_all();
                    }
                }
            }
            NSEventType::LeftMouseDragged | NSEventType::FlagsChanged => {
                if NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Command) {
                    self.reveal_for_arranging();
                }
            }
            _ => {}
        }
    }

    /// Shows every section while ⌘ is held over the menu bar, so icons can be dragged.
    /// Elsewhere ⌘ belongs to ordinary shortcuts such as ⌘C.
    fn reveal_for_arranging(&self) {
        if !geometry::mouse_in_menu_bar(self.mtm()) {
            return;
        }
        let changed = self.with_state_mut(|state| {
            let changed = !(state.hidden_revealed && state.always_hidden_revealed);
            state.hidden_revealed = true;
            state.always_hidden_revealed = true;
            changed
        });
        if changed {
            self.apply_collapse_state();
            self.arm_rehide();
        }
    }

    fn arm_rehide(&self) {
        if !self.with_prefs(|p| p.auto_rehide) {
            return;
        }
        if matches!(
            self.with_prefs(|p| p.rehide_strategy),
            RehideStrategy::AppSwitch
        ) {
            return;
        }
        let delay = self.with_prefs(|p| p.rehide_delay);
        self.schedule_once(delay, sel!(rehideTimer:), false);
    }

    fn handle_rehide_timer(&self) {
        if geometry::mouse_in_menu_bar(self.mtm()) {
            self.arm_rehide();
            return;
        }
        self.hide_all();
    }

    fn on_tick(&self) {
        self.apply_collapse_state();
        self.refresh_items();
        self.apply_rules();
        self.sync_settings_window();

        let frontmost = NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .and_then(|app| app.bundleIdentifier())
            .map(|s| s.to_string());
        let strategy = self.with_prefs(|p| p.rehide_strategy);
        let auto = self.with_prefs(|p| p.auto_rehide);
        let revealed = self.with_state_mut(|state| {
            let changed = state.last_frontmost != frontmost;
            state.last_frontmost = frontmost.clone();
            (changed, state.hidden_revealed)
        });
        if auto
            && revealed.0
            && revealed.1
            && matches!(strategy, RehideStrategy::AppSwitch | RehideStrategy::Smart)
            && !geometry::mouse_in_menu_bar(self.mtm())
        {
            self.hide_all();
        }
    }

    fn apply_rules(&self) {
        let rules = self.with_prefs(|p| p.rules.clone());
        if rules.is_empty() {
            return;
        }
        let frontmost = NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .and_then(|app| app.bundleIdentifier())
            .map(|s| s.to_string());
        let now = chrono_minutes();
        for rule in rules.into_iter().filter(|rule| rule.enabled) {
            let matched = match &rule.trigger {
                RuleTrigger::FrontmostApp { bundle_id, .. } => {
                    frontmost.as_deref() == Some(bundle_id.as_str())
                }
                RuleTrigger::TimeRange {
                    start_minutes,
                    end_minutes,
                } => in_range(now, *start_minutes, *end_minutes),
            };
            if matched {
                match rule.action {
                    RuleAction::ShowHidden => self.reveal_hidden(false),
                    RuleAction::HideHidden => self.hide_all(),
                    RuleAction::ShowAll => self.reveal_hidden(true),
                    RuleAction::HideAll => self.hide_all(),
                }
                break;
            }
        }
    }

    fn refresh_items(&self) {
        let (hidden_x, always_x) = self.with_state_mut(|state| {
            (
                separator_x(&state.hidden_separator, self.mtm()),
                state
                    .always_hidden_separator
                    .as_ref()
                    .and_then(|item| separator_x(item, self.mtm())),
            )
        });
        let items = scanner::scan_items(hidden_x, always_x);
        let layout_stale = self.with_state_mut(|state| {
            let order = |items: &[MenuBarItem]| -> Vec<_> {
                items.iter().map(|item| (item.id, item.section)).collect()
            };
            let changed = order(&state.cached_items) != order(&items);
            state.cached_items = items;
            changed && state.layout_window.as_ref().is_some_and(|window| window.isVisible())
        });
        if layout_stale {
            self.refresh_layout();
        }
    }

    fn maybe_show_hidden_bar(&self) {
        let use_bar = self.with_prefs(|p| p.use_hidden_bar);
        let notched_only = self.with_prefs(|p| p.hidden_bar_on_notched_only);
        if !use_bar {
            return;
        }
        if notched_only && !geometry::any_screen_has_notch(self.mtm()) {
            return;
        }
        self.refresh_items();
        let mtm = self.mtm();
        let window = self.with_state_mut(|state| {
            if state.hidden_bar_window.is_none() {
                let window = ui::make_window(mtm, "Bartrim", 520.0, 40.0);
                window.setLevel(objc2_app_kit::NSFloatingWindowLevel);
                state.hidden_bar_window = Some(window);
            }
            state.hidden_bar_window.clone().unwrap()
        });
        let items = self.with_state_mut(|state| state.cached_items.clone());
        ui::fill_hidden_bar(mtm, &window, &items, self);
        ui::place_hidden_bar(mtm, &window);
        window.orderFrontRegardless();
    }

    fn hide_hidden_bar(&self) {
        self.with_state_mut(|state| {
            if let Some(window) = &state.hidden_bar_window {
                window.orderOut(None);
            }
        });
    }

    fn open_settings(&self) {
        let mtm = self.mtm();
        // Remember the user's app before activating Bartrim replaces it.
        self.track_external_app();
        let window = self.with_state_mut(|state| {
            state
                .settings_window
                .get_or_insert_with(|| {
                    ui::make_window(mtm, "Bartrim 设置", page::WIDTH, settings::INITIAL_HEIGHT)
                })
                .clone()
        });
        self.refresh_settings();
        NSApplication::sharedApplication(mtm).activate();
        window.makeKeyAndOrderFront(None);
    }

    fn refresh_settings(&self) {
        let has_accessibility = permissions::has_accessibility();
        let (window, prefs, tab, last_app) = self.with_state_mut(|state| {
            state.settings_accessibility = has_accessibility;
            (
                state.settings_window.clone(),
                state.prefs.clone(),
                state.settings_tab,
                state.last_external_app.clone(),
            )
        });
        let Some(window) = window else { return };
        let context = SettingsContext {
            prefs: &prefs,
            tab,
            has_accessibility,
            last_app_name: last_app.as_ref().map(|(_, name)| name.as_str()),
        };
        settings::fill(self.mtm(), &window, &context, self);
    }

    /// Rebuilds the page after the current control action has finished, so the
    /// control that sent it is not removed while it is still tracking.
    fn refresh_settings_later(&self) {
        self.perform_later(sel!(refreshSettings:), 0.0);
    }

    fn perform_later(&self, selector: Sel, delay: f64) {
        let _: () = unsafe {
            msg_send![
                self,
                performSelector: selector,
                withObject: None::<&AnyObject>,
                afterDelay: delay
            ]
        };
    }

    /// Returns true when the last app outside Bartrim changed.
    fn track_external_app(&self) -> bool {
        let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication() else {
            return false;
        };
        if app.processIdentifier() == std::process::id() as i32 {
            return false;
        }
        let Some(bundle) = app.bundleIdentifier().map(|value| value.to_string()) else {
            return false;
        };
        let name = app
            .localizedName()
            .map(|value| value.to_string())
            .unwrap_or_else(|| bundle.clone());
        self.with_state_mut(|state| {
            let current = Some((bundle, name));
            let changed = state.last_external_app != current;
            state.last_external_app = current;
            changed
        })
    }

    /// Keeps an open settings window in step with things changed outside it.
    fn sync_settings_window(&self) {
        let app_changed = self.track_external_app();
        let has_accessibility = permissions::has_accessibility();
        let stale = self.with_state_mut(|state| {
            let visible = state
                .settings_window
                .as_ref()
                .is_some_and(|window| window.isVisible());
            visible
                && match state.settings_tab {
                    0 => state.settings_accessibility != has_accessibility,
                    3 => app_changed,
                    _ => false,
                }
        });
        if stale {
            self.refresh_settings();
        }
    }

    fn open_layout(&self) {
        self.refresh_items();
        let mtm = self.mtm();
        let window = self.with_state_mut(|state| {
            if state.layout_window.is_none() {
                let window =
                    ui::make_window(mtm, "Bartrim 布局", page::WIDTH, items::LAYOUT_HEIGHT);
                state.layout_scroll = Some(items::build_layout(mtm, &window, self));
                state.layout_window = Some(window);
            }
            state.layout_window.clone().unwrap()
        });
        self.refresh_layout();
        NSApplication::sharedApplication(mtm).activate();
        window.makeKeyAndOrderFront(None);
    }

    fn refresh_layout(&self) {
        let (scroll, items, always_hidden) = self.with_state_mut(|state| {
            (
                state.layout_scroll.clone(),
                state.cached_items.clone(),
                state.prefs.always_hidden_enabled,
            )
        });
        if let Some(scroll) = scroll {
            items::fill_layout(self.mtm(), &scroll, &items, always_hidden, self);
        }
    }

    fn open_search(&self) {
        self.refresh_items();
        let mtm = self.mtm();
        let (window, field) = self.with_state_mut(|state| {
            if state.search_window.is_none() {
                let window =
                    ui::make_window(mtm, "搜索菜单栏图标", page::WIDTH, items::SEARCH_HEIGHT);
                state.search_view = Some(items::build_search(mtm, &window, self));
                state.search_window = Some(window);
            }
            state.search_query.clear();
            (
                state.search_window.clone().unwrap(),
                state.search_view.as_ref().unwrap().field.clone(),
            )
        });
        field.setStringValue(&ns(""));
        self.refresh_search_results();
        NSApplication::sharedApplication(mtm).activate();
        window.makeKeyAndOrderFront(None);
        window.makeFirstResponder(Some(&field));
    }

    /// Returns true when the command was handled here.
    fn handle_search_command(&self, command: Sel) -> bool {
        if command != sel!(insertNewline:) {
            return false;
        }
        let first = self.with_state_mut(|state| {
            let query = &state.search_query;
            state.cached_items.iter().find(|item| item.matches(query)).map(|item| item.id)
        });
        if let Some(id) = first {
            self.activate_item_by_id(id);
        }
        true
    }

    fn refresh_search_results(&self) {
        let (scroll, items, query) = self.with_state_mut(|state| {
            (
                state.search_view.as_ref().map(|view| view.results.clone()),
                state.cached_items.clone(),
                state.search_query.clone(),
            )
        });
        if let Some(scroll) = scroll {
            items::fill_results(self.mtm(), &scroll, &items, &query, self);
        }
    }

    fn activate_item_by_id(&self, id: u32) {
        if !permissions::has_accessibility() {
            // macOS drops the click without this permission, so show how to grant it.
            self.with_state_mut(|state| state.settings_tab = 0);
            self.open_settings();
            return;
        }
        let (section, window) = self.with_state_mut(|state| {
            state.pending_click = Some(id);
            let item = state.cached_items.iter().find(|item| item.id == id);
            (item.map(|item| item.section), state.search_window.clone())
        });
        let Some(section) = section else { return };
        if let Some(window) = window {
            window.orderOut(None);
        }
        if section != MenuBarSection::Visible {
            self.reveal_hidden(section == MenuBarSection::AlwaysHidden);
        }
        self.perform_later(sel!(clickPendingItem:), 0.35);
    }

    fn add_frontmost_app_rule(&self) {
        // Settings is frontmost while its button is clicked, so use the app before it.
        let Some((bundle, name)) = self.with_state_mut(|state| state.last_external_app.clone())
        else {
            return;
        };
        self.with_state_mut(|state| {
            state.prefs.rules.retain(|rule| match &rule.trigger {
                RuleTrigger::FrontmostApp { bundle_id, .. } => bundle_id != &bundle,
                _ => true,
            });
            state.prefs.rules.push(crate::prefs::VisibilityRule {
                id: format!("frontmost-{bundle}"),
                name: format!("{name} 在前台时显示隐藏区"),
                enabled: true,
                trigger: RuleTrigger::FrontmostApp {
                    bundle_id: bundle,
                    app_name: name,
                },
                action: RuleAction::ShowHidden,
            });
            state.prefs.save();
        });
        self.refresh_settings_later();
    }

    fn update_pref(&self, tag: isize, on: bool) {
        self.with_state_mut(|state| {
            match tag {
                1 => {
                    state.prefs.launch_at_login = on;
                    login::set_enabled(on);
                }
                2 => state.prefs.show_on_click = on,
                3 => state.prefs.show_on_hover = on,
                4 => state.prefs.show_on_scroll = on,
                5 => state.prefs.auto_rehide = on,
                6 => state.prefs.always_hidden_enabled = on,
                7 => state.prefs.use_hidden_bar = on,
                8 => state.prefs.show_section_dividers = on,
                9 => state.prefs.start_collapsed = on,
                _ => {}
            }
            state.prefs.save();
        });
        if tag == 6 {
            self.sync_always_hidden_item();
        }
        self.apply_collapse_state();
    }

    fn sync_always_hidden_item(&self) {
        let enabled = self.with_prefs(|p| p.always_hidden_enabled);
        let mtm = self.mtm();
        self.with_state_mut(|state| {
            if enabled && state.always_hidden_separator.is_none() {
                let item = NSStatusBar::systemStatusBar().statusItemWithLength(EXPANDED_LENGTH);
                item.setAutosaveName(Some(&ns("BartrimAlwaysHiddenSeparator")));
                if let Some(button) = item.button(mtm) {
                    button.setTitle(&ns("┊"));
                }
                state.always_hidden_separator = Some(item);
            } else if !enabled {
                if let Some(item) = state.always_hidden_separator.take() {
                    NSStatusBar::systemStatusBar().removeStatusItem(&item);
                }
            }
        });
    }

    fn show_status_menu(&self) {
        let mtm = self.mtm();
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &ns("Bartrim"));
        add_menu_item(mtm, &menu, self, "显示 / 隐藏图标", sel!(menuToggle:));
        add_menu_item(mtm, &menu, self, "显示始终隐藏区", sel!(menuAlwaysHidden:));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        add_menu_item(mtm, &menu, self, "搜索菜单栏图标…", sel!(openSearch:));
        add_menu_item(mtm, &menu, self, "布局…", sel!(openLayout:));
        add_menu_item(mtm, &menu, self, "设置…", sel!(openSettings:));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        add_menu_item(mtm, &menu, self, "退出 Bartrim", sel!(quitApp:));

        // Keep the menu alive, but do not hold AppState across menu tracking.
        // performClick() used to re-enter this handler and panic on RefCell.
        let button = self.with_state_mut(|state| {
            state.context_menu = Some(menu.clone());
            state.toggle.button(mtm)
        });
        let Some(button) = button else {
            return;
        };

        if let Some(event) = NSApplication::sharedApplication(mtm).currentEvent() {
            NSMenu::popUpContextMenu_withEvent_forView(&menu, &event, &button);
        } else {
            let bounds = button.bounds();
            let _ = menu.popUpMenuPositioningItem_atLocation_inView(
                None,
                objc2_foundation::NSPoint::new(0.0, bounds.size.height),
                Some(&button),
            );
        }
    }

    fn schedule_once(&self, delay: f64, selector: objc2::runtime::Sel, hover: bool) {
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                delay,
                self,
                selector,
                None,
                false,
            )
        };
        self.with_state_mut(|state| {
            if hover {
                if let Some(old) = state.hover_timer.take() {
                    old.invalidate();
                }
                state.hover_timer = Some(timer);
            } else {
                if let Some(old) = state.rehide_timer.take() {
                    old.invalidate();
                }
                state.rehide_timer = Some(timer);
            }
        });
    }

    fn schedule_repeating(&self, interval: f64, selector: objc2::runtime::Sel) {
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                interval, self, selector, None, true,
            );
        }
    }

    pub fn handle_hotkey_id(&self, id: u32) {
        match id {
            HOTKEY_TOGGLE => self.toggle_hidden(),
            HOTKEY_SEARCH => self.open_search(),
            HOTKEY_ALWAYS_HIDDEN => self.toggle_always_hidden(),
            _ => {}
        }
    }
}

fn handle_hotkey(id: u32) {
    DELEGATE.with(|slot| {
        if let Some(delegate) = slot.borrow().as_ref() {
            delegate.handle_hotkey_id(id);
        }
    });
}

fn add_menu_item(
    mtm: MainThreadMarker,
    menu: &NSMenu,
    target: &AppDelegate,
    title: &str,
    action: objc2::runtime::Sel,
) {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &ns(title),
            Some(action),
            &ns(""),
        )
    };
    unsafe { item.setTarget(Some(target)) };
    menu.addItem(&item);
}

fn separator_x(item: &NSStatusItem, mtm: MainThreadMarker) -> Option<f64> {
    let button = item.button(mtm)?;
    let window = button.window()?;
    Some(window.frame().origin.x)
}

fn chrono_minutes() -> i32 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Local offset is ignored for the first version; rules still work as a relative clock.
    (((secs / 60) % (24 * 60)) as i32 + 8 * 60) % (24 * 60)
}

fn in_range(now: i32, start: i32, end: i32) -> bool {
    if start <= end {
        now >= start && now <= end
    } else {
        now >= start || now <= end
    }
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("Bartrim must start on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let delegate = AppDelegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.run();
}

#[allow(dead_code)]
fn _keep_screen(_: &NSScreen, _: &NSString) {}
