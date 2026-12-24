//! Drawing the Waves tab: the names column, the time ruler and the waves
//! themselves; and the signal tree shown in the sidebar.
//!
//! The wave area is painted by hand (lines and shapes), one row per
//! signal, and only for the rows and times on screen. For each row it asks
//! the wave crate for a per-pixel summary, so drawing costs the same
//! whether a signal has ten changes or ten million.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use studio_core::{Radix, SimTime, Value, format_value};
use wave::{Bucket, PortDirection, ScopeId, ScopeInfo, ScopeKind, SignalId, SignalKind, Waveform};

use crate::analog::Scale;
use crate::icons::{Icon, IconButton};
use crate::cursors::{CursorLine, Cursors, frequency_text, line_to_grab, snap};
use crate::row_layout::RowLayout;
use crate::session::LogStyle;
use crate::state::{AppState, MainTab, MessageTab};
use crate::timeline::Timeline;
use crate::wave_list::{Drop, RowKind, RowRef};
use crate::wave_state::{ColumnEdge, ColumnWidths, DisplayedSignal, MAX_FILTER_RESULTS, TreePick, WaveState};
use crate::wave_style::{Level, Look, Palette, Style, WaveColour, level_of, style_of};

/// How many elements of a big array the signal tree shows together.
const TREE_PAGE: usize = 256;
/// Room for the port/signal mark before each name.
const ICON_WIDTH: f32 = 16.0;
/// A click this close (in pixels) to an edge puts the cursor on the edge.
const SNAP_PIXELS: f32 = 6.0;
/// Pressing this close (in pixels) to a cursor or marker grabs it.
const GRAB_PIXELS: f32 = 5.0;
const SCROLL_BAR_WIDTH: f32 = 10.0;
const RULER_HEIGHT: f32 = 24.0;
const ROW_HEIGHT: f32 = 24.0;
/// An analog row is three digital rows tall.
const ANALOG_ROW_HEIGHT: f32 = 72.0;
/// How far signals inside a group are indented in the names column.
const GROUP_INDENT: f32 = 14.0;
/// Space above and below a wave inside its row.
const ROW_PADDING: f32 = 4.0;
/// Ruler labels are at least this many pixels apart.
const TICK_SPACING: f32 = 90.0;
/// How many pixels the waves move per pixel of mouse-wheel scrolling.
const PAN_PER_SCROLL_PIXEL: f32 = 1.0;

/// Draws the Waves tab.
pub fn waves_tab(ui: &mut egui::Ui, state: &mut AppState) {
    let wake = waker(ui.ctx());

    toolbar(ui, &mut state.waves);
    ui.separator();

    if state.waves.wave.is_none() {
        empty_message(ui, &state.waves);
        return;
    }

    let dropped = wave_canvas(ui, &mut state.waves);
    save_picture(ui, state);
    if let Some(picked) = dropped {
        state.waves.add_picked(&picked, wake);
    }
    state.waves.track_edits(ui.ctx().text_edit_focused());
    if let Some(path) = state.waves.go_to_declaration.take() {
        state.go_to_declaration(&path);
    }
}

/// The Signals view of the sidebar: a search box over the signal tree.
pub fn signals_panel(ui: &mut egui::Ui, state: &mut AppState) {
    if state.waves.wave.is_none() {
        ui.weak("Run a testbench or open a waveform to see its signals.");
        return;
    }
    let mut to_add: Vec<TreePick> = Vec::new();
    ui.add(
        egui::TextEdit::singleline(&mut state.waves.tree_filter)
            .hint_text("Search signals")
            .desired_width(f32::INFINITY),
    );
    if state.waves.tree_filter.trim().is_empty() {
        if let Some(wave) = &state.waves.wave {
            signal_tree(ui, wave, &mut state.waves.tree_selection, &mut to_add);
        }
    } else {
        let matches = state.waves.filtered_signals().to_vec();
        if let Some(wave) = &state.waves.wave {
            search_results(ui, wave, &matches, &mut state.waves.tree_selection, &mut to_add);
        }
    }
    if !to_add.is_empty() {
        for picked in &to_add {
            state.waves.add_picked(picked, waker(ui.ctx()));
        }
        // Added while a source file was showing: show where it went.
        state.tab = MainTab::Waves;
    }
}

/// The main cursor: yellow, darker on a light background.
fn primary_cursor(visuals: &egui::Visuals) -> Color32 {
    if visuals.dark_mode { Color32::from_rgb(0xff, 0xd7, 0x40) } else { Color32::from_rgb(0x8a, 0x65, 0x00) }
}

/// The second cursor: cyan, darker on a light background.
fn secondary_cursor(visuals: &egui::Visuals) -> Color32 {
    if visuals.dark_mode { Color32::from_rgb(0x40, 0xc8, 0xe0) } else { Color32::from_rgb(0x00, 0x74, 0x8c) }
}

/// Where the wave canvas's position is kept between frames.
fn canvas_id() -> egui::Id {
    egui::Id::new("wave canvas")
}

/// When the screenshot asked for by "Save image…" arrives: cuts out the
/// wave view and saves it as a PNG, saying so in Output.
fn save_picture(ui: &egui::Ui, state: &mut AppState) {
    if state.waves.picture_file.is_none() {
        return;
    }
    let screenshot = ui.input(|input| {
        input.events.iter().find_map(|event| match event {
            egui::Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        })
    });
    let Some(screenshot) = screenshot else {
        // The screenshot comes back in a later frame; keep frames coming
        // until it does (an idle window wouldn't draw any).
        ui.ctx().request_repaint();
        return;
    };
    let Some(file) = state.waves.picture_file.take() else { return };

    // The canvas, in screen points, kept inside the screenshot.
    let scale = ui.ctx().pixels_per_point();
    let whole = Rect::from_min_size(
        Pos2::ZERO,
        Vec2::new(screenshot.size[0] as f32, screenshot.size[1] as f32) / scale,
    );
    let area = ui.ctx().data(|data| data.get_temp::<Rect>(canvas_id())).unwrap_or(whole).intersect(whole);
    let picture = screenshot.region(&area, Some(scale));
    let pixels: Vec<u8> = picture.pixels.iter().flat_map(|colour| colour.to_array()).collect();
    let (width, height) = (picture.size[0] as u32, picture.size[1] as u32);
    match crate::png_export::save_png(&file, width, height, &pixels) {
        Ok(()) => state.session.note(&format!("Saved a picture of the waves to {}", file.display()), LogStyle::Note),
        Err(error) => {
            state.session.note(&format!("Couldn't save {}: {error}", file.display()), LogStyle::Error);
            state.show_messages(MessageTab::Output);
        }
    }
}

fn waker(ctx: &egui::Context) -> impl Fn() + Clone + Send + Sync + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

/// The row of tools above the waves. With several signals selected, the
/// part that works on one signal makes way for what can be done to all.
fn toolbar(ui: &mut egui::Ui, waves: &mut WaveState) {
    // Wraps onto a second line in a narrow window, rather than cutting
    // tools off.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let has_wave = waves.wave.is_some();
        if tool(ui, waves.can_undo(), Icon::Undo, "Undo", "Undo the last change to the signal list (Ctrl+Z)") {
            waves.undo();
        }
        if tool(ui, waves.can_redo(), Icon::Redo, "Redo", "Redo (Ctrl+Y)") {
            waves.redo();
        }
        ui.separator();
        if tool(ui, has_wave, Icon::Fit, "Fit", "Show the whole run (F)") {
            waves.needs_fit = true;
        }
        if tool(ui, has_wave, Icon::ZoomIn, "Zoom in", "Zoom in (+, or Ctrl+wheel over the waves)") {
            waves.zoom_request = Some(2.0);
        }
        if tool(ui, has_wave, Icon::ZoomOut, "Zoom out", "Zoom out (−, or Ctrl+wheel over the waves)") {
            waves.zoom_request = Some(0.5);
        }
        ui.separator();
        let count = waves.selected_signals().len();
        if count > 1 {
            // Instead of the file tools too, so the row doesn't grow (and
            // the waves don't move) when a second signal is selected.
            selection_tools(ui, waves, count);
        } else {
            navigation_tools(ui, waves);
            ui.separator();
            file_tools(ui, waves);
        }
    });
}

/// An icon button; true when clicked.
fn tool(ui: &mut egui::Ui, enabled: bool, icon: Icon, name: &str, hint: &str) -> bool {
    ui.add_enabled(enabled, IconButton::new(icon, name).icon_only())
        .on_hover_text(hint)
        .on_disabled_hover_text(hint)
        .clicked()
}

/// What can be done to several selected signals at once.
fn selection_tools(ui: &mut egui::Ui, waves: &mut WaveState, count: usize) {
    // Tinted, so it's clear these tools act on the selection.
    let tint = egui::Frame::new()
        .fill(ui.visuals().selection.bg_fill)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(6, 1));
    tint.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.strong(format!("{count} signals"));
            ui.menu_button("Radix", |ui| radix_choices(ui, waves));
            ui.menu_button("Colour", |ui| colour_choices(ui, waves));
            ui.menu_button("Display", |ui| {
                if ui.button("Digital").clicked() {
                    waves.set_analog(false);
                    ui.close();
                }
                if ui.button("Analog").on_hover_text("Draw buses and reals as line graphs").clicked() {
                    waves.set_analog(true);
                    ui.close();
                }
            });
            if ui.button("Group").on_hover_text("Ctrl+G").clicked() {
                waves.group_selection();
            }
            if ui.button("Remove").on_hover_text("Delete").clicked() {
                waves.remove_selection();
            }
            if ui.button("Deselect").on_hover_text("Esc").clicked() {
                waves.select_only(None);
            }
        });
    });
}

