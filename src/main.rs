mod store;
mod theme;
#[cfg(feature = "shot")]
mod script;

use eframe::egui::{
    self, Align, Align2, Area, TextWrapMode, UiBuilder, CentralPanel, Color32, CursorIcon, Frame, Id, Key, Label, Layout,
    Order, Pos2, Rect, Response, Vec2, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, pos2, vec2,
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
/// Safe triangle: while the pointer is inside it and still moving, the submenu stays open.
/// If it rests there this long, the triangle lets go (same idea as macOS menus).
const SAFE_DWELL: f64 = 0.35;
/// Auto-scroll band at the top/bottom of the list while dragging.
const SCROLL_EDGE: f32 = s(12.0); // 48
/// Drag ghost: compact, offset down-right from the cursor.
const GHOST_W: f32 = 320.0;
const GHOST_OFFSET: f32 = s(3.0); // 12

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
    /// Drag and drop: new parent (None = main card), placed before this sibling (None = end).
    Drop(u64, Option<u64>, Option<u64>),
}

/// A card being dragged.
struct Drag {
    id: u64,
    width: f32,
    title: String,
    parent: Option<u64>,
    has_children: bool,
}

/// Where the dragged card would land, and how to show it.
#[derive(Clone, Copy)]
struct DropAt {
    parent: Option<u64>,
    before: Option<u64>,
    line: Option<(Pos2, Pos2)>, // insertion line
    ring: Option<Rect>,         // "drop into this card"
}

