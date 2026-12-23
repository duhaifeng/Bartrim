//! The settings window: a visual usage guide first, then grouped preferences.

use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, msg_send, sel};
use objc2_app_kit::{
    NSColor, NSControlStateValueOff, NSControlStateValueOn, NSSegmentSwitchTracking,
    NSSegmentedControl, NSSwitch, NSTextAlignment, NSWindow,
};
use objc2_foundation::{NSArray, NSPoint, NSSize, NSString};

use crate::page::{CARD_WIDTH, FlippedView, MARGIN, PADDING, Page, Style, WIDTH, accent, rect};
use crate::prefs::{Preferences, RehideStrategy, ns};

pub const INITIAL_HEIGHT: f64 = 600.0;

const MAX_LISTED_RULES: usize = 8;

const TABS: [&str; 4] = ["使用方法", "显示与隐藏", "外观与启动", "应用规则"];

pub struct SettingsContext<'a> {
    pub prefs: &'a Preferences,
    pub tab: isize,
    pub has_accessibility: bool,
    /// Name of the last app the user was in before opening settings.
    pub last_app_name: Option<&'a str>,
}

pub fn fill(mtm: MainThreadMarker, window: &NSWindow, ctx: &SettingsContext, target: &AnyObject) {
    let root = FlippedView::new(mtm, INITIAL_HEIGHT);
    let mut page = Page {
        mtm,
        view: &root,
        target,
        y: 20.0,
    };
    page.tabs(ctx.tab);
    match ctx.tab {
        1 => page.reveal_tab(ctx.prefs),
        2 => page.appearance_tab(ctx.prefs),
        3 => page.rules_tab(ctx),
        _ => page.guide_tab(ctx),
    }
    let height = page.y + 4.0;

    // Resize to fit the page while keeping the title bar in place.
    let old = window.frame();
    let mut frame = window.frameRectForContentRect(rect(0.0, 0.0, WIDTH, height));
    frame.origin.x = old.origin.x;
    frame.origin.y = old.origin.y + old.size.height - frame.size.height;
    root.setFrameSize(NSSize::new(WIDTH, height));
    window.setContentView(Some(&root));
    window.setFrame_display(frame, true);
}

struct SwitchRow {
    title: &'static str,
    detail: String,
    tag: isize,
    on: bool,
}

impl SwitchRow {
    fn new(tag: isize, title: &'static str, detail: impl Into<String>, on: bool) -> Self {
        Self {
            title,
            detail: detail.into(),
            tag,
            on,
        }
    }
}