/// Sets the radix of the selected signals. The one they all have now, if
/// they agree, is marked.
fn radix_choices(ui: &mut egui::Ui, waves: &mut WaveState) {
    let ids = waves.selected_signals();
    let now: Vec<Radix> =
        waves.list.signals().filter(|s| ids.contains(&s.id) && !s.is_bit).map(|signal| signal.radix).collect();
    for radix in Radix::ALL {
        let marked = !now.is_empty() && now.iter().all(|&r| r == radix);
        if ui.radio(marked, radix.name()).clicked() {
            waves.set_radix(radix);
            ui.close();
        }
    }
}

/// Sets the colour of the selected signals.
fn colour_choices(ui: &mut egui::Ui, waves: &mut WaveState) {
    let ids = waves.selected_signals();
    let now: Vec<WaveColour> = waves.list.signals().filter(|s| ids.contains(&s.id)).map(|signal| signal.colour).collect();
    let dark = ui.visuals().dark_mode;
    for colour in WaveColour::ALL {
        let marked = !now.is_empty() && now.iter().all(|&c| c == colour);
        let shown = colour.colour(dark).unwrap_or(Palette::for_theme(dark).strong);
        if ui.radio(marked, RichText::new(colour.name()).color(shown)).clicked() {
            waves.set_colour(colour);
            ui.close();
        }
    }
}

/// Stepping between edges, finding values, and the radix of the selected
/// signal.
fn navigation_tools(ui: &mut egui::Ui, waves: &mut WaveState) {
    let signal = waves.selected.and_then(|row| waves.list.signal(row));
    let selected = signal.is_some();
    let radix = signal.filter(|signal| !signal.is_bit && waves.is_numeric(signal.id)).map(|signal| signal.radix);
    let needs_signal = |hint: &str| if selected { hint.to_string() } else { "Select a signal first (click its row)".to_string() };

    let hint = needs_signal("To the selected signal's previous change (Left arrow)");
    if tool(ui, selected, Icon::PreviousEdge, "Previous edge", &hint) {
        let _ = waves.step_edge(false);
    }
    let hint = needs_signal("To the selected signal's next change (Right arrow)");
    if tool(ui, selected, Icon::NextEdge, "Next edge", &hint) {
        let _ = waves.step_edge(true);
    }
    ui.add_space(4.0);
    let field = ui
        .add_enabled(
            selected,
            egui::TextEdit::singleline(&mut waves.find_text)
                .hint_text(if selected { "Find value" } else { "Select a signal" })
                .margin(egui::Margin::symmetric(8, 5))
                .desired_width(100.0),
        )
        .on_hover_text(
            "A value of the selected signal, in its radix (A5 on a hex bus), or with a prefix \
             (0x1F, 0b0101), a letter for every bit (X, U, Z), or an enum name (idle). Enter finds the next.",
        );
    let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if tool(ui, selected, Icon::Previous, "Find previous", &needs_signal("Previous time it has this value")) {
        let _ = waves.find_value(false);
    }
    if tool(ui, selected, Icon::Next, "Find next", &needs_signal("Next time it has this value (Enter)")) || (entered && selected) {
        let _ = waves.find_value(true);
    }
    if entered {
        // Enter again finds the one after.
        field.request_focus();
    }
    if let Some(radix) = radix {
        ui.menu_button(radix.name(), |ui| radix_choices(ui, waves)).response.on_hover_text("Radix of the selected signal");
    }
    if let Some(message) = &waves.find_message {
        ui.colored_label(ui.visuals().warn_fg_color, message);
    }
}

/// Reload and Save image, and what's going on with the file.
fn file_tools(ui: &mut egui::Ui, waves: &mut WaveState) {
    let has_wave = waves.wave.is_some();
    let hint = "Read the file again, keeping signals, zoom and cursors (happens by itself when it changes)";
    if tool(ui, has_wave, Icon::Reload, "Reload", hint) {
        waves.reload(waker(ui.ctx()));
    }
    let hint = "Save image: the names, values and waves as they are on screen, as a PNG picture";
    if tool(ui, has_wave && waves.picture_file.is_none(), Icon::Picture, "Save image", hint) {
        ask_for_picture_file(ui.ctx(), waves);
    }
    if waves.is_opening() {
        ui.spinner();
        ui.label("Opening…");
    }
    if let Some((done, total)) = waves.loading_progress() {
        ui.spinner();
        ui.label(format!("Loading signals {done}/{total}"));
    }
    if !waves.missing_signals.is_empty() {
        let count = waves.missing_signals.len();
        ui.colored_label(ui.visuals().warn_fg_color, format!("{count} saved signal(s) not in this waveform"))
            .on_hover_text(waves.missing_signals.join("\n"));
    }
}

/// Asks where to save a picture of the waves, then asks egui for the
/// screenshot, which arrives in a later frame (see `save_picture`).
fn ask_for_picture_file(ctx: &egui::Context, waves: &mut WaveState) {
    let suggested = waves
        .path()
        .and_then(|path| path.file_stem().map(|stem| format!("{}.png", stem.to_string_lossy())))
        .unwrap_or_else(|| "waves.png".to_string());
    if let Some(file) = rfd::FileDialog::new()
        .set_title("Save the wave view as a picture")
        .add_filter("PNG picture", &["png"])
        .set_file_name(suggested)
        .save_file()
    {
        waves.picture_file = Some(file);
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
    }
}

fn empty_message(ui: &mut egui::Ui, waves: &WaveState) {
    ui.add_space(20.0);
    if let Some(error) = &waves.error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    } else if !waves.is_opening() {
        ui.label("Run a testbench to see its waveform here, or open one from the menu at the top left (or drop a .fst/.vcd file on the window).");
    }
}

/// The tree of scopes and signals. Double-click a signal (or drag it onto
/// the waves) to add it; Ctrl/Shift+click selects several to drag
/// together; drag an instance, or right-click it, to add all its signals.
fn signal_tree(ui: &mut egui::Ui, wave: &Waveform, selection: &mut Vec<SignalId>, to_add: &mut Vec<TreePick>) {
    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        // Instances (the testbench) start expanded; packages, which
        // libraries like UVVM add many of, start collapsed.
        for scope in wave.top_scopes() {
            let open = wave.scope(scope).kind == ScopeKind::Instance;
            scope_node(ui, wave, scope, open, selection, to_add);
        }
    });
}

/// Signals matching the search box, each with its path for context.
fn search_results(
    ui: &mut egui::Ui,
    wave: &Waveform,
    matches: &[SignalId],
    selection: &mut Vec<SignalId>,
    to_add: &mut Vec<TreePick>,
) {
    if matches.is_empty() {
        ui.weak("No matching signals. Large arrays aren't recorded: see \"Arrays up to\" in the testbench's settings.");
        return;
    }
    if matches.len() >= MAX_FILTER_RESULTS {
        ui.weak(format!("Showing the first {MAX_FILTER_RESULTS} matches"));
    }
    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        for &id in matches {
            signal_entry(ui, wave, id, matches, selection, to_add);
            ui.weak(wave.signal(id).path);
        }
    });
}

fn scope_node(
    ui: &mut egui::Ui,
    wave: &Waveform,
    id: ScopeId,
    open: bool,
    selection: &mut Vec<SignalId>,
    to_add: &mut Vec<TreePick>,
) {
    let scope = wave.scope(id);
    // The body is only built while the scope is expanded, so huge designs
    // cost nothing until opened.
    let is_array = scope.kind == ScopeKind::Array;
    let title = if is_array { array_title(wave, &scope) } else { scope.name.clone() };
    let response = egui::CollapsingHeader::new(title)
        .id_salt(&scope.path)
        .default_open(open)
        .show(ui, |ui| {
            for &child in &scope.scopes {
                scope_node(ui, wave, child, false, selection, to_add);
            }
            if scope.signals.len() <= TREE_PAGE {
                for &signal in &scope.signals {
                    signal_entry(ui, wave, signal, &scope.signals, selection, to_add);
                }
            } else {
                signal_pages(ui, wave, &scope.signals, selection, to_add);
            }
        });
    // Dragging the instance itself brings all its ports and signals (not
    // those of the instances inside it); a record or array brings all of it.
    let (picked, text) = match scope.kind {
        ScopeKind::Array => (TreePick::Group(id), "Add the whole array"),
        ScopeKind::Record => (TreePick::Group(id), "Add the whole record"),
        _ => (TreePick::Instance(id), "Add all its signals"),
    };
    let has_signals = matches!(picked, TreePick::Group(_)) || !scope.signals.is_empty() || !wave.records_in(id).is_empty();
    if has_signals {
        let header = response.header_response.interact(Sense::click_and_drag());
        header.dnd_set_drag_payload(picked.clone());
        if header.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
    }
    response.header_response.context_menu(|ui| {
        if ui.add_enabled(has_signals, egui::Button::new(text)).clicked() {
            to_add.push(picked);
            ui.close();
        }
    });
}

/// An array's name with its first and last index: `mem (0 … 255)`.
fn array_title(wave: &Waveform, array: &ScopeInfo) -> String {
    let (signals, inner) = (&array.signals, &array.scopes);
    let signal_name = |id: &SignalId| wave.signal(*id).name;
    let inner_name = |id: &ScopeId| wave.scope(*id).name;
    let first = signals.first().map(signal_name).or_else(|| inner.first().map(inner_name));
    let last = signals.last().map(signal_name).or_else(|| inner.last().map(inner_name));
    // The index is what's in the last brackets of `mem(255)`.
    let index = |name: Option<String>| Some(name?.strip_suffix(')')?.rsplit_once('(')?.1.to_string());
    match (index(first), index(last)) {
        (Some(first), Some(last)) => format!("{} ({first} … {last})", array.name),
        _ => array.name.clone(),
    }
}

