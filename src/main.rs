mod store;
mod theme;
#[cfg(feature = "shot")]
mod script;

use eframe::egui::{
    self, Align, Align2, Area, TextWrapMode, UiBuilder, CentralPanel, Color32, CursorIcon, Frame, Id, Key, Label, Layout,
    Order, Rect, Response, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, pos2, vec2,
};
use std::collections::HashMap;
use store::{Store, Task};
use theme::*;

/// How long a checked card stays in place so you see the tick before it leaves (Apple Reminders).
const COMPLETE_DELAY: f64 = 0.8;
/// Fade used when a card appears or leaves.
const FADE: f64 = 0.2;
/// How long "Desfazer" stays available after deleting.
const UNDO_SECS: f64 = 5.0;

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
            let app = App::new();
            set_dark(app.store.dark);
            install_fonts(&cc.egui_ctx);
            apply(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

enum Act {
    Toggle(u64),
    Edit(u64),
    StopEdit(u64),
    Delete(u64),
    OpenSub(u64),
    Move(u64, Option<u64>),
}

/// What the right-click menu needs to know about a card, computed before drawing it.
struct MenuInfo {
    id: u64,
    done: bool,
    parent: Option<u64>,
    has_children: bool,
    /// Main open cards it can move into: (id, title).
    targets: Vec<(u64, String)>,
}

struct App {
    store: Store,
    dirty: bool,
    // Composer
    composer_open: bool,
    focus_composer: bool,
    composer_grace: u8,
    new_title: String,
    new_note: String,
    // Editing
    editing: Option<u64>,
    focus_edit: bool,
    adding_sub: Option<u64>,
    sub_title: String,
    focus_sub: bool,
    // Feedback
    appeared: HashMap<u64, f64>,
    completing: HashMap<u64, f64>,
    undo: Option<(Vec<Task>, f64)>,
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
            composer_open: false,
            focus_composer: false,
            composer_grace: 0,
            new_title: String::new(),
            new_note: String::new(),
            editing: None,
            focus_edit: false,
            adding_sub: None,
            sub_title: String::new(),
            focus_sub: false,
            appeared: HashMap::new(),
            completing: HashMap::new(),
            undo: None,
            show_done: false,
            #[cfg(feature = "shot")]
            frames: 0,
        };
        #[cfg(feature = "shot")]
        {
            app.show_done = std::env::var_os("TASKS_OPEN_DONE").is_some();
            app.editing = std::env::var("TASKS_EDIT").ok().and_then(|v| v.parse().ok());
            app.adding_sub = std::env::var("TASKS_ADD_SUB").ok().and_then(|v| v.parse().ok());
            app.composer_open = std::env::var_os("TASKS_COMPOSER").is_some();
            if let Ok(t) = std::env::var("TASKS_COMPOSER") {
                app.new_title = t;
            }
            if std::env::var_os("TASKS_DARK").is_some() {
                app.store.dark = true;
            }
        }
        app
    }

    fn open_composer(&mut self) {
        self.finish_edit();
        self.adding_sub = None;
        self.composer_open = true;
        self.focus_composer = true;
        self.composer_grace = 2;
    }

    fn close_composer(&mut self) {
        self.composer_open = false;
        self.new_title.clear();
        self.new_note.clear();
    }

    fn create(&mut self, now: f64) {
        let title = self.new_title.trim().to_string();
        if title.is_empty() {
            return;
        }
        let id = self.store.add(title, self.new_note.trim().to_string(), None);
        self.appeared.insert(id, now);
        self.new_title.clear();
        self.new_note.clear();
        self.focus_composer = true; // ready for the next one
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

    fn apply(&mut self, acts: Vec<Act>, now: f64) {
        for a in acts {
            match a {
                Act::Toggle(id) => {
                    let Some(t) = self.store.tasks.iter().find(|t| t.id == id) else { continue };
                    if t.parent.is_none() && !t.done {
                        // Open card: show the tick first, move it a moment later. Click again to cancel.
                        if self.completing.remove(&id).is_none() {
                            self.completing.insert(id, now);
                        }
                    } else {
                        self.store.toggle(id);
                        self.dirty = true;
                    }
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
                    if self.editing == Some(id) {
                        self.editing = None;
                    }
                    let gone = self.store.delete(id);
                    self.undo = Some((gone, now));
                    self.dirty = true;
                }
                Act::Move(id, parent) => {
                    if self.editing == Some(id) {
                        self.finish_edit();
                    }
                    if self.store.set_parent(id, parent) {
                        self.appeared.insert(id, now);
                        self.dirty = true;
                    }
                }
                Act::OpenSub(id) => {
                    self.finish_edit();
                    self.adding_sub = Some(id);
                    self.sub_title.clear();
                    self.focus_sub = true;
                }
            }
        }
    }

    fn menu_info(&self, id: u64) -> MenuInfo {
        let t = self.store.tasks.iter().find(|t| t.id == id);
        let parent = t.and_then(|t| t.parent);
        let mut targets: Vec<(u64, String)> = self
            .store
            .tasks
            .iter()
            .filter(|o| o.parent.is_none() && !o.done && o.id != id && Some(o.id) != parent)
            .map(|o| (o.id, o.title.clone()))
            .collect();
        targets.sort_unstable_by(|a, b| b.0.cmp(&a.0)); // same order as the list
        MenuInfo {
            id,
            done: t.is_some_and(|t| t.done),
            parent,
            has_children: self.store.has_children(id),
            targets,
        }
    }

    fn undo_delete(&mut self) {
        if let Some((tasks, _)) = self.undo.take() {
            self.store.restore(tasks);
            self.dirty = true;
        }
    }

    fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.store.dark = !self.store.dark;
        set_dark(self.store.dark);
        apply(ctx);
        self.dirty = true;
    }
}

