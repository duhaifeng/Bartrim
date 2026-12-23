use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSString, NSUserDefaults};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RehideStrategy {
    Delay,
    AppSwitch,
    Smart,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisibilityRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub trigger: RuleTrigger,
    pub action: RuleAction,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum RuleTrigger {
    FrontmostApp { bundle_id: String, app_name: String },
    TimeRange { start_minutes: i32, end_minutes: i32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleAction {
    ShowHidden,
    HideHidden,
    ShowAll,
    HideAll,
}

#[derive(Clone, Debug)]
pub struct Preferences {
    pub launch_at_login: bool,
    pub show_on_click: bool,
    pub show_on_hover: bool,
    pub show_on_scroll: bool,
    pub auto_rehide: bool,
    pub rehide_delay: f64,
    pub rehide_strategy: RehideStrategy,
    pub always_hidden_enabled: bool,
    pub use_hidden_bar: bool,
    pub hidden_bar_on_notched_only: bool,
    pub show_section_dividers: bool,
    pub hover_delay: f64,
    pub start_collapsed: bool,
    pub did_onboard: bool,
    pub rules: Vec<VisibilityRule>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            launch_at_login: false,
            show_on_click: true,
            show_on_hover: false,
            show_on_scroll: true,
            auto_rehide: true,
            rehide_delay: 5.0,
            rehide_strategy: RehideStrategy::Smart,
            always_hidden_enabled: true,
            use_hidden_bar: false,
            hidden_bar_on_notched_only: true,
            show_section_dividers: true,
            hover_delay: 0.35,
            start_collapsed: true,
            did_onboard: false,
            rules: Vec::new(),
        }
    }
}

impl Preferences {
    pub fn load() -> Self {
        let defaults = NSUserDefaults::standardUserDefaults();
        let mut prefs = Self::default();
        if defaults.objectForKey(&ns("bartrim.initialized")).is_some() {
            prefs.launch_at_login = defaults.boolForKey(&ns("launchAtLogin"));
            prefs.show_on_click = defaults.boolForKey(&ns("showOnClick"));
            prefs.show_on_hover = defaults.boolForKey(&ns("showOnHover"));
            prefs.show_on_scroll = defaults.boolForKey(&ns("showOnScroll"));
            prefs.auto_rehide = defaults.boolForKey(&ns("autoRehide"));
            prefs.rehide_delay = defaults.doubleForKey(&ns("rehideDelay"));
            prefs.always_hidden_enabled = defaults.boolForKey(&ns("alwaysHiddenEnabled"));
            prefs.use_hidden_bar = defaults.boolForKey(&ns("useHiddenBar"));
            prefs.hidden_bar_on_notched_only = defaults.boolForKey(&ns("hiddenBarOnNotchedOnly"));
            prefs.show_section_dividers = defaults.boolForKey(&ns("showSectionDividers"));
            prefs.hover_delay = defaults.doubleForKey(&ns("hoverDelay"));
            prefs.start_collapsed = defaults.boolForKey(&ns("startCollapsed"));
            prefs.did_onboard = defaults.boolForKey(&ns("didOnboard"));
            prefs.rehide_strategy = match defaults
                .stringForKey(&ns("rehideStrategy"))
                .map(|s| s.to_string())
                .as_deref()
            {
                Some("Delay") => RehideStrategy::Delay,
                Some("AppSwitch") => RehideStrategy::AppSwitch,
                _ => RehideStrategy::Smart,
            };
            if let Some(json) = defaults.stringForKey(&ns("rules")) {
                if let Ok(rules) = serde_json::from_str::<Vec<VisibilityRule>>(&json.to_string()) {
                    prefs.rules = rules;
                }
            }
        } else {
            prefs.save();
        }
        prefs
    }

    pub fn save(&self) {
        let defaults = NSUserDefaults::standardUserDefaults();
        defaults.setBool_forKey(true, &ns("bartrim.initialized"));
        defaults.setBool_forKey(self.launch_at_login, &ns("launchAtLogin"));
        defaults.setBool_forKey(self.show_on_click, &ns("showOnClick"));
        defaults.setBool_forKey(self.show_on_hover, &ns("showOnHover"));
        defaults.setBool_forKey(self.show_on_scroll, &ns("showOnScroll"));
        defaults.setBool_forKey(self.auto_rehide, &ns("autoRehide"));
        defaults.setDouble_forKey(self.rehide_delay, &ns("rehideDelay"));
        defaults.setBool_forKey(self.always_hidden_enabled, &ns("alwaysHiddenEnabled"));
        defaults.setBool_forKey(self.use_hidden_bar, &ns("useHiddenBar"));
        defaults.setBool_forKey(
            self.hidden_bar_on_notched_only,
            &ns("hiddenBarOnNotchedOnly"),
        );
        defaults.setBool_forKey(self.show_section_dividers, &ns("showSectionDividers"));
        defaults.setDouble_forKey(self.hover_delay, &ns("hoverDelay"));
        defaults.setBool_forKey(self.start_collapsed, &ns("startCollapsed"));
        defaults.setBool_forKey(self.did_onboard, &ns("didOnboard"));
        let strategy = match self.rehide_strategy {
            RehideStrategy::Delay => "Delay",
            RehideStrategy::AppSwitch => "AppSwitch",
            RehideStrategy::Smart => "Smart",
        };
        unsafe {
            defaults.setObject_forKey(
                Some(&*ns(strategy) as &AnyObject),
                &ns("rehideStrategy"),
            );
            if let Ok(json) = serde_json::to_string(&self.rules) {
                defaults.setObject_forKey(Some(&*ns(&json) as &AnyObject), &ns("rules"));
            }
        }
    }
}

pub fn ns(value: &str) -> Retained<NSString> {
    NSString::from_str(value)
}