/// A long list of signals (a big memory) as pages that open one by one:
/// drawing thousands of entries at once would make the window sluggish.
fn signal_pages(
    ui: &mut egui::Ui,
    wave: &Waveform,
    signals: &[SignalId],
    selection: &mut Vec<SignalId>,
    to_add: &mut Vec<TreePick>,
) {
    for page in signals.chunks(TREE_PAGE) {
        let (first, last) = (wave.signal(page[0]), wave.signal(page[page.len() - 1]));
        egui::CollapsingHeader::new(format!("{} … {}", first.name, last.name))
            .id_salt(&first.path)
            .show(ui, |ui| {
                for &signal in page {
                    signal_entry(ui, wave, signal, signals, selection, to_add);
                }
            });
    }
}

/// One signal in the tree. `siblings` are the signals listed with it, for
/// Shift+click ranges.
fn signal_entry(
    ui: &mut egui::Ui,
    wave: &Waveform,
    id: SignalId,
    siblings: &[SignalId],
    selection: &mut Vec<SignalId>,
    to_add: &mut Vec<TreePick>,
) {
    let info = wave.signal(id);
    let width = match info.kind {
        SignalKind::Logic { width } if width > 1 => format!(" [{}]", width),
        _ => String::new(),
    };
    let (icon, what) = direction_icon(info.direction);
    let hover = format!(
        "{}\n{what}, {}{}",
        info.path,
        info.vhdl_type.as_deref().unwrap_or("(type unknown)"),
        width
    );
    let label = format!("{icon} {}{width}", info.name);
    let selected = selection.contains(&id);
    // One widget that is both clickable (double-click adds) and draggable
    // (drop onto the waves adds). egui's `dnd_drag_source` puts a separate
    // drag-only widget on top, which swallows the double-click.
    let response = ui
        .selectable_label(selected, label)
        .interact(Sense::click_and_drag())
        .on_hover_text(hover);
    // Dragging one of the selected signals brings all of them.
    let dragged = if selected { selection.clone() } else { vec![id] };
    response.dnd_set_drag_payload(TreePick::Signals(dragged));
    if response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if response.clicked() {
        let modifiers = ui.input(|i| i.modifiers);
        select_in_tree(selection, id, siblings, modifiers.command, modifiers.shift);
    }
    if response.double_clicked() {
        to_add.push(TreePick::Signals(vec![id]));
    }
    response.context_menu(|ui| {
        // Of a selected signal: all the selected ones.
        let ids = if selected { selection.clone() } else { vec![id] };
        let text = if ids.len() == 1 { "Add to waves".to_string() } else { format!("Add {} signals to waves", ids.len()) };
        if ui.button(text).clicked() {
            to_add.push(TreePick::Signals(ids));
            ui.close();
        }
    });
}

/// Updates the tree selection for a click on `id`: Ctrl toggles it,
/// Shift selects the run from the last selected signal (among `siblings`),
/// a plain click selects just it.
fn select_in_tree(selection: &mut Vec<SignalId>, id: SignalId, siblings: &[SignalId], ctrl: bool, shift: bool) {
    let anchor = selection.last().and_then(|last| siblings.iter().position(|s| s == last));
    let here = siblings.iter().position(|&s| s == id);
    match (ctrl, shift, anchor, here) {
        (_, true, Some(from), Some(to)) => {
            let (low, high) = (from.min(to), from.max(to));
            for &signal in &siblings[low..=high] {
                if !selection.contains(&signal) {
                    selection.push(signal);
                }
            }
        }
        (true, _, _, _) => match selection.iter().position(|&s| s == id) {
            Some(at) => {
                selection.remove(at);
            }
            None => selection.push(id),
        },
        _ => *selection = vec![id],
    }
}

/// The mark shown before a signal's name, and what it means.
fn direction_icon(direction: PortDirection) -> (&'static str, &'static str) {
    match direction {
        // Emoji arrows: egui's built-in text font has no plain → or ←.
        PortDirection::In => ("➡", "input port"),
        PortDirection::Out => ("⬅", "output port"),
        PortDirection::InOut => ("↔", "inout port"),
        PortDirection::Signal => ("·", "signal"),
    }
}

/// The parts of the wave canvas, left to right.
struct Columns {
    names: Rect,
    values: Rect,
    waves: Rect,
}

impl Columns {
    fn of(rect: Rect, widths: ColumnWidths) -> Columns {
        let widths = widths.fitted(rect.width());
        let names_right = rect.left() + widths.names;
        let values_right = names_right + widths.values;
        Columns {
            names: Rect::from_min_max(rect.min, Pos2::new(names_right, rect.bottom())),
            values: Rect::from_min_max(Pos2::new(names_right, rect.top()), Pos2::new(values_right, rect.bottom())),
            waves: Rect::from_min_max(Pos2::new(values_right, rect.top()), rect.max),
        }
    }

    /// The column edge close enough to `x` to grab. Less far into the
    /// waves, so a cursor at time zero can still be grabbed.
    fn edge_at(&self, x: f32) -> Option<ColumnEdge> {
        if (-4.0..=4.0).contains(&(x - self.names.right())) {
            Some(ColumnEdge::Names)
        } else if (-4.0..=2.0).contains(&(x - self.values.right())) {
            Some(ColumnEdge::Values)
        } else {
            None
        }
    }
}

/// Dragging a column's right-hand edge changes its width; double-clicking
/// the names' edge fits the longest name. Returns true while the mouse is
/// busy with an edge, so nothing else reacts to it.
fn resize_columns(ui: &egui::Ui, response: &egui::Response, waves: &mut WaveState, columns: &Columns) -> bool {
    let hovered = response.hover_pos().and_then(|p| columns.edge_at(p.x)).filter(|_| waves.dragging.is_none());
    if response.drag_started_by(egui::PointerButton::Primary) {
        waves.column_drag = ui.input(|i| i.pointer.press_origin()).and_then(|p| columns.edge_at(p.x));
    }
    if let (Some(edge), Some(p)) = (waves.column_drag, response.interact_pointer_pos()) {
        let from_left = p.x - columns.names.left();
        let mut widths = ColumnWidths { names: columns.names.width(), values: columns.values.width() };
        match edge {
            ColumnEdge::Names => widths.names = from_left,
            ColumnEdge::Values => widths.values = from_left - widths.names,
        }
        waves.columns = widths.fitted(columns.waves.right() - columns.names.left());
    }
    if response.double_clicked() && hovered == Some(ColumnEdge::Names) {
        waves.columns.names = widest_name(ui, waves);
    }
    let busy = hovered.is_some() || waves.column_drag.is_some();
    if busy {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
    }
    if response.drag_stopped() {
        waves.column_drag = None;
    }
    busy
}

/// How wide the names column must be to show every name in full.
fn widest_name(ui: &egui::Ui, waves: &WaveState) -> f32 {
    let widest = waves.list.signals().map(|signal| {
        let text = ui.painter().layout_no_wrap(signal.label.clone(), FontId::proportional(14.0), Color32::WHITE);
        text.size().x
    });
    // Room for the mark, the deepest indent (a bit of a bus in a group)
    // and a little space.
    widest.fold(0.0, f32::max) + ICON_WIDTH + 2.0 * GROUP_INDENT + 14.0
}

/// A scroll bar at the right, when there are more rows than fit. Returns
/// how much width it takes.
fn row_scroll_bar(ui: &mut egui::Ui, waves: &mut WaveState, rect: Rect) -> f32 {
    let content = row_layout(waves).total();
    let track = Rect::from_min_max(Pos2::new(rect.right() - SCROLL_BAR_WIDTH, rect.top() + RULER_HEIGHT), rect.max);
    let furthest = (content - track.height()).max(0.0);
    waves.row_scroll = waves.row_scroll.clamp(0.0, furthest);
    if furthest == 0.0 || track.height() <= 0.0 {
        return 0.0;
    }
    let handle_height = (track.height() * track.height() / content).max(24.0).min(track.height());
    let travel = (track.height() - handle_height).max(1.0);
    let response = ui.interact(track, ui.id().with("wave rows scroll bar"), Sense::click_and_drag());
    if response.dragged() {
        waves.row_scroll += response.drag_delta().y * furthest / travel;
    } else if response.clicked()
        && let Some(p) = response.interact_pointer_pos()
    {
        waves.row_scroll = (p.y - track.top() - handle_height / 2.0) * furthest / travel;
    }
    waves.row_scroll = waves.row_scroll.clamp(0.0, furthest);
    let top = track.top() + waves.row_scroll / furthest * travel;
    let handle = Rect::from_min_size(Pos2::new(track.left() + 2.0, top), Vec2::new(SCROLL_BAR_WIDTH - 4.0, handle_height));
    let strength = if response.hovered() || response.dragged() { 0.8 } else { 0.45 };
    ui.painter().rect_filled(handle, 3.0, ui.visuals().weak_text_color().gamma_multiply(strength));
    SCROLL_BAR_WIDTH
}

