mod store;
mod theme;
#[cfg(feature = "shot")]
mod script;

use eframe::egui::{
    self, Align, CentralPanel, Color32, CursorIcon, Frame, Key, Label, Layout, Rect, Response,
    RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, pos2, vec2,
};
use store::Store;
use theme::*;

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tasks")
            .with_app_id("tasks")
            .with_inner_size([560.0, 760.0])
            .with_min_inner_size([380.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Tasks",
        opts,
        Box::new(|cc| {
            install_fonts(&cc.egui_ctx);
            apply(&cc.egui_ctx);
            Ok(Box::new(App::new()))
        }),
    )
}

enum Act {
    Toggle(u64),
    Edit(u64),
    StopEdit(u64),
    Delete(u64),
    OpenSub(u64),
}

struct App {
    store: Store,
    dirty: bool,
    new_title: String,
    new_note: String,
    focus_composer: bool,
    editing: Option<u64>,
    focus_edit: bool,
    adding_sub: Option<u64>,
    sub_title: String,
    focus_sub: bool,
    show_done: bool,
    #[cfg(feature = "shot")]
    frames: u32,
}

impl App {
    fn new() -> Self {
        #[allow(unused_mut)]
        let mut app = Self {
            store: Store::load(),
            dirty: false,
            new_title: String::new(),
            new_note: String::new(),
            focus_composer: false,
            editing: None,
            focus_edit: false,
            adding_sub: None,
            sub_title: String::new(),
            focus_sub: false,
            show_done: false,
            #[cfg(feature = "shot")]
            frames: 0,
        };
        #[cfg(feature = "shot")]
        {
            app.show_done = std::env::var_os("TASKS_OPEN_DONE").is_some();
            app.editing = std::env::var("TASKS_EDIT").ok().and_then(|v| v.parse().ok());
            app.adding_sub = std::env::var("TASKS_ADD_SUB").ok().and_then(|v| v.parse().ok());
        }
        app
    }

    fn create(&mut self) {
        let title = self.new_title.trim().to_string();
        if title.is_empty() {
            return;
        }
        let note = self.new_note.trim().to_string();
        self.store.add(title, note, None);
        self.new_title.clear();
        self.new_note.clear();
        self.dirty = true;
    }

    /// The only way an edit ends: trims, and removes a card whose title was cleared.
    fn finish_edit(&mut self) {
        let Some(id) = self.editing.take() else { return };
        if let Some(t) = self.store.get_mut(id) {
            t.title = t.title.trim().to_string();
            t.note = t.note.trim_end().to_string();
            if t.title.is_empty() {
                self.store.delete(id);
            }
        }
        self.dirty = true;
    }

    fn apply(&mut self, acts: Vec<Act>) {
        for a in acts {
            match a {
                Act::Toggle(id) => {
                    self.store.toggle(id);
                    self.dirty = true;
                }
                Act::Edit(id) => {
                    if self.editing != Some(id) {
                        self.finish_edit();
                    }
                    self.editing = Some(id);
                    self.focus_edit = true;
                    self.adding_sub = None;
                }
                Act::StopEdit(id) => {
                    if self.editing == Some(id) {
                        self.finish_edit();
                    }
                }
                Act::Delete(id) => {
                    self.store.delete(id);
                    if self.editing == Some(id) {
                        self.editing = None;
                    }
                    self.dirty = true;
                }
                Act::OpenSub(id) => {
                    self.adding_sub = Some(id);
                    self.sub_title.clear();
                    self.focus_sub = true;
                    self.finish_edit();
                }
            }
        }
    }
}

impl eframe::App for App {
    #[cfg(feature = "shot")]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        script::inject(self.frames, raw);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let nothing_focused = ctx.memory(|m| m.focused().is_none());
        if nothing_focused && ctx.input(|i| i.key_pressed(Key::N) && i.modifiers.is_none()) {
            self.focus_composer = true;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.finish_edit();
            self.adding_sub = None;
        }

        let mut acts = Vec::new();
        CentralPanel::default()
            .frame(Frame::new().fill(BG))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    let avail = ui.available_width();
                    let w = (avail - 2.0 * PAGE_MARGIN_X).min(CONTENT_MAX_W);
                    let side = ((avail - w) / 2.0).max(0.0);
                    ui.add_space(PAGE_MARGIN_Y);
                    ui.horizontal_top(|ui| {
                        ui.add_space(side);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            ui.spacing_mut().item_spacing.y = 0.0;
                            self.page(ui, &mut acts);
                        });
                    });
                    ui.add_space(PAGE_MARGIN_Y);
                });
            });
        self.apply(acts);

        if self.dirty {
            self.store.save();
            self.dirty = false;
        }

        #[cfg(feature = "shot")]
        self.shot(&ctx);
    }
}