impl eframe::App for App {
    /// Closing the window mid-animation still keeps what you checked and what you typed.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        for id in std::mem::take(&mut self.completing).into_keys() {
            self.store.toggle(id);
        }
        self.finish_edit();
        self.store.save();
    }

    #[cfg(feature = "shot")]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        script::inject(self.frames, raw);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        let now = ctx.input(|i| i.time);
        if is_dark() != self.store.dark {
            set_dark(self.store.dark);
            apply(&ctx);
        }

        // Timers: finish completions, expire undo, schedule the next repaint only when needed.
        let due: Vec<u64> = self
            .completing
            .iter()
            .filter(|(_, t0)| now - **t0 >= COMPLETE_DELAY)
            .map(|(id, _)| *id)
            .collect();
        for id in due {
            self.completing.remove(&id);
            self.store.toggle(id);
            self.dirty = true;
        }
        if !self.completing.is_empty() {
            ctx.request_repaint();
        }
        self.appeared.retain(|_, t0| now - *t0 < FADE);
        if let Some((_, t0)) = &self.undo {
            let left = UNDO_SECS - (now - t0);
            if left <= 0.0 {
                self.undo = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
        }

        // Keyboard
        let nothing_focused = ctx.memory(|m| m.focused().is_none());
        if nothing_focused && ctx.input(|i| i.key_pressed(Key::N) && i.modifiers.is_none()) {
            self.open_composer();
        }
        if ctx.input(|i| i.key_pressed(Key::Z) && i.modifiers.command) && self.undo.is_some() {
            self.undo_delete();
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.editing.is_some() {
                self.finish_edit();
            } else if self.adding_sub.is_some() {
                self.adding_sub = None;
            } else if self.composer_open {
                self.close_composer();
            }
        }

        let mut acts = Vec::new();
        CentralPanel::default().frame(Frame::new().fill(p().bg)).show(ui, |ui| {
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
                        self.page(ui, &mut acts, now);
                    });
                });
                // Room so the toast never covers the last card.
                ui.add_space(PAGE_MARGIN_Y + if self.undo.is_some() { s(12.0) } else { 0.0 });
            });
        });
        self.apply(acts, now);
        self.toast(&ctx);

        if self.dirty {
            self.store.save();
            self.dirty = false;
        }

        #[cfg(feature = "shot")]
        self.shot(&ctx);
    }
}