/// The names column, values column, ruler and waves. Returns signals
/// dropped onto it.
fn wave_canvas(ui: &mut egui::Ui, waves: &mut WaveState) -> Option<TreePick> {
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    // Remembered for cutting the wave view out of a screenshot.
    ui.ctx().data_mut(|data| data.insert_temp(canvas_id(), rect));
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals().clone();
    let palette = Palette::for_theme(visuals.dark_mode);
    painter.rect_filled(rect, 0.0, visuals.extreme_bg_color);

    let bar_width = row_scroll_bar(ui, waves, rect);
    let rect = Rect::from_min_max(rect.min, Pos2::new(rect.right() - bar_width, rect.bottom()));
    let columns = Columns::of(rect, waves.columns);
    let width = columns.waves.width().max(1.0);
    if waves.needs_fit {
        if let Some(wave) = &waves.wave {
            waves.timeline.fit(wave.end_time(), width);
        }
        waves.needs_fit = false;
    }
    if let Some(factor) = waves.zoom_request.take() {
        waves.timeline.zoom(factor, width / 2.0);
    }
    if let Some(time) = waves.centre_request.take() {
        waves.timeline.centre_on(time, width);
    }
    if let Some(time) = waves.reveal_request.take() {
        let x = waves.timeline.x_of(time);
        if !(0.0..=width).contains(&x) {
            waves.timeline.centre_on(time, width);
        }
    }
    handle_mouse(ui, &response, waves, &columns);

    draw_ruler(&painter, &visuals, &waves.timeline, columns.waves);
    let rows_top = rect.top() + RULER_HEIGHT;
    let divider = Stroke::new(1.0, visuals.weak_text_color());
    painter.line_segment([Pos2::new(rect.left(), rows_top), Pos2::new(rect.right(), rows_top)], divider);
    for x in [columns.names.right(), columns.values.right()] {
        painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], divider);
    }
    for (column, title) in [(columns.names, "Name"), (columns.values, "At A")] {
        painter.with_clip_rect(column.intersect(rect)).text(
            Pos2::new(column.left() + 6.0, rect.top() + RULER_HEIGHT / 2.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(12.0),
            visuals.weak_text_color(),
        );
    }

    if waves.list.is_empty() {
        painter.text(
            Pos2::new(columns.waves.center().x, rows_top + 30.0),
            Align2::CENTER_TOP,
            "Double-click a signal in the Signals list, or drag it here",
            FontId::proportional(14.0),
            visuals.weak_text_color(),
        );
    }

    let wave = waves.wave.as_ref().expect("checked by the caller");
    let rows = waves.list.rows();
    let layout = row_layout(waves);
    // The first row not entirely scrolled away above.
    let first_row = (0..rows.len()).find(|&index| layout.top(index + 1) > waves.row_scroll).unwrap_or(rows.len());
    for (index, &row) in rows.iter().enumerate().skip(first_row) {
        let top = rows_top + layout.top(index) - waves.row_scroll;
        if top > rect.bottom() {
            break; // the rest are below the window
        }
        let height = layout.height(index);
        let row_rect = Rect::from_min_max(Pos2::new(rect.left(), top), Pos2::new(rect.right(), top + height));
        if waves.is_selected(row) {
            let strength = if waves.selected == Some(row) { 0.4 } else { 0.25 };
            painter.rect_filled(row_rect, 0.0, visuals.selection.bg_fill.gamma_multiply(strength));
        }
        match waves.list.kind(row) {
            Some(RowKind::Signal { signal, in_group }) => {
                let indent = if in_group { GROUP_INDENT } else { 0.0 };
                let name_colour = signal.colour.colour(visuals.dark_mode).unwrap_or(visuals.text_color());
                let names = painter.with_clip_rect(columns.names);
                // Bits of a bus sit indented under it.
                let bit_indent = if wave.bus_of(signal.id).is_some() { GROUP_INDENT } else { 0.0 };
                let left = columns.names.left() + 6.0 + indent + bit_indent;
                let (icon, _) = direction_icon(wave.direction(signal.id));
                names.text(
                    Pos2::new(left, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    icon,
                    FontId::proportional(14.0),
                    visuals.weak_text_color(),
                );
                names.text(
                    Pos2::new(left + ICON_WIDTH, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    &signal.label,
                    FontId::proportional(14.0),
                    name_colour,
                );
                if let Some(cursor) = waves.cursors.primary
                    && let Some(value) = wave.value_at(signal.id, cursor)
                {
                    draw_cursor_value(&painter, &palette, &value, signal, columns.values, row_rect.center().y);
                }
                let wave_row = Rect::from_min_max(Pos2::new(columns.waves.left(), top), Pos2::new(columns.waves.right(), top + height));
                if signal.analog {
                    draw_analog(&painter, &visuals, wave, signal, &waves.timeline, wave_row);
                } else {
                    draw_signal(&painter, &visuals, wave, signal, &waves.timeline, wave_row);
                }
            }
            Some(RowKind::Divider(label)) => draw_divider(&painter, &visuals, row_rect, columns.names, label),
            Some(RowKind::GroupHeader { name, collapsed, count }) => {
                draw_group_header(&painter, &visuals, columns.names, row_rect, name, collapsed, count);
            }
            None => {}
        }
    }
    if let Some(drop) = waves.row_drop {
        draw_drop_guide(&painter, &visuals, &rows, &layout, drop, rect, rows_top - waves.row_scroll);
    }
    draw_cursors(&painter, &visuals, &waves.cursors, &waves.timeline, columns.waves);
    if let Some((time, row)) = waves.hover_snap {
        let top = rows_top + layout.top(row) - waves.row_scroll;
        draw_snap_hint(&painter, &visuals, columns.waves.left() + waves.timeline.x_of(time), top, layout.height(row));
    }

    // Signals dragged from the tree and dropped here.
    response.dnd_release_payload::<TreePick>().map(|picked| (*picked).clone())
}

/// A signal's value at the cursor, in the values column, clipped to fit.
fn draw_cursor_value(painter: &egui::Painter, palette: &Palette, value: &Value, signal: &DisplayedSignal, column: Rect, y: f32) {
    let colour = palette.text_colour(style_of(value).look);
    let text = texts_to_try(value, signal.radix).remove(0);
    let area = Rect::from_min_max(Pos2::new(column.left() + 6.0, y - ROW_HEIGHT / 2.0), Pos2::new(column.right() - 4.0, y + ROW_HEIGHT / 2.0));
    painter
        .with_clip_rect(area)
        .text(Pos2::new(area.left(), y), Align2::LEFT_CENTER, text, FontId::monospace(12.0), colour);
}

/// Where a click would snap to: a short line through the row with a dot
/// on the edge, in the cursor's colour but fainter.
fn draw_snap_hint(painter: &egui::Painter, visuals: &egui::Visuals, x: f32, row_top: f32, row_height: f32) {
    let colour = primary_cursor(visuals).gamma_multiply(0.7);
    painter.line_segment([Pos2::new(x, row_top), Pos2::new(x, row_top + row_height)], Stroke::new(1.0, colour));
    painter.circle_filled(Pos2::new(x, row_top + row_height / 2.0), 3.0, colour);
}

/// The two cursors and the markers, as vertical lines over the waves.
fn draw_cursors(painter: &egui::Painter, visuals: &egui::Visuals, cursors: &Cursors, timeline: &Timeline, area: Rect) {
    let line = |time: SimTime, stroke: Stroke, dashed: bool| {
        let x = area.left() + timeline.x_of(time);
        if !(area.left()..=area.right()).contains(&x) {
            return None;
        }
        let points = [Pos2::new(x, area.top() + RULER_HEIGHT), Pos2::new(x, area.bottom())];
        if dashed {
            painter.extend(egui::Shape::dashed_line(&points, stroke, 6.0, 4.0));
        } else {
            painter.line_segment(points, stroke);
        }
        Some(x)
    };
    for marker in &cursors.markers {
        let colour = visuals.weak_text_color();
        if let Some(x) = line(marker.time, Stroke::new(1.0, colour), true) {
            // The name sits in the ruler, on a small tag.
            let galley = painter.layout_no_wrap(marker.name.clone(), FontId::proportional(11.0), visuals.strong_text_color());
            let tag = Rect::from_min_size(Pos2::new(x - 1.0, area.top() + RULER_HEIGHT - 14.0), galley.size() + Vec2::new(6.0, 0.0));
            painter.rect_filled(tag, 2.0, visuals.widgets.inactive.bg_fill);
            painter.galley(tag.min + Vec2::new(3.0, 0.0), galley, visuals.strong_text_color());
        }
    }
    if let Some(time) = cursors.secondary {
        line(time, Stroke::new(1.0, secondary_cursor(visuals)), true);
    }
    if let Some(time) = cursors.primary {
        line(time, Stroke::new(1.5, primary_cursor(visuals)), false);
    }
}

/// The waves' part of the status bar: cursor times, the gap between them, markers.
pub fn cursor_bar(ui: &mut egui::Ui, waves: &mut WaveState) {
    // A copy of the (small) timeline, so the bar can still change `waves`.
    let timeline = waves.timeline;
    let time_text = move |time: SimTime| timeline.format_time(time.femtoseconds as f64, TICK_SPACING);
    ui.horizontal(|ui| {
        match waves.cursors.primary {
            Some(time) => ui.label(RichText::new(format!("A {}", time_text(time))).color(primary_cursor(ui.visuals()))),
            None => ui.weak("Click the waves to place cursor A, Shift+click for B"),
        };
        if let Some(time) = waves.cursors.secondary {
            ui.separator();
            ui.label(RichText::new(format!("B {}", time_text(time))).color(secondary_cursor(ui.visuals())));
        }
        if let Some(delta) = waves.cursors.delta() {
            ui.separator();
            let frequency = frequency_text(delta).map(|f| format!("  (1/Δ = {f})")).unwrap_or_default();
            ui.label(RichText::new(format!("Δ {}{frequency}", time_text(delta))).strong());
        }
        ui.separator();
        if ui
            .add_enabled(waves.cursors.primary.is_some(), egui::Button::new("Add marker"))
            .on_hover_text("Mark the cursor's time (M)")
            .clicked()
            && let Some(time) = waves.cursors.primary
        {
            waves.cursors.add_marker(time);
        }
        let count = waves.cursors.markers.len();
        ui.add_enabled_ui(count > 0, |ui| {
            ui.menu_button(format!("Markers ({count})"), |ui| markers_menu(ui, waves));
        });
        if let Some(time) = &waves.hover_time {
            ui.separator();
            ui.weak(format!("Mouse {time}"));
        }
    });
}

/// Each marker with its name (editable), time, and Go / delete buttons.
fn markers_menu(ui: &mut egui::Ui, waves: &mut WaveState) {
    let mut go_to = None;
    let mut delete = None;
    let timeline = waves.timeline;
    for (index, marker) in waves.cursors.markers.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut marker.name).desired_width(90.0));
            ui.monospace(timeline.format_time(marker.time.femtoseconds as f64, TICK_SPACING));
            if ui.button("Go").on_hover_text("Move the cursor here and centre the view").clicked() {
                go_to = Some(marker.time);
            }
            // A word rather than a symbol: egui's built-in font has no "✕".
            if ui.button("Delete").clicked() {
                delete = Some(index);
            }
        });
    }
    if let Some(time) = go_to {
        waves.cursors.primary = Some(time);
        waves.centre_request = Some(time);
        ui.close();
    }
    if let Some(index) = delete {
        waves.cursors.remove_marker(index);
    }
}

