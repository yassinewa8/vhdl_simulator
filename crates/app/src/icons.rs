//! Small line icons, and the buttons that carry them.
//!
//! Icons are drawn as lines on a 16 x 16 grid rather than taken from a
//! font: nothing to license, and sharp at every screen scale.

use eframe::egui::{self, Color32, Pos2, Rect, Response, Sense, Shape, Stroke, TextStyle, Ui, Vec2, Widget, WidgetInfo, WidgetType};

use crate::theme;

const ICON_SIZE: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Menu,
    Run,
    RunAll,
    Stop,
    Settings,
    Build,
    Theme,
    Files,
    Design,
    Signals,
    Tests,
    Libraries,
    Undo,
    Redo,
    Fit,
    ZoomIn,
    ZoomOut,
    PreviousEdge,
    NextEdge,
    Previous,
    Next,
    Reload,
    Picture,
}

type Line = &'static [(f32, f32)];

impl Icon {
    /// The icon's lines, as points on the 16 x 16 grid.
    fn lines(self) -> &'static [Line] {
        match self {
            Icon::Menu => &[&[(2.0, 4.0), (14.0, 4.0)], &[(2.0, 8.0), (14.0, 8.0)], &[(2.0, 12.0), (14.0, 12.0)]],
            Icon::Run => &[&[(4.0, 3.0), (13.0, 8.0), (4.0, 13.0)]],
            Icon::RunAll => &[
                &[(2.0, 3.0), (7.0, 8.0), (2.0, 13.0), (2.0, 3.0)],
                &[(9.0, 3.0), (14.0, 8.0), (9.0, 13.0), (9.0, 3.0)],
            ],
            // Two sliders.
            Icon::Settings => &[
                &[(2.0, 5.0), (14.0, 5.0)],
                &[(10.5, 2.5), (10.5, 7.5)],
                &[(2.0, 11.0), (14.0, 11.0)],
                &[(5.5, 8.5), (5.5, 13.5)],
            ],
            Icon::Stop => &[&[(4.0, 4.0), (12.0, 4.0), (12.0, 12.0), (4.0, 12.0)]],
            // A hammer.
            Icon::Build => &[
                &[(3.0, 13.0), (9.0, 7.0)],
                &[(6.5, 4.5), (8.5, 2.5), (13.5, 7.5), (11.5, 9.5), (6.5, 4.5)],
            ],
            // Drawn as a half-filled circle in `paint`.
            Icon::Theme => &[],
            Icon::Files => &[
                &[(4.0, 2.0), (9.0, 2.0), (12.0, 5.0), (12.0, 14.0), (4.0, 14.0), (4.0, 2.0)],
                &[(9.0, 2.0), (9.0, 5.0), (12.0, 5.0)],
            ],
            // One block above two.
            Icon::Design => &[
                &[(6.0, 2.0), (10.0, 2.0), (10.0, 5.0), (6.0, 5.0), (6.0, 2.0)],
                &[(2.0, 11.0), (6.0, 11.0), (6.0, 14.0), (2.0, 14.0), (2.0, 11.0)],
                &[(10.0, 11.0), (14.0, 11.0), (14.0, 14.0), (10.0, 14.0), (10.0, 11.0)],
                &[(8.0, 5.0), (8.0, 8.0)],
                &[(4.0, 11.0), (4.0, 8.0), (12.0, 8.0), (12.0, 11.0)],
            ],
            Icon::Signals => &[&[
                (1.0, 11.0),
                (4.0, 11.0),
                (4.0, 5.0),
                (8.0, 5.0),
                (8.0, 11.0),
                (12.0, 11.0),
                (12.0, 5.0),
                (15.0, 5.0),
            ]],
            Icon::Tests => &[&[(3.0, 8.0), (6.0, 11.0), (13.0, 4.0)]],
            // Books on a shelf.
            Icon::Libraries => &[&[(3.0, 2.0), (3.0, 14.0)], &[(7.0, 2.0), (7.0, 14.0)], &[(10.0, 3.0), (13.0, 14.0)]],
            // An arrow back over a hook, and its mirror image.
            Icon::Undo => &[
                &[(6.0, 3.5), (3.0, 6.5), (6.0, 9.5)],
                &[(3.0, 6.5), (9.5, 6.5), (11.7, 7.4), (12.6, 9.6), (11.7, 11.8), (9.5, 12.7), (7.0, 12.7)],
            ],
            Icon::Redo => &[
                &[(10.0, 3.5), (13.0, 6.5), (10.0, 9.5)],
                &[(13.0, 6.5), (6.5, 6.5), (4.3, 7.4), (3.4, 9.6), (4.3, 11.8), (6.5, 12.7), (9.0, 12.7)],
            ],
            // The four corners of a frame.
            Icon::Fit => &[
                &[(2.0, 5.5), (2.0, 2.0), (5.5, 2.0)],
                &[(10.5, 2.0), (14.0, 2.0), (14.0, 5.5)],
                &[(14.0, 10.5), (14.0, 14.0), (10.5, 14.0)],
                &[(5.5, 14.0), (2.0, 14.0), (2.0, 10.5)],
            ],
            Icon::ZoomIn => &[&[(8.0, 3.0), (8.0, 13.0)], &[(3.0, 8.0), (13.0, 8.0)]],
            Icon::ZoomOut => &[&[(3.0, 8.0), (13.0, 8.0)]],
            // An arrowhead against a wall.
            Icon::PreviousEdge => &[&[(11.0, 3.5), (6.5, 8.0), (11.0, 12.5)], &[(3.5, 3.0), (3.5, 13.0)]],
            Icon::NextEdge => &[&[(5.0, 3.5), (9.5, 8.0), (5.0, 12.5)], &[(12.5, 3.0), (12.5, 13.0)]],
            Icon::Previous => &[&[(10.0, 3.5), (5.5, 8.0), (10.0, 12.5)]],
            Icon::Next => &[&[(6.0, 3.5), (10.5, 8.0), (6.0, 12.5)]],
            // A framed landscape.
            Icon::Picture => &[
                &[(2.0, 3.0), (14.0, 3.0), (14.0, 13.0), (2.0, 13.0), (2.0, 3.0)],
                &[(2.5, 11.5), (6.0, 7.5), (8.5, 10.0), (10.5, 8.0), (13.5, 11.0)],
            ],
            // Most of a circle, with an arrowhead at its end.
            Icon::Reload => &[
                &[(12.6, 5.4), (10.5, 3.6), (8.0, 3.0), (5.0, 4.0), (3.2, 6.6), (3.2, 9.4), (5.0, 12.0), (8.0, 13.0), (11.0, 12.0), (12.8, 9.4)],
                &[(13.0, 2.0), (13.0, 5.6), (9.4, 5.6)],
            ],
        }
    }

    /// Draws the icon filling `area` (a square).
    pub fn paint(self, painter: &egui::Painter, area: Rect, colour: Color32) {
        let scale = area.width() / ICON_SIZE;
        let place = |&(x, y): &(f32, f32)| area.min + Vec2::new(x, y) * scale;
        let stroke = Stroke::new(1.5 * scale, colour);
        match self {
            // Solid shapes read better for the two main buttons.
            Icon::Run | Icon::Stop => {
                let points: Vec<Pos2> = self.lines()[0].iter().map(place).collect();
                painter.add(Shape::convex_polygon(points, colour, Stroke::NONE));
            }
            Icon::Theme => {
                let radius = 5.5 * scale;
                painter.circle_stroke(area.center(), radius, stroke);
                let half = area.intersect(Rect::everything_right_of(area.center().x));
                painter.with_clip_rect(half.intersect(painter.clip_rect())).circle_filled(area.center(), radius, colour);
            }
            _ => {
                for line in self.lines() {
                    painter.add(Shape::line(line.iter().map(place).collect(), stroke));
                }
            }
        }
    }
}