impl App {
    fn page(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let open: Vec<u64> = {
            let mut v: Vec<_> = self
                .store
                .tasks
                .iter()
                .filter(|t| t.parent.is_none() && !t.done)
                .map(|t| t.id)
                .collect();
            v.sort_unstable_by(|a, b| b.cmp(a)); // newest first, right under the composer
            v
        };
        let done: Vec<u64> = {
            let mut v: Vec<_> = self
                .store
                .tasks
                .iter()
                .filter(|t| t.parent.is_none() && t.done)
                .map(|t| (t.done_at, t.id))
                .collect();
            v.sort_unstable_by(|a, b| b.cmp(a));
            v.into_iter().map(|(_, id)| id).collect()
        };

        // ── Header ──
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = s(2.0);
            ui.label(RichText::new("Tasks").font(semibold(FS_H1)).color(TEXT));
            ui.label(RichText::new(open.len().to_string()).font(regular(FS_H1)).color(FAINT));
        });
        ui.add_space(s(4.0));

        // ── Composer ──
        self.composer(ui);
        ui.add_space(SECTION_GAP);

        // ── Open cards ──
        if open.is_empty() {
            ui.label(RichText::new("Nada pendente.").font(regular(FS_BODY)).color(FAINT));
        }
        for (i, id) in open.iter().enumerate() {
            if i > 0 {
                ui.add_space(CARD_GAP);
            }
            self.card(ui, *id, acts);
        }

        // ── Done (collapsed) ──
        if !done.is_empty() {
            ui.add_space(SECTION_GAP);
            if disclosure(ui, self.show_done, done.len()).clicked() {
                self.show_done = !self.show_done;
            }
            if self.show_done {
                ui.add_space(s(2.0));
                for (i, id) in done.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(CARD_GAP);
                    }
                    self.card(ui, *id, acts);
                }
            }
        }
    }

    fn composer(&mut self, ui: &mut Ui) {
        let title_id = ui.make_persistent_id("composer-title");
        let note_id = ui.make_persistent_id("composer-note");
        let focused = ui.ctx().memory(|m| m.has_focus(title_id) || m.has_focus(note_id));
        let expanded = focused || !self.new_title.is_empty();

        card_frame(if focused { BORDER_FOCUS } else { BORDER }, CARD).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(CHECK_GAP, s(1.0));
            ui.horizontal_top(|ui| {
                plus_glyph(ui, CHECK_D, LH_TITLE, if focused { MUTED } else { FAINT });
                ui.vertical(|ui| {
                    let t = ui.add(
                        TextEdit::singleline(&mut self.new_title)
                            .id(title_id)
                            .frame(Frame::NONE)
                            .margin(m(0.0))
                            .font(semibold(FS_TITLE))
                            .text_color(TEXT)
                            .hint_text(RichText::new("Nova task").color(FAINT))
                            .desired_width(f32::INFINITY),
                    );
                    if self.focus_composer {
                        t.request_focus();
                        self.focus_composer = false;
                    }
                    if t.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        self.create();
                        t.request_focus();
                    }
                    if expanded {
                        let n = ui.add(
                            TextEdit::multiline(&mut self.new_note)
                                .id(note_id)
                                .frame(Frame::NONE)
                                .margin(m(0.0))
                                .font(regular(FS_BODY))
                                .text_color(MUTED)
                                .hint_text(RichText::new("Descrição").color(FAINT))
                                .desired_rows(1)
                                .desired_width(f32::INFINITY),
                        );
                        if n.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.command) {
                            self.create();
                            ui.memory_mut(|m| m.request_focus(title_id));
                        }
                        ui.add_space(s(2.0));
                        ui.label(
                            RichText::new("Enter cria  ·  Tab vai para a descrição  ·  Ctrl+Enter cria da descrição")
                                .font(regular(FS_CAPTION))
                                .color(FAINT),
                        );
                    }
                });
            });
        });
    }

    fn card(&mut self, ui: &mut Ui, id: u64, acts: &mut Vec<Act>) {
        let Some(idx) = self.store.tasks.iter().position(|t| t.id == id) else { return };
        let done = self.store.tasks[idx].done;
        let editing = self.editing == Some(id);
        let subs: Vec<u64> = {
            let mut v: Vec<_> = self
                .store
                .tasks
                .iter()
                .filter(|t| t.parent == Some(id))
                .map(|t| (t.done, t.id))
                .collect();
            v.sort_unstable(); // open first, then done; each in creation order
            v.into_iter().map(|(_, i)| i).collect()
        };
        let n_done = subs
            .iter()
            .filter(|s| self.store.tasks.iter().any(|t| t.id == **s && t.done))
            .count();

        let hover_id = ui.make_persistent_id(("card-hover", id));
        let was_hovered: bool = ui.ctx().data(|d| d.get_temp(hover_id).unwrap_or(false));
        let fill = if was_hovered && !editing { CARD_HOVER } else { CARD };
        let border = if editing { BORDER_FOCUS } else { BORDER };

        let resp = card_frame(border, fill).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = CHECK_GAP;
                if check(ui, done, CHECK_D, LH_TITLE).clicked() {
                    acts.push(Act::Toggle(id));
                }
                ui.vertical(|ui| {
                    // Leave room for the hover action in the top-right corner.
                    ui.set_width(ui.available_width() - HIT - s(1.0));
                    ui.spacing_mut().item_spacing.y = s(1.0);
                    let task = &mut self.store.tasks[idx];
                    if editing {
                        let focus = std::mem::take(&mut self.focus_edit);
                        let (changed, enter) =
                            edit_fields(ui, &mut task.title, &mut task.note, FS_TITLE, focus);
                        self.dirty |= changed;
                        if enter {
                            acts.push(Act::StopEdit(id));
                        }
                        ui.add_space(s(1.0));
                        ui.horizontal(|ui| {
                            ui.add_space(-CTRL_PAD_X); // optical: label aligns with the text column
                            if ghost_button(ui, "Apagar", DANGER, CTRL_RADIUS).clicked() {
                                acts.push(Act::Delete(id));
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new("Esc fecha").font(regular(FS_CAPTION)).color(FAINT));
                            });
                        });
                    } else {
                        let mut title = RichText::new(&task.title)
                            .font(semibold(FS_TITLE))
                            .line_height(Some(LH_TITLE))
                            .color(if done { MUTED } else { TEXT });
                        if done {
                            title = title.strikethrough();
                        }
                        let mut clicked = text_button(ui, title).clicked();
                        if !task.note.is_empty() {
                            let note = RichText::new(&task.note)
                                .font(regular(FS_BODY))
                                .line_height(Some(LH_BODY))
                                .color(if done { FAINT } else { MUTED });
                            clicked |= text_button(ui, note).clicked();
                        }
                        if !subs.is_empty() {
                            ui.label(
                                RichText::new(format!("{n_done}/{}", subs.len()))
                                    .font(regular(FS_CAPTION))
                                    .color(FAINT),
                            );
                        }
                        if clicked {
                            acts.push(Act::Edit(id));
                        }
                    }
                });
            });

            // Sub-cards span the card's padding box, so `SUB_RADIUS = CARD_RADIUS - CARD_PAD`
            // keeps their corners concentric with the card's.
            if !subs.is_empty() || self.adding_sub == Some(id) {
                ui.add_space(s(3.0));
                ui.spacing_mut().item_spacing.y = s(1.0);
                for sid in &subs {
                    self.sub_card(ui, *sid, acts);
                }
                if self.adding_sub == Some(id) {
                    self.sub_composer(ui, id);
                }
            }
        });

        let rect = resp.response.rect;
        let hovered = ui.rect_contains_pointer(rect);
        if hovered != was_hovered {
            ui.ctx().data_mut(|d| d.insert_temp(hover_id, hovered));
            ui.ctx().request_repaint();
        }

        // Hover action: add a sub-card (only on open top-level cards). The hit area is
        // registered every frame so the first click lands; it is painted only on hover.
        if !done {
            let r = Rect::from_min_size(
                pos2(rect.right() - CARD_PAD - HIT, rect.top() + CARD_PAD - (HIT - LH_TITLE) / 2.0),
                vec2(HIT, HIT),
            );
            let b = ui.interact(r, ui.make_persistent_id(("add-sub", id)), Sense::click());
            if hovered || editing || b.hovered() {
                let p = ui.painter();
                if b.hovered() {
                    p.rect_filled(r, theme::r(CTRL_RADIUS), SUB);
                }
                paint_plus(p, r.center(), 10.0, if b.hovered() { TEXT } else { MUTED });
            }
            if b.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Adicionar sub-task").clicked() {
                acts.push(Act::OpenSub(id));
            }
        }

        if editing && ui.input(|i| i.pointer.any_pressed()) {
            if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
                if !rect.contains(p) {
                    acts.push(Act::StopEdit(id));
                }
            }
        }
    }

    fn sub_card(&mut self, ui: &mut Ui, id: u64, acts: &mut Vec<Act>) {
        let Some(idx) = self.store.tasks.iter().position(|t| t.id == id) else { return };
        let editing = self.editing == Some(id);
        let resp = sub_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = CHECK_GAP_SUB;
                let done = self.store.tasks[idx].done;
                if check(ui, done, CHECK_D_SUB, LH_BODY).clicked() {
                    acts.push(Act::Toggle(id));
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = s(0.5);
                    let task = &mut self.store.tasks[idx];
                    if editing {
                        let focus = std::mem::take(&mut self.focus_edit);
                        let (changed, enter) =
                            edit_fields(ui, &mut task.title, &mut task.note, FS_BODY, focus);
                        self.dirty |= changed;
                        if enter {
                            acts.push(Act::StopEdit(id));
                        }
                        ui.add_space(s(1.0));
                        ui.horizontal(|ui| {
                            ui.add_space(-CTRL_PAD_X); // optical: label aligns with the text column
                            if ghost_button(ui, "Apagar", DANGER, concentric(SUB_RADIUS, SUB_PAD)).clicked() {
                                acts.push(Act::Delete(id));
                            }
                        });
                    } else {
                        let mut title = RichText::new(&task.title)
                            .font(medium(FS_BODY))
                            .line_height(Some(LH_BODY))
                            .color(if done { FAINT } else { TEXT });
                        if done {
                            title = title.strikethrough();
                        }
                        let mut clicked = text_button(ui, title).clicked();
                        if !task.note.is_empty() {
                            let note = RichText::new(&task.note)
                                .font(regular(FS_CAPTION))
                                .line_height(Some(s(4.0)))
                                .color(if done { FAINT } else { MUTED });
                            clicked |= text_button(ui, note).clicked();
                        }
                        if clicked {
                            acts.push(Act::Edit(id));
                        }
                    }
                });
            });
        });
        if editing && ui.input(|i| i.pointer.any_pressed()) {
            if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
                if !resp.response.rect.contains(p) {
                    acts.push(Act::StopEdit(id));
                }
            }
        }
    }

    fn sub_composer(&mut self, ui: &mut Ui, parent: u64) {
        sub_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = CHECK_GAP_SUB;
                plus_glyph(ui, CHECK_D_SUB, LH_BODY, MUTED);
                let t = ui.add(
                    TextEdit::singleline(&mut self.sub_title)
                        // Stable id: the list above grows on every Enter, and focus must stay here.
                        .id(ui.make_persistent_id(("sub-composer", parent)))
                        .frame(Frame::NONE)
                        .margin(m(0.0))
                        .font(medium(FS_BODY))
                        .text_color(TEXT)
                        .hint_text(RichText::new("Nova sub-task").color(FAINT))
                        .desired_width(f32::INFINITY),
                );
                if std::mem::take(&mut self.focus_sub) {
                    t.request_focus();
                }
                if t.lost_focus() {
                    let title = self.sub_title.trim().to_string();
                    let created = !title.is_empty();
                    if created {
                        self.store.add(title, String::new(), Some(parent));
                        self.sub_title.clear();
                        self.dirty = true;
                    }
                    if ui.input(|i| i.key_pressed(Key::Enter)) && created {
                        t.request_focus(); // keep adding: Enter, type, Enter…
                    } else {
                        self.adding_sub = None;
                    }
                }
            });
        });
    }

    #[cfg(feature = "shot")]
    fn shot(&mut self, ctx: &egui::Context) {
        let Ok(path) = std::env::var("TASKS_SHOT") else { return };
        self.frames += 1;
        if self.frames == script::last_frame() + 3 {
            ctx.request_screenshot(move |img| {
                let [w, h] = img.resolution();
                let bytes: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
                image::RgbaImage::from_raw(w as u32, h as u32, bytes)
                    .expect("size")
                    .save(&path)
                    .expect("save png");
                std::process::exit(0);
            });
        }
        ctx.request_repaint();
    }
}