/// A divider row: a line across, with its label (if any) at the left.
fn draw_divider(painter: &egui::Painter, visuals: &egui::Visuals, row: Rect, names: Rect, label: &str) {
    let y = row.center().y;
    let stroke = Stroke::new(1.0, visuals.weak_text_color());
    let line_start = if label.is_empty() {
        row.left() + 4.0
    } else {
        let galley = painter.layout_no_wrap(label.to_string(), FontId::proportional(12.0), visuals.text_color());
        let width = galley.size().x;
        painter.with_clip_rect(names).galley(Pos2::new(row.left() + 6.0, y - galley.size().y / 2.0), galley, visuals.text_color());
        row.left() + 12.0 + width
    };
    painter.line_segment([Pos2::new(line_start, y), Pos2::new(row.right() - 4.0, y)], stroke);
}

/// A group's header: a triangle (pointing right when collapsed, down when
/// open), the name, and how many signals it holds. The triangle is drawn
/// rather than typed, as egui's built-in font lacks some arrow symbols.
fn draw_group_header(painter: &egui::Painter, visuals: &egui::Visuals, names: Rect, row: Rect, name: &str, collapsed: bool, count: usize) {
    let centre = Pos2::new(row.left() + 12.0, row.center().y);
    let s = 4.0;
    let points = if collapsed {
        vec![centre + Vec2::new(-s / 2.0, -s), centre + Vec2::new(s, 0.0), centre + Vec2::new(-s / 2.0, s)]
    } else {
        vec![centre + Vec2::new(-s, -s / 2.0), centre + Vec2::new(s, -s / 2.0), centre + Vec2::new(0.0, s)]
    };
    painter.add(egui::Shape::convex_polygon(points, visuals.text_color(), Stroke::NONE));
    painter.with_clip_rect(names).text(
        Pos2::new(row.left() + 22.0, row.center().y),
        Align2::LEFT_CENTER,
        format!("{name}  ({count})"),
        FontId::proportional(14.0),
        visuals.strong_text_color(),
    );
    // A faint band across the waves, so the group's start is easy to see.
    let band = Rect::from_min_max(Pos2::new(names.right(), row.top() + 2.0), Pos2::new(row.right(), row.bottom() - 2.0));
    painter.rect_filled(band, 0.0, visuals.widgets.inactive.bg_fill.gamma_multiply(0.4));
}

/// Where a dragged row will land: a line in the gap, or an outline around
/// the group it will join.
fn draw_drop_guide(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rows: &[RowRef],
    layout: &RowLayout,
    drop: Drop,
    rect: Rect,
    rows_origin: f32,
) {
    let colour = visuals.selection.stroke.color;
    match drop {
        Drop::Before(before) => {
            let gap = before.and_then(|b| rows.iter().position(|&r| r == b)).unwrap_or(rows.len());
            let y = rows_origin + layout.top(gap);
            painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(2.0, colour));
        }
        Drop::IntoGroup(item) => {
            if let Some(index) = rows.iter().position(|&r| r == RowRef::top(item)) {
                let top = rows_origin + layout.top(index);
                let outline = Rect::from_min_max(Pos2::new(rect.left() + 1.0, top), Pos2::new(rect.right() - 1.0, top + layout.height(index)));
                painter.rect_stroke(outline, 2.0, Stroke::new(2.0, colour), egui::StrokeKind::Inside);
            }
        }
    }
}

/// The on-screen row (counting from the top of the list) at height `y`.
fn row_index_at(waves: &WaveState, columns: &Columns, y: f32) -> Option<usize> {
    row_layout(waves).index_at(y - columns.names.top() - RULER_HEIGHT + waves.row_scroll)
}

/// Where the rows sit: analog rows are taller.
fn row_layout(waves: &WaveState) -> RowLayout {
    RowLayout::new(waves.list.rows().into_iter().map(|row| match waves.list.signal(row) {
        Some(signal) if signal.analog => ANALOG_ROW_HEIGHT,
        _ => ROW_HEIGHT,
    }))
}

/// The row at height `y`.
fn row_at(waves: &WaveState, columns: &Columns, y: f32) -> Option<RowRef> {
    row_index_at(waves, columns, y).map(|index| waves.list.rows()[index])
}

/// The right-click menu for the selected row.
fn row_menu(ui: &mut egui::Ui, waves: &mut WaveState) {
    if waves.selection.len() > 1 {
        return several_rows_menu(ui, waves);
    }
    let selected = waves.selected;
    let on_a_row = selected.and_then(|row| waves.list.kind(row)).is_some();
    match selected.and_then(|row| waves.list.kind(row)) {
        Some(RowKind::Signal { .. }) => signal_menu(ui, waves, selected.expect("checked")),
        Some(RowKind::Divider(_)) => {
            let row = selected.expect("checked");
            ui.label("Label:");
            if let Some(label) = waves.list.title_mut(row) {
                ui.text_edit_singleline(label);
            }
            if ui.button("Remove divider").clicked() {
                waves.remove(row);
                ui.close();
            }
        }
        Some(RowKind::GroupHeader { collapsed, .. }) => {
            let row = selected.expect("checked");
            ui.label("Group name:");
            if let Some(name) = waves.list.title_mut(row) {
                ui.text_edit_singleline(name);
            }
            if ui.button(if collapsed { "Expand" } else { "Collapse" }).clicked() {
                waves.list.toggle_collapsed(row.item);
                ui.close();
            }
            if ui.button("Ungroup").on_hover_text("Keep the signals, remove the group").clicked() {
                waves.list.ungroup(row.item);
                waves.selected = None;
                ui.close();
            }
            if ui.button("Remove group and its signals").clicked() {
                waves.remove(row);
                ui.close();
            }
        }
        None => {}
    }
    // The row's own items above, the general ones below.
    if on_a_row {
        ui.separator();
    }
    if ui.button("Add divider").on_hover_text("A labelled line between rows").clicked() {
        waves.selected = Some(waves.list.add_divider_after(selected));
        ui.close();
    }
    if ui.button("New group").on_hover_text("Then drag signals onto its header").clicked() {
        waves.selected = Some(waves.list.add_group_before(selected));
        ui.close();
    }
    if ui.add_enabled(waves.cursors.secondary.is_some(), egui::Button::new("Clear cursor B")).clicked() {
        waves.cursors.secondary = None;
        ui.close();
    }
}

/// The menu when several rows are selected.
fn several_rows_menu(ui: &mut egui::Ui, waves: &mut WaveState) {
    let count = waves.selection.len();
    ui.weak(format!("{count} rows selected"));
    ui.menu_button("Radix", |ui| radix_choices(ui, waves));
    ui.menu_button("Colour", |ui| colour_choices(ui, waves));
    if ui.button(format!("Group {count} selected")).on_hover_text("Ctrl+G").clicked() {
        waves.group_selection();
        ui.close();
    }
    if ui.button(format!("Remove {count} selected")).on_hover_text("Delete").clicked() {
        waves.remove_selection();
        ui.close();
    }
}

