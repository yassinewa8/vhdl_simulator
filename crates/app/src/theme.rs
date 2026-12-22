//! The app's look: fonts, sizes and colours for the dark and light themes.
//!
//! Everything goes into egui's own style, so ordinary widgets pick it up
//! by themselves. Colours egui has no place for (success, text on the
//! accent colour) are the small functions at the end.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Stroke, TextStyle, Theme, Vec2, Visuals,
};

/// The few colours a theme is made of. Everything else is derived.
struct Colours {
    /// Behind tabs and tools.
    background: u32,
    /// Toolbar, sidebar, bottom panel, menus.
    panel: u32,
    /// Buttons, and rows under the mouse.
    raised: u32,
    /// Waves, source code and text fields.
    deep: u32,
    line: u32,
    text: u32,
    dim_text: u32,
    accent: u32,
    selection: u32,
    warning: u32,
    error: u32,
}

const DARK: Colours = Colours {
    background: 0x1b1c1e,
    panel: 0x232427,
    raised: 0x303237,
    deep: 0x141517,
    line: 0x36383d,
    text: 0xe8e8ea,
    dim_text: 0x9c9ea6,
    accent: 0x5aa2ff,
    selection: 0x23405f,
    warning: 0xf0b050,
    error: 0xff6b63,
};

const LIGHT: Colours = Colours {
    background: 0xf4f4f5,
    panel: 0xffffff,
    raised: 0xe9eaed,
    deep: 0xffffff,
    line: 0xd5d7dc,
    text: 0x1d1e21,
    dim_text: 0x61646d,
    accent: 0x1767cf,
    selection: 0xd6e6fb,
    warning: 0x9a5d00,
    error: 0xc62f27,
};

const CORNER: CornerRadius = CornerRadius::same(6);

/// Sets up fonts and both themes. Call once at start-up.
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_visuals_of(Theme::Dark, visuals(&DARK, Visuals::dark()));
    ctx.set_visuals_of(Theme::Light, visuals(&LIGHT, Visuals::light()));
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(13.5));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
        style.text_styles.insert(TextStyle::Heading, FontId::proportional(16.0));
        style.text_styles.insert(TextStyle::Monospace, FontId::monospace(13.0));
        style.spacing.button_padding = Vec2::new(8.0, 4.0);
        style.spacing.item_spacing = Vec2::new(6.0, 4.0);
        style.spacing.interact_size.y = 24.0;
    });
}

/// Switches between dark and light. egui remembers the choice.
pub fn toggle(ctx: &egui::Context) {
    let other = if ctx.theme() == Theme::Dark { Theme::Light } else { Theme::Dark };
    ctx.set_theme(other);
}

/// egui's built-in fonts, with the system's own in front where we know
/// them. They're read from the user's Windows, not shipped with the app;
/// elsewhere (or if missing) the built-in ones are used.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let folder = std::env::var_os("WINDIR").map(|windows| std::path::PathBuf::from(windows).join("Fonts"));
    // Consolas sits high in its line; the last number moves it down (as a
    // share of the text size) to line up with Segoe UI beside it.
    let system_fonts =
        [(FontFamily::Proportional, "segoeui.ttf", 0.0), (FontFamily::Monospace, "consola.ttf", 0.14)];
    for (family, file, move_down) in system_fonts {
        let Some(bytes) = folder.as_ref().and_then(|folder| std::fs::read(folder.join(file)).ok()) else { continue };
        let tweak = FontTweak { y_offset_factor: move_down, ..Default::default() };
        fonts.font_data.insert(file.to_string(), Arc::new(FontData::from_owned(bytes).tweak(tweak)));
        // In front; the built-in ones stay behind it for missing symbols.
        fonts.families.entry(family).or_default().insert(0, file.to_string());
    }
    fonts
}

fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

fn visuals(colours: &Colours, mut visuals: Visuals) -> Visuals {
    let line = Stroke::new(1.0, rgb(colours.line));
    let text = Stroke::new(1.0, rgb(colours.text));

    visuals.panel_fill = rgb(colours.panel);
    visuals.window_fill = rgb(colours.panel);
    visuals.window_stroke = line;
    visuals.faint_bg_color = rgb(colours.background);
    visuals.extreme_bg_color = rgb(colours.deep);
    visuals.weak_text_color = Some(rgb(colours.dim_text));
    visuals.hyperlink_color = rgb(colours.accent);
    visuals.warn_fg_color = rgb(colours.warning);
    visuals.error_fg_color = rgb(colours.error);
    visuals.selection.bg_fill = rgb(colours.selection);
    visuals.selection.stroke = text;
    visuals.window_corner_radius = CORNER;
    visuals.menu_corner_radius = CORNER;

    let widgets = &mut visuals.widgets;
    for widget in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.corner_radius = CORNER;
        widget.fg_stroke = text;
        widget.bg_stroke = Stroke::NONE;
        widget.bg_fill = rgb(colours.raised);
        widget.weak_bg_fill = rgb(colours.raised);
        // Widgets keep their size under the mouse, so nothing jiggles.
        widget.expansion = 0.0;
    }
    widgets.noninteractive.bg_stroke = line;
    widgets.noninteractive.bg_fill = rgb(colours.panel);
    let accent_line = Stroke::new(1.0, rgb(colours.accent));
    widgets.hovered.bg_stroke = accent_line;
    widgets.active.bg_stroke = accent_line;
    visuals
}

/// The main colour, for the Run button and the active tab.
pub fn accent(visuals: &Visuals) -> Color32 {
    visuals.hyperlink_color
}

/// Text and icons on top of the accent colour.
pub fn on_accent(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode { rgb(0x0c1726) } else { Color32::WHITE }
}

/// Green for "passed".
pub fn success(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode { rgb(0x5fcf80) } else { rgb(0x18803a) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast ratio of two colours, 1 (same) to 21 (black on white).
    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |colour: Color32| {
            let [r, g, b, _] = egui::Rgba::from(colour).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn text_is_readable_in_both_themes() {
        for visuals in [visuals(&DARK, Visuals::dark()), visuals(&LIGHT, Visuals::light())] {
            let panel = visuals.panel_fill;
            let texts = [
                visuals.text_color(),
                visuals.weak_text_color(),
                visuals.warn_fg_color,
                visuals.error_fg_color,
                success(&visuals),
            ];
            for text in texts {
                assert!(contrast(text, panel) >= 4.5, "{text:?} on {panel:?}");
            }
            assert!(contrast(on_accent(&visuals), accent(&visuals)) >= 4.5);
            assert!(contrast(visuals.text_color(), visuals.selection.bg_fill) >= 4.5);
        }
    }
}