impl App {
    fn page(&mut self, ui: &mut Ui, acts: &mut Vec<Act>, now: f64) {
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

        // ── Header: large title, open count, theme toggle ──
        let pending = open.len() - self.completing.len().min(open.len());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = s(2.0);
            ui.label(
                RichText::new("Tasks")
                    .font(semibold(FS_H1))
                    .extra_letter_spacing(H1_TRACKING)
                    .color(p().text),
            );
            ui.label(
                RichText::new(pending.to_string())
                    .font(regular(FS_H1))
                    .extra_letter_spacing(H1_TRACKING)
                    .color(p().line),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme_button(ui).clicked() {
                    let ctx = ui.ctx().clone();
                    self.toggle_theme(&ctx);
                }
            });
        });
        ui.add_space(s(6.0));

        // ── Composer ──
        self.composer(ui, now);
        ui.add_space(SECTION_GAP);

        // ── Open cards ──
        if open.is_empty() && !self.composer_open {
            ui.label(RichText::new("Nada pendente.").font(regular(FS_BODY)).color(p().faint));
        }
        for (i, id) in open.iter().enumerate() {
            if i > 0 {
                ui.add_space(CARD_GAP);
            }
            self.card(ui, *id, acts, now);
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
                    self.card(ui, *id, acts, now);
                }
            }
        }
    }

    fn composer(&mut self, ui: &mut Ui, now: f64) {
        let c = p();
        if !self.composer_open {
            // Collapsed: one quiet row. The whole row opens the composer.
            let resp = card_frame(Color32::TRANSPARENT, c.card).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = CHECK_GAP;
                    plus_glyph(ui, CHECK_D, LH_TITLE, c.faint);
                    ui.label(RichText::new("Nova task").font(regular(FS_TITLE)).color(c.faint));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| keycap(ui, "N"));
                });
            });
            let hit = ui
                .interact(resp.response.rect, Id::unique("composer-open"), Sense::click())
                .on_hover_cursor(CursorIcon::Text);
            if hit.hovered() {
                ui.painter().rect_stroke(
                    resp.response.rect,
                    r(CARD_RADIUS),
                    Stroke::new(HAIRLINE, c.line),
                    egui::StrokeKind::Inside,
                );
            }
            if hit.clicked() {
                self.open_composer();
            }
            return;
        }

        let title_id = Id::unique("composer-title");
        let note_id = Id::unique("composer-note");
        let mut create = false;
        let mut cancel = false;
        card_frame(c.line, c.card).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = CHECK_GAP;
                // The empty circle previews what this becomes.
                check(ui, false, CHECK_D, LH_TITLE, false);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = s(1.0);
                    let t = ui.add(
                        TextEdit::singleline(&mut self.new_title)
                            .id(title_id)
                            .frame(Frame::NONE)
                            .margin(m(0.0))
                            .font(semibold(FS_TITLE))
                            .text_color(c.text)
                            .hint_text(RichText::new("O que precisa ser feito?").color(c.faint))
                            .desired_width(f32::INFINITY),
                    );
                    if std::mem::take(&mut self.focus_composer) {
                        t.request_focus();
                    }
                    if t.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        create = true;
                    }
                    let n = ui.add(
                        TextEdit::multiline(&mut self.new_note)
                            .id(note_id)
                            .frame(Frame::NONE)
                            .margin(m(0.0))
                            .font(regular(FS_BODY))
                            .text_color(c.muted)
                            .hint_text(RichText::new("Descrição (opcional)").color(c.faint))
                            .desired_rows(1)
                            .desired_width(f32::INFINITY),
                    );
                    if n.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.command) {
                        create = true;
                    }
                    ui.add_space(s(2.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = s(1.0);
                        ui.label(
                            RichText::new("Enter para criar")
                                .font(regular(FS_CAPTION))
                                .color(c.faint),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let can = !self.new_title.trim().is_empty();
                            if primary_button(ui, "Criar", can).clicked() {
                                create = true;
                            }
                            if ghost_button(ui, "Cancelar", c.muted, CTRL_RADIUS).clicked() {
                                cancel = true;
                            }
                        });
                    });
                });
            });
        });
        if create {
            self.create(now);
        }
        if cancel {
            self.close_composer();
            return;
        }
        // Clicking away from an empty composer closes it; a draft stays open.
        let focused = ui.ctx().memory(|m| m.has_focus(title_id) || m.has_focus(note_id));
        if self.composer_grace > 0 {
            self.composer_grace -= 1;
        } else if !focused
            && !self.focus_composer
            && self.new_title.trim().is_empty()
            && self.new_note.trim().is_empty()
        {
            self.composer_open = false;
        }
    }

    fn card(&mut self, ui: &mut Ui, id: u64, acts: &mut Vec<Act>, now: f64) {
        let Some(idx) = self.store.tasks.iter().position(|t| t.id == id) else { return };
        let c = p();
        let done = self.store.tasks[idx].done;
        let completing = self.completing.get(&id).copied();
        let shown_done = done || completing.is_some();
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

        // Motion that answers an action: fade in when created, fade out when completed.
        let mut opacity = 1.0;
        if let Some(t0) = self.appeared.get(&id) {
            opacity = ((now - t0) / FADE).clamp(0.0, 1.0) as f32;
            ui.ctx().request_repaint();
        }
        if let Some(t0) = completing {
            let out = ((now - t0 - (COMPLETE_DELAY - FADE)) / FADE).clamp(0.0, 1.0) as f32;
            opacity = 1.0 - out;
        }

        let info = self.menu_info(id);
        let resp = ui.scope_builder(UiBuilder::new().sense(Sense::click()), |ui| {
            ui.set_opacity(opacity);
            card_frame(if editing { c.line } else { Color32::TRANSPARENT }, c.card).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = CHECK_GAP;
                    let ck = check(ui, shown_done, CHECK_D, LH_TITLE, true);
                    attach_menu(&ck, &info, acts);
                    if ck.clicked() {
                        acts.push(Act::Toggle(id));
                    }
                    ui.vertical(|ui| {
                        // Leave room for the hover "+" in the top-right corner (hidden while editing).
                        if !editing {
                            ui.set_width(ui.available_width() - HIT - s(1.0));
                        }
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
                            ui.add_space(s(2.0));
                            edit_footer(ui, id, !done, acts);
                        } else {
                            let title = RichText::new(&task.title)
                                .font(semibold(FS_TITLE))
                                .line_height(Some(LH_TITLE))
                                .color(if shown_done { c.faint } else { c.text });
                            let tr = text_button(ui, title);
                            attach_menu(&tr, &info, acts);
                            let mut clicked = tr.clicked();
                            if !task.note.is_empty() {
                                let note = RichText::new(&task.note)
                                    .font(regular(FS_BODY))
                                    .line_height(Some(LH_BODY))
                                    .color(if shown_done { c.line } else { c.muted });
                                let nr = text_button(ui, note);
                                attach_menu(&nr, &info, acts);
                                clicked |= nr.clicked();
                            }
                            if !subs.is_empty() {
                                ui.label(
                                    RichText::new(format!("{n_done} de {}", subs.len()))
                                        .font(regular(FS_CAPTION))
                                        .color(c.faint),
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
            })
        });

        attach_menu(&resp.response, &info, acts);
        let rect = resp.inner.response.rect;
        let hovered = ui.rect_contains_pointer(rect);

        // Hover action: add a sub-card (open top-level cards). The hit area is registered every
        // frame so the first click lands; it is painted only while the card is hovered.
        if !shown_done && !editing {
            let r = Rect::from_min_size(
                pos2(rect.right() - CARD_PAD - HIT, rect.top() + CARD_PAD - (HIT - LH_TITLE) / 2.0),
                vec2(HIT, HIT),
            );
            let b = ui.interact(r, Id::unique(("add-sub", id)), Sense::click());
            if hovered || b.hovered() {
                let pt = ui.painter();
                if b.hovered() {
                    pt.rect_filled(r, theme::r(CTRL_RADIUS), c.fill);
                }
                paint_plus(pt, r.center(), 10.0, if b.hovered() { c.text } else { c.faint });
            }
            if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                acts.push(Act::OpenSub(id));
            }
        }

        if editing && ui.input(|i| i.pointer.any_pressed()) {
            if let Some(pp) = ui.input(|i| i.pointer.interact_pos()) {
                if !rect.contains(pp) {
                    acts.push(Act::StopEdit(id));
                }
            }
        }
    }

    fn sub_card(&mut self, ui: &mut Ui, id: u64, acts: &mut Vec<Act>) {
        let Some(idx) = self.store.tasks.iter().position(|t| t.id == id) else { return };
        let c = p();
        let editing = self.editing == Some(id);
        let info = self.menu_info(id);
        let outer = ui.scope_builder(UiBuilder::new().sense(Sense::click()), |ui| { sub_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = CHECK_GAP_SUB;
                let done = self.store.tasks[idx].done;
                let ck = check(ui, done, CHECK_D_SUB, LH_BODY, true);
                attach_menu(&ck, &info, acts);
                if ck.clicked() {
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
                        edit_footer(ui, id, false, acts);
                    } else {
                        let title = RichText::new(&task.title)
                            .font(medium(FS_BODY))
                            .line_height(Some(LH_BODY))
                            .color(if done { c.faint } else { c.text });
                        let tr = text_button(ui, title);
                            attach_menu(&tr, &info, acts);
                            let mut clicked = tr.clicked();
                        if !task.note.is_empty() {
                            let note = RichText::new(&task.note)
                                .font(regular(FS_CAPTION))
                                .line_height(Some(s(4.0)))
                                .color(if done { c.line } else { c.muted });
                            let nr = text_button(ui, note);
                                attach_menu(&nr, &info, acts);
                                clicked |= nr.clicked();
                        }
                        if clicked {
                            acts.push(Act::Edit(id));
                        }
                    }
                });
            });
        }) });
        attach_menu(&outer.response, &info, acts);
        let resp = outer.inner;
        if editing && ui.input(|i| i.pointer.any_pressed()) {
            if let Some(pp) = ui.input(|i| i.pointer.interact_pos()) {
                if !resp.response.rect.contains(pp) {
                    acts.push(Act::StopEdit(id));
                }
            }
        }
    }

    fn sub_composer(&mut self, ui: &mut Ui, parent: u64) {
        let c = p();
        sub_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = CHECK_GAP_SUB;
                check(ui, false, CHECK_D_SUB, LH_BODY, false);
                let t = ui.add(
                    TextEdit::singleline(&mut self.sub_title)
                        // Stable id: the list above grows on every Enter, and focus must stay here.
                        .id(Id::unique(("sub-composer", parent)))
                        .frame(Frame::NONE)
                        .margin(m(0.0))
                        .font(medium(FS_BODY))
                        .text_color(c.text)
                        .hint_text(RichText::new("Nova sub-task").color(c.faint))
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

    /// Bottom pill after a delete, with undo. Inverted colors so it reads as transient.
    fn toast(&mut self, ctx: &egui::Context) {
        let Some((tasks, _)) = &self.undo else { return };
        let c = p();
        let label = if tasks.len() > 1 { "Task e sub-tasks apagadas" } else { "Task apagada" };
        let mut undo = false;
        Area::new(Id::unique("toast"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -s(6.0)))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(c.text)
                    .corner_radius(r(TOAST_RADIUS))
                    .inner_margin(egui::Margin::symmetric(TOAST_PAD_X as i8, TOAST_PAD_Y as i8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = s(4.0);
                            ui.label(RichText::new(label).font(regular(FS_BODY)).color(c.on_text));
                            let b = ui
                                .add(
                                    Label::new(
                                        RichText::new("Desfazer").font(semibold(FS_BODY)).color(c.on_text),
                                    )
                                    .selectable(false)
                                    .sense(Sense::click()),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            undo = b.clicked();
                        });
                    });
            });
        if undo {
            self.undo_delete();
        }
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