/// Radix, colour, name and removal for one signal row.
fn signal_menu(ui: &mut egui::Ui, waves: &mut WaveState, row: RowRef) {
    let bits_shown = waves.bits_shown(row);
    // Buses and reals have numbers to plot; enums and single bits don't.
    let numeric = waves.list.signal(row).is_some_and(|signal| waves.is_numeric(signal.id));
    let Some(signal) = waves.list.signal_mut(row) else { return };
    ui.label("Name:");
    ui.text_edit_singleline(&mut signal.label);
    if signal.label != signal.name && ui.button("Reset name").clicked() {
        signal.label = signal.name.clone();
    }
    ui.weak(&signal.path);
    ui.separator();
    // Radix only matters for buses; enums, reals and single bits show
    // their values as they are.
    let (radix, colour, is_bit, declared) = (signal.radix, signal.colour, signal.is_bit, signal.declared_path());
    if numeric {
        ui.checkbox(&mut signal.analog, "Analog display")
            .on_hover_text("Draw the value as a line graph (using the radix's signed/unsigned)");
    }
    if !is_bit {
        ui.menu_button(format!("Radix: {}", radix.name()), |ui| radix_choices(ui, waves));
    }
    ui.menu_button(format!("Colour: {}", colour.name()), |ui| colour_choices(ui, waves));
    if ui.button("Go to declaration").on_hover_text("Open the source file where it's declared").clicked() {
        waves.go_to_declaration = Some(declared);
        ui.close();
    }
    if let Some(shown) = bits_shown {
        let text = if shown { "Collapse bits" } else { "Expand bits" };
        if ui.button(text).on_hover_text("Show each bit of the bus as its own row").clicked() {
            waves.toggle_bits(row);
            ui.close();
        }
    }
    if ui.button("Remove signal").clicked() {
        waves.remove(row);
        ui.close();
    }
}

fn handle_mouse(ui: &egui::Ui, response: &egui::Response, waves: &mut WaveState, columns: &Columns) {
    let wave_area = columns.waves;
    let pointer = response.hover_pos();
    scroll_and_zoom(ui, waves, columns, pointer);
    if resize_columns(ui, response, waves, columns) {
        waves.hover_time = None;
        waves.hover_snap = None;
        return;
    }
    waves.hover_time = pointer
        .filter(|p| wave_area.contains(*p))
        .map(|p| waves.timeline.time_at(p.x - wave_area.left()))
        .filter(|&t| t >= 0.0)
        .map(|t| waves.timeline.format_time(t, TICK_SPACING));

    // Near an edge of the signal under the mouse: remember where a click
    // would snap to, so it can be shown before clicking.
    waves.hover_snap = None;
    if let Some(p) = pointer.filter(|p| wave_area.contains(*p))
        && waves.dragging.is_none()
        && let Some(index) = row_index_at(waves, columns, p.y)
    {
        let raw = SimTime::from_femtoseconds(waves.timeline.time_at(p.x - wave_area.left()).max(0.0) as u64);
        let snapped = snapped_time(waves, Some(waves.list.rows()[index]), raw);
        if snapped != raw {
            waves.hover_snap = Some((snapped, index));
            waves.hover_time = Some(waves.timeline.format_time(snapped.femtoseconds as f64, TICK_SPACING));
        }
    }

    // Names may be cut off, and different signals can share one: the full
    // path shows on hover.
    if let Some(p) = pointer.filter(|p| columns.names.contains(*p))
        && let Some(signal) = row_at(waves, columns, p.y).and_then(|row| waves.list.signal(row))
        && waves.row_drag.is_none()
    {
        response.clone().on_hover_text_at_pointer(&signal.path);
    }

    drag_rows(ui, response, waves, columns);
    drag_lines_or_pan(ui, response, waves, columns);

    // A click selects the row; in the waves it also places a cursor
    // (Shift: the second cursor), snapped to a nearby edge of that row.
    if response.clicked()
        && let Some(p) = response.interact_pointer_pos()
    {
        let row = row_at(waves, columns, p.y);
        let (ctrl, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
        let in_waves = wave_area.contains(p);
        // Ctrl+click adds to the selection; in the names, Shift+click
        // selects a range (in the waves, Shift+click places cursor 2).
        match row {
            Some(row) if ctrl => waves.toggle_selected(row),
            Some(row) if shift && !in_waves => waves.select_range_to(row),
            _ if shift && in_waves => {}
            _ => waves.select_only(row),
        }
        // Clicking a group's name collapses or expands it.
        if let Some(row) = row
            && !in_waves
            && !ctrl
            && !shift
            && matches!(waves.list.kind(row), Some(RowKind::GroupHeader { .. }))
        {
            waves.list.toggle_collapsed(row.item);
        }
        let clicked = waves.timeline.time_at(p.x - wave_area.left());
        if in_waves && clicked >= 0.0 && !ctrl {
            let time = snapped_time(waves, row, SimTime::from_femtoseconds(clicked as u64));
            if shift {
                waves.cursors.secondary = Some(time);
            } else {
                waves.cursors.primary = Some(time);
            }
        }
    }
    // Right-clicking a row outside the selection selects just that row;
    // inside it, the selection stays (so the menu can act on all of it).
    if response.secondary_clicked()
        && let Some(p) = response.interact_pointer_pos()
    {
        let row = row_at(waves, columns, p.y);
        if row.is_none_or(|row| !waves.is_selected(row)) {
            waves.select_only(row);
        }
    }
    response.context_menu(|ui| row_menu(ui, waves));
}

/// The mouse wheel: plain, it scrolls the list of signals; with Shift it
/// moves in time; with Ctrl it zooms around the mouse. A touchpad's
/// sideways scroll and pinch do the last two as well.
fn scroll_and_zoom(ui: &egui::Ui, waves: &mut WaveState, columns: &Columns, pointer: Option<Pos2>) {
    let Some(p) = pointer else { return };
    let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
    if zoom != 1.0 {
        if columns.waves.contains(p) {
            waves.timeline.zoom(f64::from(zoom), p.x - columns.waves.left());
        }
        return;
    }
    if scroll.x != 0.0 {
        waves.timeline.pan(-scroll.x * PAN_PER_SCROLL_PIXEL);
    }
    if scroll.y != 0.0 {
        let furthest = (row_layout(waves).total() - (columns.names.height() - RULER_HEIGHT)).max(0.0);
        waves.row_scroll = (waves.row_scroll - scroll.y).clamp(0.0, furthest);
    }
}

/// Dragging in the names or values column reorders rows: a guide shows
/// where the row will land, and it moves when let go.
fn drag_rows(ui: &egui::Ui, response: &egui::Response, waves: &mut WaveState, columns: &Columns) {
    let pressed_in_names = ui
        .input(|i| i.pointer.press_origin())
        .filter(|p| p.x < columns.waves.left() && !egui::DragAndDrop::has_any_payload(ui.ctx()));
    if response.drag_started_by(egui::PointerButton::Primary)
        && let Some(origin) = pressed_in_names
    {
        waves.row_drag = row_at(waves, columns, origin.y);
        if let Some(row) = waves.row_drag
            && !waves.is_selected(row)
        {
            waves.select_only(Some(row));
        }
    }
    let Some(moving) = waves.row_drag else { return };
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    if let Some(p) = response.interact_pointer_pos() {
        let position = row_layout(waves).position_at(p.y - columns.names.top() - RULER_HEIGHT + waves.row_scroll);
        waves.row_drop = Some(waves.list.drop_target(moving, position));
    }
    if response.drag_stopped() {
        if let Some(drop) = waves.row_drop.take() {
            waves.move_dragged(moving, drop);
        }
        waves.row_drag = None;
    }
}

/// Dragging in the waves: a press on (or near) a cursor or marker drags
/// that line, which snaps to a nearby edge when let go; a press anywhere
/// else pans, like grabbing the trace.
fn drag_lines_or_pan(ui: &egui::Ui, response: &egui::Response, waves: &mut WaveState, columns: &Columns) {
    let wave_area = columns.waves;
    // The lines' screen positions, for grabbing.
    let lines: Vec<(CursorLine, f32)> = waves
        .cursors
        .lines()
        .into_iter()
        .map(|(line, time)| (line, wave_area.left() + waves.timeline.x_of(time)))
        .collect();
    let grab_at = |x: f32| line_to_grab(&lines, x, GRAB_PIXELS);

    // Show a left-right arrow when a line can be grabbed (or is held).
    let hovering_line = response.hover_pos().filter(|p| wave_area.contains(*p)).and_then(|p| grab_at(p.x));
    if hovering_line.is_some() || waves.dragging.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }

    let pressed_in_waves = ui
        .input(|i| i.pointer.press_origin())
        .filter(|p| wave_area.contains(*p) && !egui::DragAndDrop::has_any_payload(ui.ctx()));
    if response.drag_started_by(egui::PointerButton::Primary)
        && let Some(origin) = pressed_in_waves
    {
        waves.dragging = grab_at(origin.x);
    }
    let pointer = response.interact_pointer_pos();
    let time_at = |waves: &WaveState, x: f32| SimTime::from_femtoseconds(waves.timeline.time_at(x - wave_area.left()).max(0.0) as u64);

    if response.dragged_by(egui::PointerButton::Primary) && pressed_in_waves.is_some() {
        match (waves.dragging, pointer) {
            (Some(line), Some(p)) => {
                // Snap live: the line jumps onto an edge of the signal
                // under the mouse as soon as it comes close to one.
                let row = row_at(waves, columns, p.y);
                let time = snapped_time(waves, row, time_at(waves, p.x));
                waves.cursors.set_time(line, time);
            }
            (None, _) => waves.timeline.pan(-response.drag_delta().x),
            (Some(_), None) => {}
        }
    }
    if response.drag_stopped()
        && let Some(line) = waves.dragging.take()
        && let Some(p) = pointer
    {
        // Let go near an edge of the signal under the mouse: snap onto it.
        let row = row_at(waves, columns, p.y);
        let time = snapped_time(waves, row, time_at(waves, p.x));
        waves.cursors.set_time(line, time);
    }
}