impl Page<'_> {
    // MARK: Tabs

    fn tabs(&mut self, selected: isize) {
        let labels: Vec<_> = TABS.iter().map(|title| ns(title)).collect();
        let refs: Vec<&NSString> = labels.iter().map(|label| &**label).collect();
        let control = unsafe {
            NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
                &NSArray::from_slice(&refs),
                NSSegmentSwitchTracking::SelectOne,
                Some(self.target),
                Some(sel!(selectSettingsTab:)),
                self.mtm,
            )
        };
        for index in 0..TABS.len() as isize {
            control.setWidth_forSegment(104.0, index);
        }
        control.setSelectedSegment(selected);
        control.sizeToFit();
        let size = control.frame().size;
        control.setFrameOrigin(NSPoint::new((WIDTH - size.width) / 2.0, self.y));
        self.view.addSubview(&control);
        self.y += size.height + 22.0;
    }

    fn guide_tab(&mut self, ctx: &SettingsContext) {
        self.heading(
            "把不常用的菜单栏图标收起来",
            "分隔线左边的图标平时会藏起来，需要时点一下 Bartrim 图标就会出现。",
        );
        self.menu_bar_diagram(ctx.prefs.always_hidden_enabled);

        self.section("三步上手");
        let click = if ctx.prefs.show_on_click {
            (
                "点击 Bartrim 图标，展开或收起",
                "就是示意图里高亮的那个图标。右键点击它可以打开菜单和设置。",
            )
        } else {
            (
                "按 ⌥⌘B，展开或收起",
                "点击图标展开目前已关闭，可以在「显示与隐藏」里重新打开。",
            )
        };
        let find_divider = if ctx.prefs.show_section_dividers {
            "已收起的图标和分隔线 │ 会一起显示出来。"
        } else {
            "分隔线目前已关闭，请先在「外观与启动」里打开「显示分隔线」。"
        };
        self.steps(&[
            ("把鼠标移到屏幕顶部的菜单栏，按住 ⌘", find_divider),
            (
                "继续按住 ⌘，把图标拖到 │ 的左边",
                "左边的图标会被收起，右边的一直显示。想恢复就再拖回右边。",
            ),
            click,
        ]);

        self.permission_card(ctx.has_accessibility);

        self.section("常用操作");
        let mut rows = vec![
            ("展开 / 收起隐藏的图标", "⌥⌘B", "试一下", sel!(menuToggle:)),
            ("搜索图标并点击它", "⌥⌘F", "打开", sel!(openSearch:)),
        ];
        if ctx.prefs.always_hidden_enabled {
            rows.push((
                "展开 / 收起「始终隐藏」区",
                "⌥⌘A",
                "试一下",
                sel!(menuAlwaysHidden:),
            ));
        }
        rows.push(("查看每个图标在哪个区", "", "查看", sel!(openLayout:)));
        self.action_rows(&rows);
    }

    fn reveal_tab(&mut self, prefs: &Preferences) {
        self.section("怎样展开隐藏的图标");
        self.switch_rows(&[
            SwitchRow::new(
                2,
                "点击 Bartrim 图标",
                "再点一次收起。关闭后仍可使用快捷键 ⌥⌘B。",
                prefs.show_on_click,
            ),
            SwitchRow::new(
                3,
                "鼠标停在菜单栏上",
                "稍作停留就会展开，不用点击。",
                prefs.show_on_hover,
            ),
            SwitchRow::new(
                4,
                "在菜单栏上滚动",
                "鼠标放在菜单栏上，用滚轮或触控板展开、收起。",
                prefs.show_on_scroll,
            ),
        ]);

        let seconds = prefs.rehide_delay.round() as i64;
        let rehide = match prefs.rehide_strategy {
            RehideStrategy::Delay => format!("展开 {seconds} 秒后自动收起。"),
            RehideStrategy::AppSwitch => "切换到其他应用时自动收起。".to_string(),
            RehideStrategy::Smart => {
                format!("展开 {seconds} 秒后，或切换到其他应用时自动收起。")
            }
        };
        self.section("什么时候收起");
        self.switch_rows(&[SwitchRow::new(5, "自动收起", rehide, prefs.auto_rehide)]);
    }

    fn appearance_tab(&mut self, prefs: &Preferences) {
        let bar_detail = if prefs.hidden_bar_on_notched_only {
            "展开时在菜单栏下方另开一条显示，避免被刘海挡住。仅在有刘海屏时生效。"
        } else {
            "展开时在菜单栏下方另开一条显示隐藏的图标。"
        };
        self.section("菜单栏");
        self.switch_rows(&[
            SwitchRow::new(
                8,
                "显示分隔线",
                "展开时用 │ 和 ┊ 标出各个分区，方便拖动图标。",
                prefs.show_section_dividers,
            ),
            SwitchRow::new(
                6,
                "启用「始终隐藏」区",
                "多一个分区，放几乎不用的图标。按住 ⌥ 点击 Bartrim 图标才会展开。",
                prefs.always_hidden_enabled,
            ),
            SwitchRow::new(7, "用独立栏显示隐藏的图标", bar_detail, prefs.use_hidden_bar),
        ]);

        self.section("启动");
        self.switch_rows(&[
            SwitchRow::new(
                1,
                "登录时自动启动",
                "开机登录后自动运行 Bartrim。",
                prefs.launch_at_login,
            ),
            SwitchRow::new(
                9,
                "启动后先收起图标",
                "关闭后，每次启动时隐藏的图标会先保持展开。",
                prefs.start_collapsed,
            ),
        ]);
    }

    fn rules_tab(&mut self, ctx: &SettingsContext) {
        self.heading(
            "用到某个应用时，自动展开图标",
            "例如添加「访达」后，只要访达在最前面，隐藏的图标就会自动展开。",
        );

        let rules = &ctx.prefs.rules;
        self.section("已添加的规则");
        let shown = rules.len().min(MAX_LISTED_RULES);
        let extra = usize::from(rules.is_empty() || rules.len() > shown);
        let height = (shown + extra) as f64 * 40.0;
        self.card(self.y, height);
        let mut y = self.y;
        for (index, rule) in rules.iter().take(shown).enumerate() {
            if index > 0 {
                self.divider(y);
            }
            self.symbol("app.badge.checkmark", MARGIN + PADDING, y + 10.0, 20.0, &accent());
            self.text(&rule.name, MARGIN + 48.0, y + 11.0, CARD_WIDTH - 64.0, Style::Body);
            y += 40.0;
        }
        if extra > 0 {
            let message = if rules.is_empty() {
                "还没有规则".to_string()
            } else {
                self.divider(y);
                format!("还有 {} 条未列出", rules.len() - shown)
            };
            self.text(&message, MARGIN + PADDING, y + 11.0, CARD_WIDTH - 32.0, Style::Detail);
        }
        self.y += height + 14.0;

        let title = match ctx.last_app_name {
            Some(name) => format!("添加「{name}」"),
            None => "添加刚才使用的应用".to_string(),
        };
        let add = self.button(&title, sel!(addFrontmostRule:));
        add.setEnabled(ctx.last_app_name.is_some());
        add.setFrameOrigin(NSPoint::new(MARGIN, self.y));
        let clear = self.button("清空规则", sel!(clearRules:));
        clear.setEnabled(!rules.is_empty());
        let clear_width = clear.frame().size.width;
        clear.setFrameOrigin(NSPoint::new(WIDTH - MARGIN - clear_width, self.y));
        self.y += add.frame().size.height + 10.0;

        let hint = "要添加别的应用：先切换到那个应用，再回到这里。";
        self.y += self.text(hint, MARGIN, self.y, CARD_WIDTH, Style::Detail) + 20.0;
    }

    // MARK: Sections

    /// A miniature menu bar that shows which side of each divider is hidden.
    fn menu_bar_diagram(&mut self, always_hidden: bool) {
        let height = 102.0;
        self.card(self.y, height);
        let strip_y = self.y + 16.0;
        let caption_y = strip_y + 44.0;

        let gray = NSColor::systemGrayColor();
        let orange = NSColor::systemOrangeColor();
        let green = NSColor::systemGreenColor();
        let accent = accent();

        let inner = CARD_WIDTH - PADDING * 2.0;
        let divider = 22.0;
        let mut x = MARGIN + PADDING;
        let zone_width = if always_hidden {
            (inner - divider * 2.0) / 3.0
        } else {
            (inner - divider) / 2.0
        };

        if always_hidden {
            self.zone(x, strip_y, zone_width, &gray, &["printer", "externaldrive", "keyboard"]);
            self.caption(x, caption_y, zone_width, "始终隐藏", "⌥ 点击才会展开", &gray);
            x += zone_width;
            self.divider_glyph("┊", x, strip_y, divider);
            x += divider;
        }

        self.zone(x, strip_y, zone_width, &orange, &["cloud", "paperclip", "bell"]);
        self.caption(x, caption_y, zone_width, "隐藏", "点击 Bartrim 后出现", &orange);
        x += zone_width;
        self.divider_glyph("│", x, strip_y, divider);
        x += divider;

        self.zone(
            x,
            strip_y,
            zone_width,
            &green,
            &["rectangle.compress.vertical", "wifi", "battery.75percent"],
        );
        // Highlight the Bartrim icon, which is the first one in the visible zone.
        let slot = zone_width / 3.0;
        self.filled_box(
            rect(x + slot / 2.0 - 15.0, strip_y + 3.0, 30.0, 26.0),
            6.0,
            &accent,
        );
        self.symbol(
            "rectangle.compress.vertical",
            x + slot / 2.0 - 10.0,
            strip_y + 6.0,
            20.0,
            &NSColor::whiteColor(),
        );
        self.caption(x, caption_y, zone_width, "常显", "高亮的是 Bartrim 图标", &green);

        self.y += height + 20.0;
    }

    fn zone(&self, x: f64, y: f64, width: f64, color: &NSColor, symbols: &[&str]) {
        self.filled_box(rect(x, y, width, 32.0), 8.0, &color.colorWithAlphaComponent(0.16));
        let slot = width / symbols.len() as f64;
        for (index, symbol) in symbols.iter().enumerate() {
            let center = x + slot * (index as f64 + 0.5);
            self.symbol(symbol, center - 10.0, y + 6.0, 20.0, &NSColor::labelColor());
        }
    }

    fn divider_glyph(&self, glyph: &str, x: f64, y: f64, width: f64) {
        let label = self.label(glyph, Style::Title);
        label.setAlignment(NSTextAlignment::Center);
        label.setFrame(rect(x, y + 4.0, width, 24.0));
        self.view.addSubview(&label);
    }

    fn caption(&self, x: f64, y: f64, width: f64, title: &str, detail: &str, color: &NSColor) {
        let name = self.label(title, Style::Strong);
        name.setTextColor(Some(color));
        name.setAlignment(NSTextAlignment::Center);
        name.setFrame(rect(x, y, width, 18.0));
        self.view.addSubview(&name);
        let hint = self.label(detail, Style::Detail);
        hint.setAlignment(NSTextAlignment::Center);
        hint.setFrame(rect(x - 6.0, y + 20.0, width + 12.0, 16.0));
        self.view.addSubview(&hint);
    }

    fn steps(&mut self, steps: &[(&str, &str)]) {
        let row = 54.0;
        self.card(self.y, row * steps.len() as f64);
        for (index, (title, detail)) in steps.iter().enumerate() {
            if index > 0 {
                self.divider(self.y);
            }
            let symbol = format!("{}.circle.fill", index + 1);
            self.symbol(&symbol, MARGIN + PADDING, self.y + 15.0, 24.0, &accent());
            self.title_and_detail(title, detail, MARGIN + 54.0, CARD_WIDTH - 70.0);
            self.y += row;
        }
        self.y += 14.0;
    }

    fn permission_card(&mut self, granted: bool) {
        let row = 54.0;
        self.card(self.y, row);
        let (symbol, color, title, detail) = if granted {
            (
                "checkmark.circle.fill",
                NSColor::systemGreenColor(),
                "辅助功能权限已开启",
                "所有功能都可以正常使用。",
            )
        } else {
            (
                "exclamationmark.triangle.fill",
                NSColor::systemOrangeColor(),
                "还需要开启辅助功能权限",
                "没有它，按住 ⌘ 显示分隔线、从搜索里点击图标都不会生效。",
            )
        };
        self.symbol(symbol, MARGIN + PADDING, self.y + 15.0, 24.0, &color);
        let mut text_width = CARD_WIDTH - 70.0;
        if !granted {
            let button = self.button("去开启", sel!(openAccessibility:));
            text_width -= self.place_trailing(&button, self.y, row) + 12.0;
        }
        self.title_and_detail(title, detail, MARGIN + 54.0, text_width);
        self.y += row + 20.0;
    }

    fn action_rows(&mut self, rows: &[(&str, &str, &str, Sel)]) {
        let row = 42.0;
        self.card(self.y, row * rows.len() as f64);
        for (index, (title, keys, button_title, action)) in rows.iter().enumerate() {
            if index > 0 {
                self.divider(self.y);
            }
            self.text(title, MARGIN + PADDING, self.y + 12.0, 300.0, Style::Body);
            let button = self.button(button_title, *action);
            self.place_trailing(&button, self.y, row);
            if !keys.is_empty() {
                self.key_cap(keys, WIDTH - MARGIN - 170.0, self.y + 10.0);
            }
            self.y += row;
        }
        self.y += 20.0;
    }

    fn switch_rows(&mut self, rows: &[SwitchRow]) {
        let row = 58.0;
        self.card(self.y, row * rows.len() as f64);
        for (index, item) in rows.iter().enumerate() {
            if index > 0 {
                self.divider(self.y);
            }
            let control = NSSwitch::new(self.mtm);
            unsafe {
                control.setTarget(Some(self.target));
                control.setAction(Some(sel!(togglePref:)));
            }
            control.setTag(item.tag);
            control.setState(if item.on {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            let _: () = unsafe { msg_send![&*control, setAccessibilityLabel: &*ns(item.title)] };
            control.sizeToFit();
            self.view.addSubview(&control);
            let used = self.place_trailing(&control, self.y, row);
            self.y += 2.0;
            self.title_and_detail(
                item.title,
                &item.detail,
                MARGIN + PADDING,
                CARD_WIDTH - PADDING * 2.0 - used - 12.0,
            );
            self.y += row - 2.0;
        }
        self.y += 20.0;
    }
}