/// Right-click menu for a card or sub-card. Attached to every part of the card that takes
/// clicks (container, title, description, checkbox), so a right-click anywhere opens it.
fn attach_menu(resp: &Response, info: &MenuInfo, acts: &mut Vec<Act>) {
    resp.context_menu(|ui| {
        let c = p();
        ui.set_min_width(MENU_W);
        ui.set_max_width(MENU_W);
        menu_rhythm(ui);
        let id = info.id;
        if menu_item(ui, if info.done { "Reabrir" } else { "Concluir" }) {
            acts.push(Act::Toggle(id));
        }
        if menu_item(ui, "Editar") {
            acts.push(Act::Edit(id));
        }
        if info.parent.is_none() && !info.done && menu_item(ui, "Adicionar sub-task") {
            acts.push(Act::OpenSub(id));
        }
        if !info.done || info.parent.is_some() {
            if info.parent.is_some() && menu_item(ui, "Tornar card principal") {
                acts.push(Act::Move(id, None));
            }
            // One level deep: a card that has sub-tasks cannot go inside another.
            let can = !info.has_children && !info.targets.is_empty();
            let label = if info.parent.is_some() { "Mover para outro card" } else { "Mover para dentro de" };
            ui.add_enabled_ui(can, |ui| {
                ui.menu_button(RichText::new(label).font(regular(FS_BODY)).color(c.text), |ui| {
                    ui.set_min_width(MENU_W);
                    ui.set_max_width(MENU_W);
                    menu_rhythm(ui);
                    for (tid, title) in &info.targets {
                        if menu_item(ui, title) {
                            acts.push(Act::Move(id, Some(*tid)));
                        }
                    }
                });
            });
        }
        ui.add(egui::Separator::default().spacing(s(2.0)));
        if menu_item(ui, "Excluir") {
            acts.push(Act::Delete(id));
        }
    });
}