/// `clicked`, moved onto the nearest edge of the signal in `row` if one is
/// within a few pixels.
fn snapped_time(waves: &WaveState, row: Option<RowRef>, clicked: SimTime) -> SimTime {
    let (Some(wave), Some(signal)) = (&waves.wave, row.and_then(|row| waves.list.signal(row))) else {
        return clicked;
    };
    let id = signal.id;
    // A change exactly at the click counts as "before" it.
    let before = wave.prev_change(id, SimTime::from_femtoseconds(clicked.femtoseconds + 1));
    let after = wave.next_change(id, clicked);
    let tolerance = SimTime::from_femtoseconds((waves.timeline.time_at(SNAP_PIXELS) - waves.timeline.time_at(0.0)) as u64);
    snap(clicked, before, after, tolerance)
}

fn draw_ruler(painter: &egui::Painter, visuals: &egui::Visuals, timeline: &Timeline, wave_area: Rect) {
    let grid = Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.25));
    for tick in timeline.ticks(wave_area.width(), TICK_SPACING) {
        let x = wave_area.left() + tick.x;
        painter.line_segment([Pos2::new(x, wave_area.top() + RULER_HEIGHT - 6.0), Pos2::new(x, wave_area.bottom())], grid);
        painter.text(
            Pos2::new(x + 3.0, wave_area.top() + 4.0),
            Align2::LEFT_TOP,
            tick.label,
            FontId::monospace(11.0),
            visuals.weak_text_color(),
        );
    }
}

/// Draws one signal across `row` (the wave part of its row).
/// A signal as a line graph of its value, like a scope trace of a DAC fed
/// with the bus, scaled to the values in view. Values with no number
/// (U, X ...) are a red line across the middle.
fn draw_analog(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    wave: &Waveform,
    signal: &DisplayedSignal,
    timeline: &Timeline,
    row: Rect,
) {
    let visible = timeline.visible(row.width());
    let x_start = row.left() + timeline.x_of(visible.start);
    let x_end = row.left() + timeline.x_of(visible.end);
    let pixels = (x_end - x_start).ceil().max(0.0) as usize;
    let Some(summary) = wave.summary(signal.id, visible, pixels) else {
        painter.text(row.left_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, "loading…", FontId::proportional(12.0), visuals.weak_text_color());
        return;
    };
    let signed = signal.radix == Radix::Signed;
    let number = |value: &Value| crate::analog::as_number(value, signed);

    // Steps: from each x on, the value (as a number, if it has one). When
    // a pixel column holds many changes, its last value stands for them.
    let mut steps: Vec<(f32, Option<f64>)> = vec![(x_start, summary.start.as_ref().and_then(number))];
    for (column, bucket) in summary.buckets.iter().enumerate() {
        let column_x = x_start + column as f32;
        match bucket {
            Bucket::Quiet => {}
            Bucket::One(change) => {
                let x = (row.left() + timeline.x_of(change.time)).clamp(column_x, column_x + 1.0);
                steps.push((x, number(&change.value)));
            }
            Bucket::Many { last_value, .. } => steps.push((column_x + 0.5, number(last_value))),
        }
    }
    if summary.start.is_none() && steps.len() > 1 {
        steps.remove(0); // nothing before the first change
    }

    let palette = Palette::for_theme(visuals.dark_mode).with_signal_colour(signal.colour, visuals.dark_mode);
    let Some(scale) = Scale::of(steps.iter().filter_map(|&(_, value)| value)) else { return };
    let (top, bottom) = (row.top() + ROW_PADDING + 6.0, row.bottom() - ROW_PADDING - 6.0);
    let line = Stroke::new(1.5, palette.strong);
    let middle = (top + bottom) / 2.0;
    for (index, &(x, value)) in steps.iter().enumerate() {
        let next_x = steps.get(index + 1).map_or(x_end, |&(next, _)| next).min(x_end);
        match value {
            Some(value) => {
                let y = scale.y(value, top, bottom);
                painter.line_segment([Pos2::new(x, y), Pos2::new(next_x, y)], line);
                // The step up or down to the next value.
                if let Some(&(_, Some(next))) = steps.get(index + 1) {
                    painter.line_segment([Pos2::new(next_x, y), Pos2::new(next_x, scale.y(next, top, bottom))], line);
                }
            }
            None => {
                painter.line_segment([Pos2::new(x, middle), Pos2::new(next_x, middle)], Stroke::new(2.0, palette.unknown));
            }
        }
    }
    // The range shown, top and bottom left.
    let label = |number: f64| if number.fract() == 0.0 { format!("{number:.0}") } else { format!("{number:.3}") };
    let small = FontId::monospace(10.0);
    painter.text(Pos2::new(row.left() + 3.0, row.top() + 2.0), Align2::LEFT_TOP, label(scale.high), small.clone(), visuals.weak_text_color());
    painter.text(Pos2::new(row.left() + 3.0, row.bottom() - 2.0), Align2::LEFT_BOTTOM, label(scale.low), small, visuals.weak_text_color());
}

fn draw_signal(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    wave: &Waveform,
    signal: &DisplayedSignal,
    timeline: &Timeline,
    row: Rect,
) {
    let visible = timeline.visible(row.width());
    // Where the visible times start and end on screen (the view may
    // start before time zero).
    let x_start = row.left() + timeline.x_of(visible.start);
    let x_end = row.left() + timeline.x_of(visible.end);
    let pixels = (x_end - x_start).ceil().max(0.0) as usize;
    let Some(summary) = wave.summary(signal.id, visible, pixels) else {
        painter.text(row.left_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, "loading…", FontId::proportional(12.0), visuals.weak_text_color());
        return;
    };

    let shape = Shape {
        painter,
        palette: Palette::for_theme(visuals.dark_mode).with_signal_colour(signal.colour, visuals.dark_mode),
        top: row.top() + ROW_PADDING,
        bottom: row.bottom() - ROW_PADDING,
        signal,
    };
    let mut current = summary.start;
    let mut segment_start = x_start;
    for (column, bucket) in summary.buckets.into_iter().enumerate() {
        let column_x = x_start + column as f32;
        match bucket {
            Bucket::Quiet => {}
            Bucket::One(change) => {
                // The exact time, kept inside this pixel column.
                let x = (row.left() + timeline.x_of(change.time)).clamp(column_x, column_x + 1.0);
                shape.segment(current.as_ref(), segment_start, x);
                shape.transition(current.as_ref(), &change.value, x);
                current = Some(change.value);
                segment_start = x;
            }
            Bucket::Many { last_value, .. } => {
                shape.segment(current.as_ref(), segment_start, column_x);
                shape.busy_column(column_x, &last_value);
                current = Some(last_value);
                segment_start = column_x + 1.0;
            }
        }
    }
    shape.segment(current.as_ref(), segment_start, x_end.min(row.right()));
}

/// Line width of the waves.
const WAVE_WIDTH: f32 = 1.5;
/// How strongly unknown values fill their area (0 = not at all, 1 = solid).
const UNKNOWN_FILL: f32 = 0.3;

/// Draws the pieces of one signal's wave.
struct Shape<'a> {
    painter: &'a egui::Painter,
    palette: Palette,
    top: f32,
    bottom: f32,
    signal: &'a DisplayedSignal,
}