/// A toolbar button: an icon, with or without a label. It has no
/// background until the mouse is over it, except the primary button (Run).
pub struct IconButton<'a> {
    icon: Icon,
    /// Also what screen readers and the GUI test scripts call the button.
    name: &'a str,
    show_name: bool,
    primary: bool,
}

impl<'a> IconButton<'a> {
    pub fn new(icon: Icon, name: &'a str) -> IconButton<'a> {
        IconButton { icon, name, show_name: true, primary: false }
    }

    pub fn icon_only(mut self) -> Self {
        self.show_name = false;
        self
    }

    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }
}

impl Widget for IconButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        const HEIGHT: f32 = 30.0;
        const GAP: f32 = 6.0;
        let padding = if self.show_name { 10.0 } else { 7.0 };
        let galley = self.show_name.then(|| {
            let font = TextStyle::Button.resolve(ui.style());
            ui.painter().layout_no_wrap(self.name.to_string(), font, Color32::PLACEHOLDER)
        });
        let label_width = galley.as_ref().map_or(0.0, |galley| GAP + galley.size().x);
        let size = Vec2::new(padding * 2.0 + ICON_SIZE + label_width, HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, self.name));

        let visuals = ui.visuals();
        let pointed_at = response.hovered() || response.has_focus();
        let (fill, colour) = if self.primary {
            let accent = theme::accent(visuals);
            let fill = if pointed_at { accent.gamma_multiply(0.88) } else { accent };
            (fill, theme::on_accent(visuals))
        } else if pointed_at {
            (visuals.widgets.hovered.weak_bg_fill, visuals.text_color())
        } else {
            (Color32::TRANSPARENT, visuals.text_color())
        };
        let painter = ui.painter();
        painter.rect_filled(rect, visuals.widgets.inactive.corner_radius, fill);
        let icon_centre = Pos2::new(rect.left() + padding + ICON_SIZE / 2.0, rect.center().y);
        self.icon.paint(painter, Rect::from_center_size(icon_centre, Vec2::splat(ICON_SIZE)), colour);
        if let Some(galley) = galley {
            let left = icon_centre.x + ICON_SIZE / 2.0 + GAP;
            painter.galley(Pos2::new(left, rect.center().y - galley.size().y / 2.0), galley, colour);
        }
        response
    }
}