/// Rows touch (hover fill marks the row); every row, submenu included, is BTN_H tall.
fn menu_rhythm(ui: &mut Ui) {
    ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
    let sp = ui.spacing_mut();
    sp.item_spacing.y = 0.0;
    sp.interact_size.y = BTN_H;
}

fn menu_item(ui: &mut Ui, label: &str) -> bool {
    let b = ui.add(
        egui::Button::new(RichText::new(label).font(regular(FS_BODY)).color(p().text))
            .min_size(vec2(ui.available_width(), BTN_H)),
    );
    if b.clicked() {
        ui.close();
        true
    } else {
        false
    }
}

fn card_frame(border: Color32, fill: Color32) -> Frame {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(HAIRLINE, border))
        .corner_radius(r(CARD_RADIUS))
        .inner_margin(m(CARD_PAD))
}

fn sub_frame() -> Frame {
    Frame::new().fill(p().sub).corner_radius(r(SUB_RADIUS)).inner_margin(m(SUB_PAD))
}

/// Text that opens the editor when clicked.
fn text_button(ui: &mut Ui, text: RichText) -> Response {
    ui.add(Label::new(text).wrap().selectable(false).sense(Sense::click()))
        .on_hover_cursor(CursorIcon::Text)
}

/// Returns (changed, enter pressed in the title).
fn edit_fields(ui: &mut Ui, title: &mut String, note: &mut String, size: f32, focus: bool) -> (bool, bool) {
    let c = p();
    let t = ui.add(
        TextEdit::singleline(title)
            .frame(Frame::NONE)
            .margin(m(0.0))
            .font(semibold(size))
            .text_color(c.text)
            .hint_text(RichText::new("Título").color(c.faint))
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
            .text_color(c.muted)
            .hint_text(RichText::new("Descrição (opcional)").color(c.faint))
            .desired_rows(1)
            .desired_width(f32::INFINITY),
    );
    let enter = t.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    (t.changed() || n.changed(), enter)
}