impl Shape<'_> {
    fn middle(&self) -> f32 {
        (self.top + self.bottom) / 2.0
    }

    fn stroke(&self, look: Look) -> Stroke {
        Stroke::new(WAVE_WIDTH, self.palette.colour(look))
    }

    /// The lowest and highest y a one-bit value covers.
    fn bit_extent(&self, value: &Value) -> (f32, f32) {
        match level_of(value) {
            Level::High => (self.top, self.top),
            Level::Low => (self.bottom, self.bottom),
            Level::Middle => (self.middle(), self.middle()),
            Level::Block => (self.top, self.bottom),
        }
    }

    /// A steady value from `x0` to `x1`.
    fn segment(&self, value: Option<&Value>, x0: f32, x1: f32) {
        let Some(value) = value else { return }; // no value yet
        if x1 <= x0 {
            return;
        }
        let style = style_of(value);
        if self.signal.is_bit {
            self.bit_segment(value, style.look, x0, x1);
        } else {
            self.bus_segment(value, style, x0, x1);
        }
    }

    fn bit_segment(&self, value: &Value, look: Look, x0: f32, x1: f32) {
        let stroke = self.stroke(look);
        match level_of(value) {
            Level::Block => self.block(look, x0, x1),
            level => {
                let y = self.bit_extent(value).0;
                let line = [Pos2::new(x0, y), Pos2::new(x1, y)];
                if look == Look::Weak && level != Level::Middle {
                    // L and H: dashed, so a pull-up looks different from a drive.
                    self.painter.extend(egui::Shape::dashed_line(&line, stroke, 4.0, 3.0));
                } else {
                    self.painter.line_segment(line, stroke);
                }
            }
        }
    }

    /// A filled box between the top and bottom: how X, U, W and '-' look.
    fn block(&self, look: Look, x0: f32, x1: f32) {
        let colour = self.palette.colour(look);
        let area = Rect::from_min_max(Pos2::new(x0, self.top), Pos2::new(x1, self.bottom));
        self.painter.rect_filled(area, 0.0, colour.gamma_multiply(UNKNOWN_FILL));
        let stroke = self.stroke(look);
        self.painter.line_segment([area.left_top(), area.right_top()], stroke);
        self.painter.line_segment([area.left_bottom(), area.right_bottom()], stroke);
    }

    fn bus_segment(&self, value: &Value, style: Style, x0: f32, x1: f32) {
        if style.all_high_z {
            // A released bus: a mid-level line, like a single Z.
            let y = self.middle();
            self.painter.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], self.stroke(Look::HighZ));
        } else {
            // Two lines, inset so transitions show as a cross; tinted when
            // the value has unknown bits.
            let (a, b) = (x0 + 2.0, x1 - 2.0);
            if b > a {
                if style.look.is_block() {
                    let area = Rect::from_min_max(Pos2::new(a, self.top), Pos2::new(b, self.bottom));
                    self.painter.rect_filled(area, 0.0, self.palette.colour(style.look).gamma_multiply(UNKNOWN_FILL));
                }
                let stroke = self.stroke(style.look);
                self.painter.line_segment([Pos2::new(a, self.top), Pos2::new(b, self.top)], stroke);
                self.painter.line_segment([Pos2::new(a, self.bottom), Pos2::new(b, self.bottom)], stroke);
            }
        }
        self.value_text(value, style.look, x0, x1);
    }

    /// The value printed in a bus segment, if there's room for all of it.
    fn value_text(&self, value: &Value, look: Look, x0: f32, x1: f32) {
        let room = x1 - x0 - 8.0;
        if room < 8.0 {
            return;
        }
        let colour = self.palette.text_colour(look);
        for text in texts_to_try(value, self.signal.radix) {
            let galley = self.painter.layout_no_wrap(text, FontId::monospace(12.0), colour);
            if galley.size().x <= room {
                let pos = Pos2::new((x0 + x1 - galley.size().x) / 2.0, self.middle() - galley.size().y / 2.0);
                self.painter.galley(pos, galley, colour);
                return;
            }
        }
    }

    /// A change at `x`, in the colour of the new value.
    fn transition(&self, old: Option<&Value>, new: &Value, x: f32) {
        let stroke = self.stroke(style_of(new).look);
        if self.signal.is_bit {
            // A vertical line covering both the old and the new level.
            let (new_top, new_bottom) = self.bit_extent(new);
            let (old_top, old_bottom) = old.map_or((new_top, new_bottom), |old| self.bit_extent(old));
            let (from, to) = (new_top.min(old_top), new_bottom.max(old_bottom));
            self.painter.line_segment([Pos2::new(x, from), Pos2::new(x, to)], stroke);
        } else {
            self.painter.line_segment([Pos2::new(x - 2.0, self.top), Pos2::new(x + 2.0, self.bottom)], stroke);
            self.painter.line_segment([Pos2::new(x - 2.0, self.bottom), Pos2::new(x + 2.0, self.top)], stroke);
        }
    }

    /// A pixel column with many changes: drawn solid ("lots going on"),
    /// in the colour of the value it ends on.
    fn busy_column(&self, x: f32, last_value: &Value) {
        let stroke = self.stroke(style_of(last_value).look);
        self.painter.line_segment([Pos2::new(x + 0.5, self.top), Pos2::new(x + 0.5, self.bottom)], stroke);
    }
}

/// The texts to try printing for a bus value, best first. Hex or decimal
/// can only show `?` for a digit that mixes unknown and known bits, which
/// hides which bits are bad, so then the bits themselves are tried first
/// (`01XZWLH-` rather than `??`), falling back to the chosen radix.
fn texts_to_try(value: &Value, radix: Radix) -> Vec<String> {
    let chosen = format_value(value, radix);
    if chosen.contains('?') && radix != Radix::Binary {
        vec![format_value(value, Radix::Binary), chosen]
    } else {
        vec![chosen]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_selection_with_ctrl_and_shift() {
        let ids: Vec<SignalId> = (0..5).map(SignalId::from_index).collect();
        let mut selection = Vec::new();
        select_in_tree(&mut selection, ids[1], &ids, false, false);
        assert_eq!(selection, [ids[1]]);
        select_in_tree(&mut selection, ids[3], &ids, true, false);
        assert_eq!(selection, [ids[1], ids[3]], "Ctrl adds");
        select_in_tree(&mut selection, ids[1], &ids, true, false);
        assert_eq!(selection, [ids[3]], "Ctrl again removes");
        select_in_tree(&mut selection, ids[0], &ids, false, true);
        assert_eq!(selection, [ids[3], ids[0], ids[1], ids[2]], "Shift selects the run");
        select_in_tree(&mut selection, ids[4], &ids, false, false);
        assert_eq!(selection, [ids[4]], "a plain click starts again");
    }
    use studio_core::parse_logic_vector;

    fn logic(text: &str) -> Value {
        Value::Logic(parse_logic_vector(text).unwrap())
    }

    #[test]
    fn unclear_digits_show_the_bits_instead() {
        assert_eq!(texts_to_try(&logic("01XZWLH-"), Radix::Hex), ["01XZWLH-", "??"]);
        assert_eq!(texts_to_try(&logic("XXXX0101"), Radix::Hex), ["X5"], "a whole-digit X is clear enough");
        assert_eq!(texts_to_try(&logic("10100101"), Radix::Hex), ["A5"]);
        assert_eq!(texts_to_try(&logic("01X1"), Radix::Unsigned), ["01X1", "?"]);
    }

    /// Draws the Waves tab in a pretend window, one frame per call, with
    /// exactly the mouse events given.
    struct Window {
        ctx: egui::Context,
        state: AppState,
        time: f64,
    }

    impl Window {
        /// Eight signals in a window too low to show them all.
        fn new() -> Window {
            let mut window = Window { ctx: egui::Context::default(), state: crate::test_support::state_with_waves(8), time: 0.0 };
            for _ in 0..3 {
                window.frame(vec![]);
            }
            window
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.time += 1.0 / 60.0;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(650.0, 200.0))),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let state = &mut self.state;
            let mut output = self.ctx.run_ui(input, |ui| waves_tab(ui, state));
            output.textures_delta.clear();
        }

        /// The wave canvas: names, values, ruler and waves.
        fn canvas(&self) -> Rect {
            self.ctx.data(|data| data.get_temp::<Rect>(canvas_id())).expect("drawn")
        }

        fn wheel(&mut self, at: Pos2, amount: f32, modifiers: egui::Modifiers) {
            self.frame(vec![egui::Event::PointerMoved(at), egui::Event::ModifiersChanged(modifiers)]);
            self.frame(vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: Vec2::new(0.0, amount),
                phase: egui::TouchPhase::Move,
                modifiers,
            }]);
            for _ in 0..30 {
                self.frame(vec![]); // egui spreads a wheel notch over some frames
            }
        }

        fn drag(&mut self, from: Pos2, to: Pos2) {
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            self.frame(vec![egui::Event::PointerMoved(from)]);
            self.frame(vec![button(from, true)]);
            for step in 1..=10 {
                self.frame(vec![egui::Event::PointerMoved(from + (to - from) * (step as f32 / 10.0))]);
            }
            self.frame(vec![button(to, false)]);
            self.frame(vec![]);
        }
    }

    #[test]
    fn the_wheel_scrolls_zooms_and_moves_in_time() {
        let mut window = Window::new();
        let over_waves = window.canvas().right_center() - Vec2::new(200.0, 0.0);

        let before = window.state.waves.timeline;
        window.wheel(over_waves, -1.0, egui::Modifiers::NONE);
        assert!(window.state.waves.row_scroll > 0.0, "plain: down the list");
        assert_eq!(window.state.waves.timeline, before);

        window.wheel(over_waves, -1.0, egui::Modifiers::SHIFT);
        let moved = window.state.waves.timeline;
        assert!(moved.start() > before.start(), "Shift: to later times");
        assert_eq!(moved.scale(), before.scale());

        let scrolled = window.state.waves.row_scroll;
        window.wheel(over_waves, 1.0, egui::Modifiers::COMMAND | egui::Modifiers::CTRL);
        assert!(window.state.waves.timeline.scale() < moved.scale(), "Ctrl: zoom in");
        assert_eq!(window.state.waves.row_scroll, scrolled);
    }

    #[test]
    fn the_scroll_bar_reaches_the_last_row() {
        let mut window = Window::new();
        let canvas = window.canvas();
        let top = Pos2::new(canvas.right() - SCROLL_BAR_WIDTH / 2.0, canvas.top() + RULER_HEIGHT + 8.0);
        window.drag(top, Pos2::new(top.x, canvas.bottom() + 50.0));
        let furthest = row_layout(&window.state.waves).total() - (canvas.height() - RULER_HEIGHT);
        assert!(furthest > 0.0, "the rows don't all fit");
        assert_eq!(window.state.waves.row_scroll, furthest);
    }

    #[test]
    fn dragging_a_column_edge_resizes_only_the_column() {
        let mut window = Window::new();
        let start = window.state.waves.timeline;
        let edge = Pos2::new(window.canvas().left() + window.state.waves.columns.names, window.canvas().center().y);
        window.drag(edge, edge + Vec2::new(70.0, 0.0));
        let columns = window.state.waves.columns;
        assert!((columns.names - 250.0).abs() < 2.0, "{columns:?}");
        assert_eq!(columns.values, ColumnWidths::default().values);
        assert_eq!(window.state.waves.timeline, start, "the waves didn't pan");
        assert_eq!(window.state.waves.cursors.primary, None, "no cursor was placed");
    }

    #[test]
    fn selecting_signals_does_not_move_the_waves() {
        let mut window = Window::new();
        window.state.waves.select_only(None);
        window.frame(vec![]);
        window.frame(vec![]);
        let before = window.canvas();
        for index in 0..8 {
            window.state.waves.select_only(Some(RowRef::top(index)));
            window.frame(vec![]);
            window.frame(vec![]);
            assert_eq!(window.canvas(), before, "row {index}");
        }
        window.state.waves.select_range_to(RowRef::top(3));
        window.frame(vec![]);
        window.frame(vec![]);
        assert_eq!(window.canvas(), before);
    }
}