/// A button on the strip at the far left: icon above a small label.
pub fn rail_button(ui: &mut Ui, icon: Icon, name: &str, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, name));
    let visuals = ui.visuals();
    let fill = if selected {
        visuals.selection.bg_fill
    } else if response.hovered() || response.has_focus() {
        visuals.widgets.hovered.weak_bg_fill
    } else {
        Color32::TRANSPARENT
    };
    let colour = if selected { visuals.text_color() } else { visuals.weak_text_color() };
    let painter = ui.painter();
    painter.rect_filled(rect, visuals.widgets.inactive.corner_radius, fill);
    let icon_centre = Pos2::new(rect.center().x, rect.top() + 17.0);
    icon.paint(painter, Rect::from_center_size(icon_centre, Vec2::splat(19.0)), colour);
    let font = TextStyle::Small.resolve(ui.style());
    painter.text(Pos2::new(rect.center().x, rect.bottom() - 6.0), egui::Align2::CENTER_BOTTOM, name, font, colour);
    response
}

/// What happened to a tab this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabAction {
    Show,
    Close,
}

/// One tab above the main area. The active one has a line on top and the
/// background of what's below it. With `closable`, a `×` (or a middle
/// click) closes it.
pub fn tab(ui: &mut Ui, title: &str, hover: &str, selected: bool, closable: bool) -> Option<TabAction> {
    const PADDING: f32 = 14.0;
    const CLOSE_SIZE: f32 = 18.0;
    let font = TextStyle::Button.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(title.to_string(), font.clone(), Color32::PLACEHOLDER);
    let close_width = if closable { CLOSE_SIZE + 4.0 } else { 0.0 };
    let size = Vec2::new(PADDING * 2.0 + galley.size().x + close_width, ui.available_height());
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, title));

    let close_centre = Pos2::new(rect.right() - PADDING + 4.0 - CLOSE_SIZE / 2.0, rect.center().y);
    let close_rect = Rect::from_center_size(close_centre, Vec2::splat(CLOSE_SIZE));
    let close = closable.then(|| ui.interact(close_rect, response.id.with("close"), Sense::click()));
    if let Some(close) = &close {
        close.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("Close {title}")));
    }

    let visuals = ui.visuals();
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, 0.0, visuals.faint_bg_color);
        let top = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 2.0));
        painter.rect_filled(top, 0.0, theme::accent(visuals));
    } else if response.hovered() {
        painter.rect_filled(rect, 0.0, visuals.widgets.hovered.weak_bg_fill);
    }
    painter.vline(rect.right(), rect.y_range(), visuals.widgets.noninteractive.bg_stroke);
    let colour = if selected { visuals.text_color() } else { visuals.weak_text_color() };
    painter.galley(Pos2::new(rect.left() + PADDING, rect.center().y - galley.size().y / 2.0), galley, colour);
    if let Some(close) = &close {
        if close.hovered() {
            painter.rect_filled(close_rect, 4.0, visuals.widgets.active.weak_bg_fill);
        }
        painter.text(close_centre, egui::Align2::CENTER_CENTER, "×", font, colour);
    }

    let closed = close.is_some_and(|close| close.clicked()) || (closable && response.middle_clicked());
    let shown = response.on_hover_text(hover).clicked();
    if closed {
        Some(TabAction::Close)
    } else if shown {
        Some(TabAction::Show)
    } else {
        None
    }
}
