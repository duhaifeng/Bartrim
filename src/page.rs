//! Building blocks shared by Bartrim's windows: cards, rows, labels and symbols.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSColor, NSFont, NSFontWeightMedium, NSFontWeightSemibold, NSImage,
    NSImageSymbolConfiguration, NSImageView, NSTextAlignment, NSTextField, NSTitlePosition, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use crate::prefs::ns;

pub const WIDTH: f64 = 620.0;
pub const MARGIN: f64 = 24.0;
pub const CARD_WIDTH: f64 = WIDTH - MARGIN * 2.0;
pub const PADDING: f64 = 16.0;

define_class!(
    // Top-left origin, so the page can be laid out from top to bottom.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    pub struct FlippedView;

    impl FlippedView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

impl FlippedView {
    pub fn new(mtm: MainThreadMarker, height: f64) -> Retained<Self> {
        let frame = rect(0.0, 0.0, WIDTH, height);
        unsafe { msg_send![Self::alloc(mtm), initWithFrame: frame] }
    }
}

pub struct Page<'a> {
    pub mtm: MainThreadMarker,
    pub view: &'a NSView,
    pub target: &'a AnyObject,
    pub y: f64,
}

impl Page<'_> {
    pub fn heading(&mut self, title: &str, detail: &str) {
        self.y += self.text(title, MARGIN, self.y, CARD_WIDTH, Style::Title) + 5.0;
        self.y += self.text(detail, MARGIN, self.y, CARD_WIDTH, Style::Detail) + 16.0;
    }

    pub fn section(&mut self, title: &str) {
        self.y += self.text(title, MARGIN + 2.0, self.y, CARD_WIDTH, Style::Section) + 8.0;
    }

    // MARK: Primitives

    pub fn title_and_detail(&self, title: &str, detail: &str, x: f64, width: f64) {
        self.text(title, x, self.y + 9.0, width, Style::Strong);
        self.text(detail, x, self.y + 28.0, width, Style::Detail);
    }

    /// Centers a control vertically in a row at the card's trailing edge.
    pub fn place_trailing(&self, control: &NSView, y: f64, row: f64) -> f64 {
        let size = control.frame().size;
        control.setFrameOrigin(NSPoint::new(
            WIDTH - MARGIN - PADDING - size.width,
            y + (row - size.height) / 2.0,
        ));
        size.width
    }

    pub fn card(&self, y: f64, height: f64) {
        let card = self.filled_box(
            rect(MARGIN, y, CARD_WIDTH, height),
            10.0,
            &NSColor::quaternarySystemFillColor(),
        );
        card.setBorderWidth(1.0);
        card.setBorderColor(&NSColor::separatorColor());
    }

    pub fn divider(&self, y: f64) {
        self.filled_box(
            rect(MARGIN + PADDING, y, CARD_WIDTH - PADDING * 2.0, 1.0),
            0.0,
            &NSColor::separatorColor(),
        );
    }

    pub fn filled_box(&self, frame: NSRect, radius: f64, color: &NSColor) -> Retained<NSBox> {
        let view = NSBox::initWithFrame(NSBox::alloc(self.mtm), frame);
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        view.setBorderWidth(0.0);
        view.setCornerRadius(radius);
        view.setFillColor(color);
        self.view.addSubview(&view);
        view
    }

    pub fn key_cap(&self, keys: &str, x: f64, y: f64) {
        self.filled_box(
            rect(x, y, 56.0, 22.0),
            5.0,
            &NSColor::tertiarySystemFillColor(),
        );
        let label = self.label(keys, Style::Strong);
        label.setAlignment(NSTextAlignment::Center);
        label.setFrame(rect(x, y + 3.0, 56.0, 17.0));
        self.view.addSubview(&label);
    }

    pub fn image(&self, image: &NSImage, x: f64, y: f64, size: f64) {
        let view = NSImageView::imageViewWithImage(image, self.mtm);
        view.setFrame(rect(x, y, size, size));
        self.view.addSubview(&view);
    }

    pub fn symbol(&self, name: &str, x: f64, y: f64, size: f64, color: &NSColor) {
        let Some(image) =
            NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(name), None)
        else {
            return;
        };
        let view = NSImageView::imageViewWithImage(&image, self.mtm);
        let config = NSImageSymbolConfiguration::configurationWithPointSize_weight(
            size * 0.72,
            unsafe { NSFontWeightMedium },
        );
        view.setSymbolConfiguration(Some(&config));
        view.setContentTintColor(Some(color));
        view.setFrame(rect(x, y, size, size));
        self.view.addSubview(&view);
    }

    pub fn button(&self, title: &str, action: Sel) -> Retained<NSButton> {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &ns(title),
                Some(self.target),
                Some(action),
                self.mtm,
            )
        };
        button.sizeToFit();
        self.view.addSubview(&button);
        button
    }

    pub fn label(&self, text: &str, style: Style) -> Retained<NSTextField> {
        let label = NSTextField::wrappingLabelWithString(&ns(text), self.mtm);
        label.setSelectable(false);
        label.setFont(Some(&style.font()));
        label.setTextColor(Some(&style.color()));
        label
    }

    /// Adds wrapping text and returns its height.
    pub fn text(&self, text: &str, x: f64, y: f64, width: f64, style: Style) -> f64 {
        let label = self.label(text, style);
        let height = label.sizeThatFits(NSSize::new(width, 1000.0)).height.ceil();
        label.setFrame(rect(x, y, width, height));
        self.view.addSubview(&label);
        height
    }
}

#[derive(Clone, Copy)]
pub enum Style {
    Title,
    Section,
    Strong,
    Body,
    Detail,
}

impl Style {
    pub fn font(self) -> Retained<NSFont> {
        let (size, weight) = match self {
            Self::Title => (18.0, unsafe { NSFontWeightSemibold }),
            Self::Section => (12.0, unsafe { NSFontWeightSemibold }),
            Self::Strong => (13.0, unsafe { NSFontWeightMedium }),
            Self::Body => return NSFont::systemFontOfSize(13.0),
            Self::Detail => return NSFont::systemFontOfSize(11.5),
        };
        NSFont::systemFontOfSize_weight(size, weight)
    }

    pub fn color(self) -> Retained<NSColor> {
        match self {
            Self::Section | Self::Detail => NSColor::secondaryLabelColor(),
            _ => NSColor::labelColor(),
        }
    }
}

pub fn accent() -> Retained<NSColor> {
    NSColor::controlAccentColor()
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}