/// A drawn card or sub-card, recorded each frame for drop hit-testing (display order).
struct Slot {
    id: u64,
    parent: Option<u64>,
    rect: Rect,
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
    // Drag and drop
    drag: Option<Drag>,
    drop_at: Option<DropAt>,
    slots: Vec<Slot>,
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
            drag: None,
            drop_at: None,
            slots: Vec::new(),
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
                    // Into a card: at the end of its list. Out to the main list: on top.
                    let before = match parent {
                        Some(_) => None,
                        None => self.store.ordered(None, false).first().copied(),
                    };
                    if self.store.move_to(id, parent, before) {
                        self.appeared.insert(id, now);
                        self.dirty = true;
                    }
                }
                Act::Drop(id, parent, before) => {
                    if self.store.move_to(id, parent, before) {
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
        let targets: Vec<(u64, String)> = self
            .store
            .ordered(None, false) // same order as the list
            .into_iter()
            .filter(|o| *o != id && Some(*o) != parent)
            .filter_map(|o| self.store.tasks.iter().find(|t| t.id == o))
            .map(|o| (o.id, o.title.clone()))
            .collect();
        MenuInfo {
            id,
            done: t.is_some_and(|t| t.done),
            parent,
            has_children: self.store.has_children(id),
            targets,
        }
    }

    /// Decides where the dragged card lands for pointer `pos`, from this frame's slots.
    ///
    /// Over a card: the top and bottom bands insert before/after it; the middle drops it
    /// inside (becomes a sub-task). Over a sub-card: insert next to it in that card.
    /// Between cards: insert in the gap. Returns None when nothing would change.
    fn resolve_drop(&self, pos: Pos2) -> Option<DropAt> {
        let d = self.drag.as_ref()?;
        let can_nest = |target: u64| !d.has_children && target != d.id;
        let half = |gap: f32| gap / 2.0;

        // 1. Over a sub-card row
        for (i, sl) in self.slots.iter().enumerate() {
            let Some(par) = sl.parent else { continue };
            if sl.id == d.id || !sl.rect.contains(pos) || !can_nest(par) {
                continue;
            }
            let after = pos.y > sl.rect.center().y;
            let before = if after {
                self.slots[i + 1..].iter().find(|o| o.parent == Some(par)).map(|o| o.id)
            } else {
                Some(sl.id)
            };
            if before == Some(d.id) || (after && self.slots[i + 1..].first().is_some_and(|o| o.id == d.id)) {
                return None; // already there
            }
            let y = if after { sl.rect.bottom() + half(s(1.0)) } else { sl.rect.top() - half(s(1.0)) };
            return Some(DropAt {
                parent: Some(par),
                before,
                line: Some((pos2(sl.rect.left(), y), pos2(sl.rect.right(), y))),
                ring: None,
            });
        }

        // 2. Over a main card, or 3. in the gaps around them
        let mains: Vec<&Slot> = self.slots.iter().filter(|s| s.parent.is_none()).collect();
        let (first, last) = (mains.first()?, mains.last()?);
        let insert = |i: usize, after: bool| -> Option<DropAt> {
            let k = if after { i + 1 } else { i }; // insertion index
            if d.parent.is_none() {
                if let Some(j) = mains.iter().position(|m| m.id == d.id) {
                    if k == j || k == j + 1 {
                        return None; // same place
                    }
                }
            }
            let r = mains[i].rect;
            let y = if after { r.bottom() + half(CARD_GAP) } else { r.top() - half(CARD_GAP) };
            Some(DropAt {
                parent: None,
                before: mains.get(k).map(|m| m.id),
                line: Some((pos2(r.left(), y), pos2(r.right(), y))),
                ring: None,
            })
        };
        for (i, m) in mains.iter().enumerate() {
            if !m.rect.contains(pos) {
                continue;
            }
            let band = (m.rect.height() * 0.25).min(s(5.0)); // ≤ 20 pt
            let top = pos.y < m.rect.top() + band;
            let bottom = pos.y > m.rect.bottom() - band;
            if !top && !bottom && can_nest(m.id) && d.parent != Some(m.id) {
                return Some(DropAt { parent: Some(m.id), before: None, line: None, ring: Some(m.rect) });
            }
            if m.id == d.id {
                return None;
            }
            return insert(i, bottom || (!top && pos.y > m.rect.center().y));
        }
        if pos.y < first.rect.top() - SECTION_GAP || pos.y > last.rect.bottom() + SECTION_GAP {
            return None;
        }
        match mains.iter().position(|m| pos.y < m.rect.center().y) {
            Some(i) => insert(i, false),
            None => insert(mains.len() - 1, true),
        }
    }

    fn start_drag(&mut self, id: u64, rect: Rect) {
        if self.drag.is_some() {
            return;
        }
        let Some(t) = self.store.tasks.iter().find(|t| t.id == id) else { return };
        self.adding_sub = None;
        self.drag = Some(Drag {
            id,
            width: rect.width(),
            title: t.title.clone(),
            parent: t.parent,
            has_children: self.store.has_children(id),
        });
    }

    /// Insertion line or ring, drawn over the list.
    fn paint_drop(&self, ui: &Ui) {
        let Some(at) = self.drop_at else { return };
        let c = p();
        let pt = ui.painter();
        if let Some((a, b)) = at.line {
            pt.line_segment([a, b], Stroke::new(2.0, c.text));
            pt.circle_stroke(a, 3.0, Stroke::new(2.0, c.text));
        }
        if let Some(r) = at.ring {
            pt.rect_stroke(r, theme::r(CARD_RADIUS), Stroke::new(2.0, c.text), egui::StrokeKind::Inside);
        }
    }

    /// The card under the cursor: compact, lifted (the app's only other shadow), and it says
    /// what will happen when it is dropped.
    fn paint_ghost(&self, ctx: &egui::Context) {
        let (Some(d), Some(pos)) = (&self.drag, ctx.pointer_hover_pos()) else { return };
        let c = p();
        let hint = match self.drop_at {
            Some(DropAt { parent: Some(_), .. }) if d.parent.is_none() => Some("Vira sub-task"),
            Some(DropAt { parent: Some(par), .. }) if d.parent != Some(par) => Some("Muda de card"),
            Some(DropAt { parent: None, .. }) if d.parent.is_some() => Some("Vira card principal"),
            _ => None,
        };
        Area::new(Id::unique("drag-ghost"))
            .order(Order::Tooltip)
            .interactable(false)
            // Compact and beside the cursor: the insertion line sits at the cursor's height,
            // so the ghost never covers it.
            .fixed_pos({
                let w = d.width.min(GHOST_W);
                let right = ctx.content_rect().right() - s(2.0) - w;
                pos2((pos.x + GHOST_OFFSET).min(right), pos.y + GHOST_OFFSET)
            })
            .show(ctx, |ui| {
                Frame::new()
                    .fill(c.card)
                    .stroke(Stroke::new(HAIRLINE, c.line))
                    .corner_radius(r(CARD_RADIUS))
                    .inner_margin(m(CARD_PAD))
                    .shadow(ui.style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        ui.set_width(d.width.min(GHOST_W) - 2.0 * CARD_PAD);
                        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = CHECK_GAP;
                            check(ui, false, CHECK_D, LH_TITLE, false);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if let Some(h) = hint {
                                    ui.label(RichText::new(h).font(medium(FS_CAPTION)).color(c.muted));
                                }
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    ui.label(RichText::new(&d.title).font(semibold(FS_TITLE)).color(c.text));
                                });
                            });
                        });
                    });
            });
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

        // Drag: release drops, Esc cancels.
        if let Some(d) = &self.drag {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.drag = None;
                self.drop_at = None;
            } else if !ctx.input(|i| i.pointer.primary_down()) {
                let id = d.id;
                self.drag = None;
                if let Some(at) = self.drop_at.take() {
                    self.apply(vec![Act::Drop(id, at.parent, at.before)], now);
                }
            } else {
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
        }
        self.slots.clear();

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

                if self.drag.is_some() {
                    let pos = ui.ctx().pointer_hover_pos();
                    self.drop_at = pos.and_then(|p| self.resolve_drop(p));
                    self.paint_drop(ui);
                    // Auto-scroll near the edges, faster the closer you get.
                    if let Some(p) = pos {
                        let view = ui.clip_rect();
                        let up = (view.top() + SCROLL_EDGE - p.y) / SCROLL_EDGE;
                        let down = (p.y - (view.bottom() - SCROLL_EDGE)) / SCROLL_EDGE;
                        if up > 0.0 {
                            ui.scroll_with_delta_animation(vec2(0.0, 14.0 * up.min(1.0)), egui::style::ScrollAnimation::none());
                            ui.ctx().request_repaint();
                        } else if down > 0.0 {
                            ui.scroll_with_delta_animation(vec2(0.0, -14.0 * down.min(1.0)), egui::style::ScrollAnimation::none());
                            ui.ctx().request_repaint();
                        }
                    }
                }
            });
        });
        self.apply(acts, now);
        self.paint_ghost(&ctx);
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
        let open: Vec<u64> = self.store.ordered(None, false); // manual order; new ones on top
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
        // Open sub-cards in manual order, then the done ones.
        let mut subs: Vec<u64> = self.store.ordered(Some(id), false);
        subs.extend(self.store.ordered(Some(id), true));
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
        let dragging_me = self.drag.as_ref().is_some_and(|d| d.id == id);
        if dragging_me {
            opacity = 0.35; // the slot it came from
        }
        // Open cards can be dragged; done cards and cards being edited only take clicks.
        let draggable = !done && !editing && completing.is_none();
        let sense = if draggable { Sense::click_and_drag() } else { Sense::click() };

        let info = self.menu_info(id);
        let resp = ui.scope_builder(UiBuilder::new().sense(sense), |ui| {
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
                        self.sub_card(ui, *sid, id, !done, acts);
                    }
                    if self.adding_sub == Some(id) {
                        self.sub_composer(ui, id);
                    }
                }
            })
        });

        attach_menu(&resp.response, &info, acts);
        let rect = resp.inner.response.rect;
        let hovered = ui.rect_contains_pointer(rect) && self.drag.is_none();
        if !done {
            // Sub-card slots were pushed while drawing; the card goes before them.
            let at = self.slots.iter().rposition(|s| s.parent != Some(id)).map_or(0, |i| i + 1);
            self.slots.insert(at, Slot { id, parent: None, rect });
        }
        if draggable && resp.response.drag_started() {
            self.start_drag(id, rect);
        }

        // Hover action: add a sub-card (open top-level cards). The hit area is registered every
        // frame so the first click lands; it is painted only while the card is hovered.
        if !shown_done && !editing && self.drag.is_none() {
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

    fn sub_card(&mut self, ui: &mut Ui, id: u64, parent: u64, parent_open: bool, acts: &mut Vec<Act>) {
        let Some(idx) = self.store.tasks.iter().position(|t| t.id == id) else { return };
        let c = p();
        let editing = self.editing == Some(id);
        let info = self.menu_info(id);
        let sub_done = self.store.tasks[idx].done;
        let draggable = parent_open && !editing;
        let sense = if draggable { Sense::click_and_drag() } else { Sense::click() };
        let dragging_me = self.drag.as_ref().is_some_and(|d| d.id == id);
        let outer = ui.scope_builder(UiBuilder::new().sense(sense), |ui| {
            if dragging_me {
                ui.set_opacity(0.35);
            }
            sub_frame().show(ui, |ui| {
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
        if parent_open && !sub_done {
            self.slots.push(Slot { id, parent: Some(parent), rect: resp.response.rect });
        }
        if draggable && outer.response.drag_started() {
            self.start_drag(id, resp.response.rect);
        }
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
            if can {
                move_submenu(ui, label, info, acts);
            } else {
                ui.add_enabled_ui(false, |ui| {
                    menu_item(ui, label);
                });
            }
        }
        ui.add(egui::Separator::default().spacing(s(2.0)));
        if menu_item(ui, "Excluir") {
            acts.push(Act::Delete(id));
        }
    });
}

/// Submenu state, kept between frames.
#[derive(Clone, Copy)]
struct SubState {
    open: bool,
    apex: Pos2,       // last pointer position on the row: the triangle's tip
    still_since: f64, // when the pointer last stopped moving
    last_pass: u64,
    sub: Rect,        // the submenu, as drawn last frame
}

/// Is `p` inside triangle `a b c`? (sign of the three edge cross products)
fn in_triangle(p: Pos2, a: Pos2, b: Pos2, c: Pos2) -> bool {
    let cross = |o: Pos2, u: Pos2, v: Pos2| (u.x - o.x) * (v.y - o.y) - (u.y - o.y) * (v.x - o.x);
    let (d1, d2, d3) = (cross(p, a, b), cross(p, b, c), cross(p, c, a));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

/// "Mover para…" row with a safe triangle. From the moment the pointer leaves the row, a
/// triangle runs from that point to the submenu's near corners. Crossing other rows inside
/// it does not close the submenu, so a diagonal move toward it always lands.
fn move_submenu(ui: &mut Ui, label: &str, info: &MenuInfo, acts: &mut Vec<Act>) {
    let c = p();
    let ctx = ui.ctx().clone();
    let sid = Id::unique(("move-submenu", info.id));
    let pass = ctx.cumulative_pass_nr();
    let now = ctx.input(|i| i.time);
    let fresh = SubState { open: false, apex: Pos2::ZERO, still_since: now, last_pass: pass, sub: Rect::NOTHING };
    let mut st: SubState = ctx.data(|d| d.get_temp(sid)).unwrap_or(fresh);
    if st.last_pass + 1 < pass {
        st = fresh; // the menu was closed in between: start closed
    }
    st.last_pass = pass;

    let menu = ui.max_rect();
    let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), BTN_H), Sense::click());
    let pointer = ctx.pointer_hover_pos();
    if ctx.input(|i| i.pointer.delta() != Vec2::ZERO) {
        st.still_since = now;
    }
    if resp.hovered() || resp.clicked() {
        st.open = true;
        if let Some(p) = pointer {
            st.apex = p;
        }
    } else if st.open && st.sub.is_positive() {
        let in_sub = pointer.is_some_and(|p| st.sub.contains(p));
        let right = st.sub.left() >= menu.right();
        let edge_x = if right { st.sub.left() } else { st.sub.right() };
        let tri = pointer.is_some_and(|p| {
            in_triangle(p, st.apex, pos2(edge_x, st.sub.top()), pos2(edge_x, st.sub.bottom()))
        });
        let resting = now - st.still_since > SAFE_DWELL;
        let on_other_row = pointer.is_some_and(|p| menu.contains(p));
        if !in_sub && on_other_row && (!tri || resting) {
            st.open = false;
        } else if tri && !resting {
            // Check again once the dwell runs out, even if the pointer stops.
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(SAFE_DWELL));
        }
    }

    // Row: same metrics as `menu_item`, plus a chevron.
    let pt = ui.painter();
    if st.open || resp.hovered() {
        pt.rect_filled(row, r(CTRL_RADIUS), c.fill);
    }
    pt.text(
        pos2(row.left() + MENU_ITEM_PAD_X, row.center().y),
        Align2::LEFT_CENTER,
        label,
        regular(FS_BODY),
        c.text,
    );
    let ch = pos2(row.right() - MENU_ITEM_PAD_X - 2.0, row.center().y);
    pt.add(egui::Shape::line(
        vec![ch + vec2(-2.0, -3.5), ch + vec2(1.5, 0.0), ch + vec2(-2.0, 3.5)],
        Stroke::new(1.5, c.muted),
    ));

    let mut picked = false;
    if st.open {
        // Right of the menu if it fits, else left. First item lines up with this row.
        let w = MENU_W + 2.0 * MENU_PAD;
        let screen = ctx.content_rect();
        let gap = s(1.0);
        let right_x = menu.right() + MENU_PAD + gap;
        let x = if right_x + w <= screen.right() - s(2.0) { right_x } else { menu.left() - MENU_PAD - gap - w };
        let area = Area::new(sid)
            .order(Order::Foreground)
            .fixed_pos(pos2(x, row.top() - MENU_PAD))
            .show(&ctx, |ui| {
                Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(MENU_W);
                    ui.set_max_width(MENU_W);
                    menu_rhythm(ui);
                    for (tid, title) in &info.targets {
                        let b = ui.add(
                            egui::Button::new(RichText::new(title).font(regular(FS_BODY)).color(c.text))
                                .min_size(vec2(ui.available_width(), BTN_H)),
                        );
                        if b.clicked() {
                            acts.push(Act::Move(info.id, Some(*tid)));
                            picked = true;
                        }
                    }
                });
            });
        ctx.move_to_top(area.response.layer_id);
        st.sub = area.response.rect;
    }
    if picked {
        st.open = false;
        ui.close();
    }
    ctx.data_mut(|d| d.insert_temp(sid, st));
}

/// Rows touch (hover fill marks the row); every row, submenu included, is BTN_H tall.
fn menu_rhythm(ui: &mut Ui) {
    ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
    let sp = ui.spacing_mut();
    sp.item_spacing.y = 0.0;
    sp.interact_size.y = BTN_H;
    sp.button_padding = vec2(MENU_ITEM_PAD_X, CTRL_PAD_Y);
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