// ── Components ───────────────────────────────────────────────────────────

fn card_frame(border: Color32, fill: Color32) -> Frame {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(HAIRLINE, border))
        .corner_radius(r(CARD_RADIUS))
        .inner_margin(m(CARD_PAD))
}

fn sub_frame() -> Frame {
    Frame::new().fill(SUB).corner_radius(r(SUB_RADIUS)).inner_margin(m(SUB_PAD))
}

/// Text that opens the editor when clicked.
fn text_button(ui: &mut Ui, text: RichText) -> Response {
    ui.add(Label::new(text).wrap().selectable(false).sense(Sense::click()))
        .on_hover_cursor(CursorIcon::Text)
}

/// Returns (changed, enter pressed in the title).
fn edit_fields(ui: &mut Ui, title: &mut String, note: &mut String, size: f32, focus: bool) -> (bool, bool) {
    let t = ui.add(
        TextEdit::singleline(title)
            .frame(Frame::NONE)
            .margin(m(0.0))
            .font(semibold(size))
            .text_color(TEXT)
            .hint_text(RichText::new("Título").color(FAINT))
            .desired_width(f32::INFINITY),
    );
    if focus {
        t.request_focus();
    }
    let n = ui.add(
        TextEdit::multiline(note)
            .frame(Frame::NONE)
            .margin(m(0.0))
            .font(regular(if size > FS_BODY { FS_BODY } else { FS_CAPTION }))
            .text_color(MUTED)
            .hint_text(RichText::new("Descrição").color(FAINT))
            .desired_rows(1)
            .desired_width(f32::INFINITY),
    );
    let enter = t.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    (t.changed() || n.changed(), enter)
}