/// Edit actions: delete and add sub-task on the left, "Pronto" closes on the right.
fn edit_footer(ui: &mut Ui, id: u64, can_add_sub: bool, acts: &mut Vec<Act>) {
    let c = p();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(-CTRL_PAD_X); // optical: first label aligns with the text column
        if ghost_button(ui, "Apagar", c.muted, CTRL_RADIUS).clicked() {
            acts.push(Act::Delete(id));
        }
        if can_add_sub && ghost_button(ui, "Adicionar sub-task", c.muted, CTRL_RADIUS).clicked() {
            acts.push(Act::OpenSub(id));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if primary_button(ui, "Pronto", true).clicked() {
                acts.push(Act::StopEdit(id));
            }
        });
    });
}

/// `radius` follows the container: `concentric(container_radius, container_pad)`.
fn ghost_button(ui: &mut Ui, label: &str, color: Color32, radius: f32) -> Response {
    ui.add(
        egui::Button::new(RichText::new(label).font(medium(FS_BODY)).color(color))
            .fill(Color32::TRANSPARENT)
            .min_size(vec2(0.0, BTN_H))
            .corner_radius(r(radius)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

/// Ink-filled button: the one action that finishes the current step.
fn primary_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let c = p();
    let (fill, fg) = if enabled { (c.text, c.on_text) } else { (c.fill, c.faint) };
    let b = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).font(medium(FS_BODY)).color(fg))
            .fill(fill)
            .min_size(vec2(0.0, BTN_H))
            .corner_radius(r(CTRL_RADIUS)),
    );
    if enabled { b.on_hover_cursor(CursorIcon::PointingHand) } else { b }
}

/// Small key hint, e.g. the "N" shortcut on the collapsed composer.
fn keycap(ui: &mut Ui, key: &str) {
    let c = p();
    let (rect, _) = ui.allocate_exact_size(vec2(KEYCAP, KEYCAP), Sense::hover());
    ui.painter().rect_stroke(
        rect,
        r(CTRL_RADIUS),
        Stroke::new(HAIRLINE, c.line),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, key, medium(FS_CAPTION), c.faint);
}

/// Apple-Reminders-style circular checkbox. `interactive: false` draws it as a preview.
fn check(ui: &mut Ui, done: bool, d: f32, row_h: f32, interactive: bool) -> Response {
    let c = p();
    let sense = if interactive { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(d, row_h), sense);
    let ctr = rect.center();
    let pt = ui.painter();
    let hovered = interactive && resp.hovered();
    if done {
        pt.circle_filled(ctr, d / 2.0, c.text);
        paint_tick(pt, ctr, d, c.on_text);
    } else {
        let col = if hovered { c.faint } else { c.line };
        pt.circle_stroke(ctr, d / 2.0 - 0.75, Stroke::new(1.5, col));
        if hovered {
            paint_tick(pt, ctr, d, c.line);
        }
    }
    if interactive { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

fn paint_tick(pt: &egui::Painter, c: egui::Pos2, d: f32, col: Color32) {
    let pts = vec![
        c + vec2(-0.22 * d, 0.0),
        c + vec2(-0.06 * d, 0.16 * d),
        c + vec2(0.23 * d, -0.15 * d),
    ];
    pt.add(egui::Shape::line(pts, Stroke::new(1.6, col)));
}

fn paint_plus(pt: &egui::Painter, c: egui::Pos2, size: f32, col: Color32) {
    let h = size / 2.0;
    let st = Stroke::new(1.5, col);
    pt.line_segment([c - vec2(h, 0.0), c + vec2(h, 0.0)], st);
    pt.line_segment([c - vec2(0.0, h), c + vec2(0.0, h)], st);
}

fn plus_glyph(ui: &mut Ui, d: f32, row_h: f32, col: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(d, row_h), Sense::hover());
    paint_plus(ui.painter(), rect.center(), d * 0.5, col);
}

/// Round icon button: moon in light mode (go dark), sun in dark mode (go light).
fn theme_button(ui: &mut Ui) -> Response {
    let c = p();
    let (rect, resp) = ui.allocate_exact_size(vec2(ICON_BTN, ICON_BTN), Sense::click());
    let pt = ui.painter();
    let ctr = rect.center();
    let hovered = resp.hovered();
    let under = if hovered { c.fill } else { c.bg };
    if hovered {
        pt.circle_filled(ctr, ICON_BTN / 2.0, c.fill);
    }
    let fg = if hovered { c.text } else { c.muted };
    if is_dark() {
        pt.circle_filled(ctr, 3.5, fg);
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::TAU / 8.0;
            let dir = vec2(a.cos(), a.sin());
            pt.line_segment([ctr + dir * 6.0, ctr + dir * 8.0], Stroke::new(1.5, fg));
        }
    } else {
        pt.circle_filled(ctr, 7.0, fg);
        pt.circle_filled(ctr + vec2(3.5, -3.0), 6.0, under);
    }
    // No tooltip: egui tooltips swallow the next click elsewhere.
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn disclosure(ui: &mut Ui, open: bool, n: usize) -> Response {
    let c = p();
    let resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = s(2.0);
            let (rr, _) = ui.allocate_exact_size(vec2(s(3.0), LH_BODY), Sense::hover());
            let ctr = rr.center();
            let h = 3.5;
            let pts = if open {
                vec![ctr + vec2(-h, -h / 2.0), ctr + vec2(0.0, h / 2.0), ctr + vec2(h, -h / 2.0)]
            } else {
                vec![ctr + vec2(-h / 2.0, -h), ctr + vec2(h / 2.0, 0.0), ctr + vec2(-h / 2.0, h)]
            };
            ui.painter().add(egui::Shape::line(pts, Stroke::new(1.5, c.muted)));
            ui.label(RichText::new("Concluídas").font(medium(FS_BODY)).color(c.muted));
            ui.label(RichText::new(n.to_string()).font(regular(FS_BODY)).color(c.faint));
        })
        .response;
    ui.interact(resp.rect, Id::unique("done-toggle"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