/// `radius` follows the container: `concentric(container_radius, container_pad)`.
fn ghost_button(ui: &mut Ui, label: &str, color: Color32, radius: f32) -> Response {
    ui.add(
        egui::Button::new(RichText::new(label).font(medium(FS_CAPTION)).color(color))
            .fill(Color32::TRANSPARENT)
            .min_size(vec2(0.0, s(6.0))) // 24 = 16 line + 2 × 4 padding
            .corner_radius(r(radius)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

/// Apple-Reminders-style circular checkbox.
fn check(ui: &mut Ui, done: bool, d: f32, row_h: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(d, row_h), Sense::click());
    let c = rect.center();
    let p = ui.painter();
    let hovered = resp.hovered();
    if done {
        p.circle_filled(c, d / 2.0, ACCENT);
        paint_tick(p, c, d, Color32::WHITE);
    } else {
        let col = if hovered { MUTED } else { FAINT };
        p.circle_stroke(c, d / 2.0 - 0.75, Stroke::new(1.5, col));
        if hovered {
            paint_tick(p, c, d, FAINT);
        }
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn paint_tick(p: &egui::Painter, c: egui::Pos2, d: f32, col: Color32) {
    let pts = vec![
        c + vec2(-0.22 * d, 0.0),
        c + vec2(-0.06 * d, 0.16 * d),
        c + vec2(0.23 * d, -0.15 * d),
    ];
    p.add(egui::Shape::line(pts, Stroke::new(1.6, col)));
}

fn paint_plus(p: &egui::Painter, c: egui::Pos2, size: f32, col: Color32) {
    let h = size / 2.0;
    let st = Stroke::new(1.5, col);
    p.line_segment([c - vec2(h, 0.0), c + vec2(h, 0.0)], st);
    p.line_segment([c - vec2(0.0, h), c + vec2(0.0, h)], st);
}

/// Dashed-feel "+" in the checkbox slot, so the composer aligns with the cards.
fn plus_glyph(ui: &mut Ui, d: f32, row_h: f32, col: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(d, row_h), Sense::hover());
    paint_plus(ui.painter(), rect.center(), d * 0.5, col);
}

fn disclosure(ui: &mut Ui, open: bool, n: usize) -> Response {
    let resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = s(2.0);
            let (r, _) = ui.allocate_exact_size(vec2(s(3.0), LH_BODY), Sense::hover());
            let c = r.center();
            let h = 3.5;
            let pts = if open {
                vec![c + vec2(-h, -h / 2.0), c + vec2(0.0, h / 2.0), c + vec2(h, -h / 2.0)]
            } else {
                vec![c + vec2(-h / 2.0, -h), c + vec2(h / 2.0, 0.0), c + vec2(-h / 2.0, h)]
            };
            ui.painter().add(egui::Shape::line(pts, Stroke::new(1.5, MUTED)));
            ui.label(RichText::new("Concluídas").font(medium(FS_BODY)).color(MUTED));
            ui.label(RichText::new(n.to_string()).font(regular(FS_BODY)).color(FAINT));
        })
        .response;
    ui.interact(resp.rect, ui.make_persistent_id("done-toggle"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
