// Aplicación gráfica: sin ventana de consola detrás. Los modos de línea de
// comandos (--scan, --set, --version) se enganchan a la consola que los lanzó.
#![windows_subsystem = "windows"]

mod catalog;
mod native;
mod scan;

use catalog::{Impact, Recommendation};
use eframe::egui;
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id, Layout,
    Margin, Rect, RichText, Sense, Shadow, Stroke, StrokeKind, TextureHandle,
};
use scan::{Entry, SourceKind};
use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Arc};
use std::time::Duration;

// ------------------------------------------------------------------ tokens
const GROUND: Color32 = Color32::from_rgb(0xF2, 0xF4, 0xF6);
const SURFACE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const RAISED: Color32 = Color32::from_rgb(0xF6, 0xF7, 0xF9);
const HOVER: Color32 = Color32::from_rgb(0xFA, 0xFB, 0xFC);
const ACTIVE_BG: Color32 = Color32::from_rgb(0xE5, 0xE9, 0xEC);
const BORDER: Color32 = Color32::from_rgb(0xE1, 0xE5, 0xE8);
const RULE: Color32 = Color32::from_rgb(0xEC, 0xEE, 0xF0);
const CONTROL: Color32 = Color32::from_rgb(0xC5, 0xCA, 0xCE);
const INK: Color32 = Color32::from_rgb(0x14, 0x17, 0x1A);
const MUTED: Color32 = Color32::from_rgb(0x56, 0x5C, 0x62);
const FAINT: Color32 = Color32::from_rgb(0x86, 0x8C, 0x92);
const ACCENT: Color32 = Color32::from_rgb(0x15, 0x76, 0x8C);
const ACCENT_DEEP: Color32 = Color32::from_rgb(0x0D, 0x52, 0x63);
const ACCENT_SOFT: Color32 = Color32::from_rgb(0xE6, 0xF2, 0xF5);
const MINT: Color32 = Color32::from_rgb(0x7E, 0xF2, 0xC6);
const POS: Color32 = Color32::from_rgb(0x1F, 0x8A, 0x5B);
const NEG: Color32 = Color32::from_rgb(0xC2, 0x35, 0x2E);
const WARN: Color32 = Color32::from_rgb(0xC0, 0x84, 0x1A);
const SEG_LEAVE: Color32 = Color32::from_rgb(0xC9, 0xCE, 0xD3);

const PILL_GREEN: (Color32, Color32) = (Color32::from_rgb(0xE4, 0xF4, 0xEB), Color32::from_rgb(0x1C, 0x66, 0x43));
const PILL_AMBER: (Color32, Color32) = (Color32::from_rgb(0xFC, 0xF0, 0xD6), Color32::from_rgb(0x84, 0x55, 0x00));
const PILL_GREY: (Color32, Color32) = (Color32::from_rgb(0xEC, 0xEF, 0xF1), Color32::from_rgb(0x48, 0x4E, 0x54));

/// Tintes pálidos para los monogramas de programas sin icono (identidad, no datos).
const MONO: [(Color32, Color32); 6] = [
    (Color32::from_rgb(0xE4, 0xF0, 0xFB), Color32::from_rgb(0x24, 0x5E, 0x96)),
    (Color32::from_rgb(0xE6, 0xF4, 0xEC), Color32::from_rgb(0x22, 0x6B, 0x47)),
    (Color32::from_rgb(0xFB, 0xEE, 0xE2), Color32::from_rgb(0x8C, 0x4B, 0x14)),
    (Color32::from_rgb(0xF0, 0xEA, 0xF8), Color32::from_rgb(0x5B, 0x3F, 0x8C)),
    (Color32::from_rgb(0xE3, 0xF3, 0xF4), Color32::from_rgb(0x15, 0x66, 0x6E)),
    (Color32::from_rgb(0xFA, 0xE8, 0xEC), Color32::from_rgb(0x8E, 0x2F, 0x45)),
];

const ICON_RGBA: &[u8] = include_bytes!("../assets/icon-128.rgba");

fn stroke(width: f32, color: Color32) -> Stroke { Stroke::new(width, color) }
fn regular(size: f32) -> FontId { FontId::new(size, FontFamily::Proportional) }
fn semibold(size: f32) -> FontId { FontId::new(size, FontFamily::Name("semibold".into())) }
fn mono(size: f32) -> FontId { FontId::new(size, FontFamily::Monospace) }

// ------------------------------------------------------------------ estado
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab { Resumen, Aplicaciones, Servicios, Tareas, Desactivados }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter { Todas, Seguras, Terceros, AltoImpacto }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort { Nombre, Impacto }

#[derive(Clone)]
enum ToastAction { None, Undo(Vec<(String, bool)>), Admin }

struct Toast { text: String, error: bool, action: ToastAction, until: f64 }

enum Dialog {
    DisableOne(String),
    BulkOff(HashSet<String>),
    BulkOn,
}

struct App {
    entries: Vec<Entry>,
    base_ready: bool,
    tasks_ready: bool,
    rx: Option<mpsc::Receiver<Msg>>,
    tab: Tab,
    search: String,
    filter: Filter,
    sort: Sort,
    expanded: Option<String>,
    hovered: Option<String>,
    dialog: Option<Dialog>,
    /// El diálogo ya se pintó una vez: el clic que lo abre no debe cerrarlo.
    dialog_shown: bool,
    toast: Option<Toast>,
    admin: bool,
    show_ms_services: bool,
    logo: TextureHandle,
    icons: HashMap<String, TextureHandle>,
}

fn load_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::path::PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into())).join("Fonts");
    let mut add = |name: &str, file: &str| -> bool {
        match std::fs::read(dir.join(file)) {
            Ok(bytes) => {
                fonts.font_data.insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
                true
            }
            Err(_) => false,
        }
    };
    let has_regular = add("segoe", "segoeui.ttf");
    let has_semibold = add("segoe-sb", "seguisb.ttf");
    let has_mono = add("consolas", "consola.ttf");
    let base = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut prop = base.clone();
    if has_regular { prop.insert(0, "segoe".into()); }
    let mut sb = prop.clone();
    if has_semibold { sb.insert(0, "segoe-sb".into()); }
    fonts.families.insert(FontFamily::Proportional, prop);
    fonts.families.insert(FontFamily::Name("semibold".into()), sb);
    if has_mono {
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "consolas".into());
    }
    ctx.set_fonts(fonts);
}

fn configure_theme(ctx: &egui::Context) {
    load_fonts(ctx);
    let mut style = egui::Style::default();
    style.text_styles.insert(egui::TextStyle::Body, regular(14.0));
    style.text_styles.insert(egui::TextStyle::Button, regular(13.5));
    style.text_styles.insert(egui::TextStyle::Small, regular(12.0));
    style.text_styles.insert(egui::TextStyle::Heading, semibold(22.0));
    style.text_styles.insert(egui::TextStyle::Monospace, mono(12.0));
    style.spacing.item_spacing = vec2(10.0, 8.0);
    style.spacing.button_padding = vec2(12.0, 7.0);
    style.spacing.interact_size.y = 30.0;
    style.interaction.selectable_labels = false;
    style.visuals = egui::Visuals::light();
    let v = &mut style.visuals;
    v.panel_fill = GROUND;
    v.window_fill = SURFACE;
    v.extreme_bg_color = RAISED;
    v.faint_bg_color = RAISED;
    v.override_text_color = Some(INK);
    v.selection.bg_fill = ACCENT_SOFT;
    v.selection.stroke = stroke(1.0, ACCENT);
    v.text_cursor.stroke = stroke(1.5, ACCENT);
    v.hyperlink_color = ACCENT;
    v.window_corner_radius = CornerRadius::same(14);
    v.window_stroke = stroke(1.0, BORDER);
    v.window_shadow = Shadow { offset: [0, 10], blur: 28, spread: 0, color: Color32::from_black_alpha(38) };
    v.popup_shadow = Shadow { offset: [0, 6], blur: 16, spread: 0, color: Color32::from_black_alpha(28) };
    v.menu_corner_radius = CornerRadius::same(10);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(8);
    }
    v.widgets.noninteractive.bg_stroke = stroke(1.0, RULE);
    v.widgets.inactive.bg_fill = SURFACE;
    v.widgets.inactive.weak_bg_fill = SURFACE;
    v.widgets.inactive.bg_stroke = stroke(1.0, BORDER);
    v.widgets.hovered.bg_fill = RAISED;
    v.widgets.hovered.weak_bg_fill = RAISED;
    v.widgets.hovered.bg_stroke = stroke(1.0, CONTROL);
    v.widgets.active.bg_fill = ACTIVE_BG;
    v.widgets.active.weak_bg_fill = ACTIVE_BG;
    v.widgets.active.bg_stroke = stroke(1.0, CONTROL);
    v.widgets.open.weak_bg_fill = RAISED;
    ctx.set_style(style);
}

enum Msg {
    Base(Vec<Entry>),
    Tasks(Vec<Entry>),
}

/// Dos hilos: la base (nativa, instantánea) y las tareas (PowerShell). Cada
/// uno despierta la interfaz al terminar; no hay sondeo mientras tanto.
fn spawn_scan(ctx: &egui::Context) -> mpsc::Receiver<Msg> {
    let (tx, rx) = mpsc::channel();
    let (tx2, ctx2) = (tx.clone(), ctx.clone());
    std::thread::spawn(move || {
        let t = scan::scan_tasks();
        let _ = tx2.send(Msg::Tasks(t));
        ctx2.request_repaint();
    });
    let ctx1 = ctx.clone();
    std::thread::spawn(move || {
        let b = scan::scan_base();
        let _ = tx.send(Msg::Base(b));
        ctx1.request_repaint();
    });
    rx
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_theme(&cc.egui_ctx);
        let logo = cc.egui_ctx.load_texture(
            "logo",
            egui::ColorImage::from_rgba_unmultiplied([128, 128], ICON_RGBA),
            egui::TextureOptions::LINEAR,
        );
        App {
            entries: Vec::new(),
            base_ready: false,
            tasks_ready: false,
            rx: Some(spawn_scan(&cc.egui_ctx)),
            tab: Tab::Resumen,
            search: String::new(),
            filter: Filter::Todas,
            sort: Sort::Nombre,
            expanded: None,
            hovered: None,
            dialog: None,
            dialog_shown: false,
            toast: None,
            admin: scan::is_admin(),
            show_ms_services: false,
            logo,
            icons: HashMap::new(),
        }
    }

    fn loading(&self) -> bool { !(self.base_ready && self.tasks_ready) }

    fn refresh(&mut self, ctx: &egui::Context) {
        if self.loading() { return; }
        self.base_ready = false;
        self.tasks_ready = false;
        self.rx = Some(spawn_scan(ctx));
    }

    fn poll_scan(&mut self) {
        while let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Msg::Base(base)) => {
                    let tasks: Vec<Entry> = self.entries.drain(..).filter(|e| e.kind == SourceKind::ScheduledTask).collect();
                    self.entries = base;
                    self.entries.extend(tasks);
                    scan::sort_entries(&mut self.entries);
                    self.icons.clear();
                    self.base_ready = true;
                }
                Ok(Msg::Tasks(tasks)) => {
                    self.entries.retain(|e| e.kind != SourceKind::ScheduledTask);
                    self.entries.extend(tasks);
                    scan::sort_entries(&mut self.entries);
                    self.icons.clear();
                    self.tasks_ready = true;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.base_ready = true;
                    self.tasks_ready = true;
                    self.rx = None;
                }
            }
        }
        if !self.loading() { self.rx = None; }
    }

    fn notify(&mut self, ctx: &egui::Context, text: impl Into<String>, error: bool, action: ToastAction) {
        let now = ctx.input(|i| i.time);
        self.toast = Some(Toast { text: text.into(), error, action, until: now + if error { 12.0 } else { 7.0 } });
    }

    fn index_of(&self, id: &str) -> Option<usize> { self.entries.iter().position(|e| e.id == id) }

    fn open_dialog(&mut self, d: Dialog) {
        self.dialog = Some(d);
        self.dialog_shown = false;
    }

    fn needs_confirm(e: &Entry) -> bool {
        e.impact() == Impact::Alto || e.kind == SourceKind::Service || e.publisher == "Microsoft Windows"
    }

    fn request_toggle(&mut self, ctx: &egui::Context, id: &str) {
        let Some(idx) = self.index_of(id) else { return };
        let e = &self.entries[idx];
        if e.explanation.protected && e.enabled {
            let msg = format!("«{}» es un servicio central de Windows: apagarlo puede romper el sistema, por eso Arranque no lo toca.", e.name);
            self.notify(ctx, msg, true, ToastAction::None);
            return;
        }
        if e.enabled && Self::needs_confirm(e) {
            self.open_dialog(Dialog::DisableOne(id.to_string()));
            return;
        }
        let target = !e.enabled;
        self.apply(ctx, vec![id.to_string()], target);
    }

    /// Aplica un mismo estado a varias entradas y deja un aviso con «Deshacer».
    fn apply(&mut self, ctx: &egui::Context, ids: Vec<String>, enable: bool) {
        let mut done: Vec<(String, bool)> = Vec::new();
        let mut last_ok = String::new();
        let mut errors: Vec<String> = Vec::new();
        let mut admin_hint = false;
        for id in ids {
            let Some(idx) = self.index_of(&id) else { continue };
            if self.entries[idx].enabled == enable { continue; }
            let entry = self.entries[idx].clone();
            match scan::set_enabled(&entry, enable) {
                Ok(msg) => {
                    self.entries[idx].enabled = enable;
                    self.entries[idx].note = None;
                    done.push((id, !enable));
                    last_ok = msg;
                }
                Err(err) => {
                    admin_hint |= err.contains("administrador") || (!self.admin && entry.kind.needs_admin());
                    errors.push(err);
                }
            }
        }
        let action_ok = if done.is_empty() { ToastAction::None } else { ToastAction::Undo(done.clone()) };
        match (done.len(), errors.len()) {
            (0, 0) => {}
            (1, 0) => self.notify(ctx, last_ok, false, action_ok),
            (n, 0) => {
                let verb = if enable { "encendidas" } else { "apagadas del inicio" };
                self.notify(ctx, format!("{n} entradas {verb}."), false, action_ok);
            }
            (0, 1) => {
                let action = if admin_hint && !self.admin { ToastAction::Admin } else { ToastAction::None };
                self.notify(ctx, errors.remove(0), true, action);
            }
            (n, m) => {
                let action = if admin_hint && !self.admin { ToastAction::Admin } else { action_ok };
                self.notify(ctx, format!("{n} cambiadas; {m} no se pudieron cambiar (probablemente necesitan administrador)."), true, action);
            }
        }
    }

    fn undo(&mut self, ctx: &egui::Context, items: Vec<(String, bool)>) {
        let mut ok = 0;
        for (id, prev) in items {
            if let Some(idx) = self.index_of(&id) {
                let entry = self.entries[idx].clone();
                if scan::set_enabled(&entry, prev).is_ok() {
                    self.entries[idx].enabled = prev;
                    ok += 1;
                }
            }
        }
        self.notify(ctx, format!("Deshecho: {ok} entrada{} como estaba{}.", if ok == 1 { "" } else { "s" }, if ok == 1 { "" } else { "n" }), false, ToastAction::None);
    }

    fn open_as_admin(&mut self, ctx: &egui::Context) {
        if scan::relaunch_as_admin() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            self.notify(ctx, "No se abrió como administrador (se canceló el aviso de Windows).", true, ToastAction::None);
        }
    }

    fn matches(&self, e: &Entry) -> bool {
        match self.filter {
            Filter::Todas => {}
            Filter::Seguras => if !e.safe_to_disable() { return false; },
            Filter::Terceros => if !e.third_party() { return false; },
            Filter::AltoImpacto => if e.impact() != Impact::Alto { return false; },
        }
        let q = self.search.trim().to_lowercase();
        if q.is_empty() { return true; }
        format!("{} {} {} {} {}", e.name, e.raw_name, e.publisher, e.command, e.explanation.what).to_lowercase().contains(&q)
    }

    fn sorted(&self, mut idxs: Vec<usize>) -> Vec<usize> {
        let name = |i: usize| self.entries[i].name.to_lowercase();
        match self.sort {
            Sort::Nombre => idxs.sort_by_key(|&i| name(i)),
            Sort::Impacto => idxs.sort_by(|&a, &b| {
                self.entries[b].impact().rank().cmp(&self.entries[a].impact().rank()).then(name(a).cmp(&name(b)))
            }),
        }
        idxs
    }

    fn icon_texture(&mut self, ctx: &egui::Context, e: &Entry) -> Option<egui::TextureId> {
        let icon = e.icon.as_ref()?;
        if let Some(t) = self.icons.get(&e.id) { return Some(t.id()); }
        let img = egui::ColorImage::from_rgba_unmultiplied([icon.w, icon.h], &icon.rgba);
        let tex = ctx.load_texture(format!("ico:{}", e.id), img, egui::TextureOptions::LINEAR);
        let id = tex.id();
        self.icons.insert(e.id.clone(), tex);
        Some(id)
    }
}

// ------------------------------------------------------------------ piezas de dibujo
#[derive(Clone, Copy, PartialEq)]
enum Btn { Primary, Secondary, Danger, Ghost }

fn button(ui: &mut egui::Ui, text: &str, kind: Btn) -> egui::Response {
    let (fill, fg, border) = match kind {
        Btn::Primary => (ACCENT, Color32::WHITE, Stroke::NONE),
        Btn::Danger => (NEG, Color32::WHITE, Stroke::NONE),
        Btn::Secondary => (SURFACE, INK, stroke(1.0, BORDER)),
        Btn::Ghost => (Color32::TRANSPARENT, ACCENT, Stroke::NONE),
    };
    let galley = ui.painter().layout_no_wrap(text.to_string(), semibold(13.5), fg);
    let size = vec2(galley.size().x + if kind == Btn::Ghost { 16.0 } else { 30.0 }, 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let down = resp.is_pointer_button_down_on();
    let fill = match kind {
        Btn::Primary if down => ACCENT_DEEP,
        Btn::Primary if hovered => Color32::from_rgb(0x12, 0x68, 0x7C),
        Btn::Danger if hovered => Color32::from_rgb(0xA8, 0x2C, 0x26),
        Btn::Secondary if down => ACTIVE_BG,
        Btn::Secondary if hovered => RAISED,
        Btn::Ghost if hovered => ACCENT_SOFT,
        _ => fill,
    };
    let border = if kind == Btn::Secondary && hovered { stroke(1.0, CONTROL) } else { border };
    let rect = if down { rect.shrink(0.5) } else { rect };
    ui.painter().rect(rect, CornerRadius::same(8), fill, border, StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::same(10), stroke(2.0, ACCENT), StrokeKind::Outside);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn pill(ui: &mut egui::Ui, text: &str, colors: (Color32, Color32)) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), regular(11.5), colors.1);
    let size = vec2(galley.size().x + 16.0, 20.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(10), colors.0);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, colors.1);
}

fn impact_color(i: Impact) -> Color32 {
    match i { Impact::Bajo => POS, Impact::Medio => WARN, Impact::Alto => NEG }
}

fn rec_pill(e: &Entry) -> (&'static str, (Color32, Color32)) {
    if e.explanation.protected { return ("Sistema", PILL_GREY); }
    match e.explanation.recommendation {
        Recommendation::Seguro => ("Seguro de apagar", PILL_GREEN),
        Recommendation::Revisar => ("Revisar", PILL_AMBER),
        Recommendation::Dejar => ("Mejor dejarlo", PILL_GREY),
    }
}

/// Interruptor animado de 40×22.
fn toggle_switch(ui: &mut egui::Ui, id: Id, on: bool, locked: bool, label: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
    let t = ui.ctx().animate_bool_with_time(id, on, 0.14);
    let hovered = resp.hovered();
    let off_fill = if hovered { Color32::from_rgb(0xB6, 0xBC, 0xC1) } else { CONTROL };
    let on_fill = if locked { Color32::from_rgb(0x9A, 0xA1, 0xA7) } else if hovered { Color32::from_rgb(0x12, 0x68, 0x7C) } else { ACCENT };
    let fill = lerp_color(off_fill, on_fill, t);
    ui.painter().rect_filled(rect, CornerRadius::same(11), fill);
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
    ui.painter().circle_filled(pos2(x, rect.center().y + 0.5), 8.5, Color32::from_black_alpha(22));
    ui.painter().circle_filled(pos2(x, rect.center().y), 8.0, Color32::WHITE);
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.5), CornerRadius::same(13), stroke(2.0, ACCENT), StrokeKind::Outside);
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, label));
    let tip = if locked {
        "Servicio central de Windows: protegido, no se apaga desde aquí."
    } else if on {
        "Se enciende con Windows. Pulsa para que ya no lo haga."
    } else {
        "Apagado al iniciar. Pulsa para que vuelva a encenderse."
    };
    resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn power_glyph(p: &egui::Painter, c: egui::Pos2, r: f32, stroke: Stroke, bar: Stroke) {
    let pts: Vec<egui::Pos2> = (0..=28)
        .map(|i| {
            let a = (-90.0_f32 + 40.0 + i as f32 * (280.0 / 28.0)).to_radians();
            pos2(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect();
    p.add(egui::Shape::line(pts, stroke));
    p.line_segment([pos2(c.x, c.y - r - 1.5), pos2(c.x, c.y - r * 0.25)], bar);
}

fn nav_glyph(p: &egui::Painter, r: Rect, tab: Tab, color: Color32) {
    let s = stroke(1.6, color);
    let c = r.center();
    match tab {
        Tab::Resumen => {
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let q = Rect::from_center_size(c + vec2(dx * 3.6, dy * 3.6), vec2(5.4, 5.4));
                p.rect_stroke(q, CornerRadius::same(2), s, StrokeKind::Middle);
            }
        }
        Tab::Aplicaciones => {
            let w = Rect::from_center_size(c, vec2(15.0, 12.0));
            p.rect_stroke(w, CornerRadius::same(2), s, StrokeKind::Middle);
            p.line_segment([pos2(w.left(), w.top() + 3.5), pos2(w.right(), w.top() + 3.5)], s);
        }
        Tab::Servicios => {
            p.circle_stroke(c, 2.6, s);
            for i in 0..8 {
                let a = (i as f32 * 45.0).to_radians();
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * 5.0, c + d * 7.2], s);
            }
        }
        Tab::Tareas => {
            p.circle_stroke(c, 7.0, s);
            p.line_segment([c, c + vec2(0.0, -4.2)], s);
            p.line_segment([c, c + vec2(3.2, 1.6)], s);
        }
        Tab::Desactivados => power_glyph(p, c + vec2(0.0, 1.0), 6.2, s, s),
    }
}

fn chevron(p: &egui::Painter, c: egui::Pos2, open: bool, color: Color32) {
    let s = stroke(1.6, color);
    let d = if open { -1.0 } else { 1.0 };
    p.line_segment([c + vec2(-4.0, -2.0 * d), c + vec2(0.0, 2.0 * d)], s);
    p.line_segment([c + vec2(0.0, 2.0 * d), c + vec2(4.0, -2.0 * d)], s);
}

fn windows_glyph(p: &egui::Painter, c: egui::Pos2, color: Color32) {
    for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        p.rect_filled(Rect::from_center_size(c + vec2(dx * 3.4, dy * 3.4), vec2(5.8, 5.8)), CornerRadius::same(1), color);
    }
}

fn monogram(p: &egui::Painter, rect: Rect, name: &str) {
    let h = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let (bg, fg) = MONO[(h as usize) % MONO.len()];
    p.rect_filled(rect, CornerRadius::same(8), bg);
    let letter: String = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
    p.text(rect.center(), Align2::CENTER_CENTER, letter, semibold(15.0), fg);
}

fn section_title(ui: &mut egui::Ui, text: &str, aside: Option<String>) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).font(semibold(15.0)).color(INK));
        if let Some(a) = aside {
            ui.label(RichText::new(a).font(regular(12.5)).color(FAINT));
        }
    });
    ui.add_space(2.0);
}

fn truncate(s: &str, max: usize) -> String {
    let one: String = s.chars().map(|c| if c == '\n' { ' ' } else { c }).collect();
    if one.chars().count() <= max { one } else { format!("{}…", one.chars().take(max).collect::<String>()) }
}

// ------------------------------------------------------------------ vistas
impl App {
    fn entry_row(&mut self, ui: &mut egui::Ui, idx: usize) {
        let e = self.entries[idx].clone();
        let expanded = self.expanded.as_deref() == Some(e.id.as_str());
        let hovered = self.hovered.as_deref() == Some(e.id.as_str());
        let ctx = ui.ctx().clone();
        let tex = self.icon_texture(&ctx, &e);

        let frame = egui::Frame::new()
            .fill(if hovered || expanded { HOVER } else { SURFACE })
            .stroke(stroke(1.0, if hovered || expanded { BORDER } else { RULE }))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin { left: 14, right: 16, top: 12, bottom: 12 });

        let mut toggle_clicked = false;
        let mut expand_clicked = false;
        let mut action: Option<&'static str> = None;

        // Toda la tarjeta despliega los detalles. Se registra ANTES que sus
        // controles (con el rectángulo del fotograma anterior) para que el
        // interruptor y los botones queden encima y reciban su propio clic.
        let card_id = Id::new(("card", &e.id));
        if let Some(r) = ctx.data(|d| d.get_temp::<Rect>(card_id)) {
            let card = ui.interact(r, card_id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if card.hovered() { self.hovered = Some(e.id.clone()); }
            if card.clicked() { expand_clicked = true; }
        }

        let resp = frame.show(ui, |ui| {
            let full = ui.available_width();
            ui.set_width(full);
            ui.horizontal_top(|ui| {
                // Icono real del programa, o monograma / emblema de Windows.
                let (irect, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                let p = ui.painter();
                if let Some(t) = tex {
                    p.rect_filled(irect, CornerRadius::same(9), RAISED);
                    let img = Rect::from_center_size(irect.center(), vec2(26.0, 26.0));
                    p.image(t, img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                } else if e.publisher == "Microsoft Windows" {
                    p.rect_filled(irect, CornerRadius::same(9), Color32::from_rgb(0xE8, 0xF1, 0xFA));
                    windows_glyph(p, irect.center(), Color32::from_rgb(0x2B, 0x6C, 0xB0));
                } else {
                    monogram(p, irect, &e.name);
                }
                ui.add_space(4.0);

                // icono 36 + 4 · columna · 6 + interruptor 40 + 10 + flecha 18, más 3 espaciados de 10.
                let content_w = (full - 36.0 - 4.0 - 6.0 - 68.0 - 3.0 * 10.0 - 6.0).max(120.0);
                let col = ui.allocate_ui_with_layout(vec2(content_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(content_w);
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let (label, colors) = rec_pill(&e);
                        let reserve = if e.note.is_some() { 260.0 } else { 140.0 };
                        let name_color = if e.enabled { INK } else { MUTED };
                        ui.scope(|ui| {
                            ui.set_max_width((content_w - reserve).max(80.0));
                            ui.add(egui::Label::new(RichText::new(&e.name).font(semibold(14.5)).color(name_color)).truncate());
                        });
                        pill(ui, label, colors);
                        if e.note.is_some() { pill(ui, "Se reactivó solo", PILL_AMBER); }
                    });
                    let what = if expanded { e.explanation.what.clone() } else { truncate(&e.explanation.what, 200) };
                    let lbl = egui::Label::new(RichText::new(what).font(regular(13.0)).color(MUTED));
                    ui.add(if expanded { lbl.wrap() } else { lbl.truncate() });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (dot, _) = ui.allocate_exact_size(vec2(7.0, 14.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.0, impact_color(e.impact()));
                        let mut meta = e.impact().label().to_string();
                        if !e.publisher.is_empty() { meta = format!("{meta}  ·  {}", e.publisher); }
                        meta = format!("{meta}  ·  {}", e.kind.label());
                        ui.add(egui::Label::new(RichText::new(meta).font(regular(12.0)).color(FAINT)).truncate());
                    });
                });
                let _ = col;

                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let r = toggle_switch(ui, Id::new(("tg", &e.id)), e.enabled, e.explanation.protected, &e.name);
                        if r.clicked() { toggle_clicked = true; }
                        let (crect, cresp) = ui.allocate_exact_size(vec2(18.0, 22.0), Sense::click());
                        chevron(ui.painter(), crect.center(), expanded, if cresp.hovered() { INK } else { FAINT });
                        if cresp.on_hover_text(if expanded { "Ocultar detalles" } else { "Ver detalles" }).clicked() {
                            expand_clicked = true;
                        }
                    });
                });
            });

            if expanded {
                ui.add_space(12.0);
                egui::Frame::new()
                    .fill(RAISED)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 10.0;
                        detail(ui, "Si lo apagas", &e.explanation.if_disabled, false);
                        detail(ui, "Recomendación", e.explanation.recommendation.label(), false);
                        if let Some(n) = &e.note { detail(ui, "Aviso", n, false); }
                        detail(ui, "Dónde está", e.kind.label(), false);
                        if e.raw_name != e.name { detail(ui, "Nombre en Windows", &e.raw_name, true); }
                        if !e.publisher.is_empty() { detail(ui, "Fabricante", &e.publisher, false); }
                        detail(ui, "Comando", if e.command.is_empty() { "—" } else { &e.command }, true);
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if !e.explanation.protected {
                                if e.enabled {
                                    if button(ui, "Que no se encienda con Windows", Btn::Primary).clicked() { action = Some("toggle"); }
                                } else if button(ui, "Que vuelva a encenderse", Btn::Primary).clicked() {
                                    action = Some("toggle");
                                }
                            }
                            if button(ui, "Abrir ubicación", Btn::Secondary).clicked() { action = Some("open"); }
                            if !e.command.is_empty() && button(ui, "Copiar comando", Btn::Ghost).clicked() { action = Some("copy"); }
                        });
                    });
            }
        });
        ctx.data_mut(|d| d.insert_temp(card_id, resp.response.rect));

        if toggle_clicked || action == Some("toggle") { self.request_toggle(&ctx, &e.id); }
        if expand_clicked { self.expanded = if expanded { None } else { Some(e.id.clone()) }; }
        match action {
            Some("open") => scan::open_location(&e),
            Some("copy") => {
                ctx.copy_text(e.command.clone());
                self.notify(&ctx, "Comando copiado al portapapeles.", false, ToastAction::None);
            }
            _ => {}
        }
    }

    fn list(&mut self, ui: &mut egui::Ui, idxs: Vec<usize>, empty: &str) {
        if idxs.is_empty() {
            empty_state(ui, empty);
            return;
        }
        let width = ui.available_width();
        for idx in self.sorted(idxs) {
            ui.scope(|ui| {
                ui.set_max_width(width);
                self.entry_row(ui, idx);
            });
            ui.add_space(6.0);
        }
    }

    fn chip(ui: &mut egui::Ui, label: &str, count: usize, selected: bool) -> bool {
        let text = format!("{label}  {count}");
        let fg = if selected { Color32::WHITE } else { MUTED };
        let galley = ui.painter().layout_no_wrap(text.clone(), regular(13.0), fg);
        let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 24.0, 30.0), Sense::click());
        let fill = if selected { INK } else if resp.hovered() { ACTIVE_BG } else { RAISED };
        ui.painter().rect_filled(rect, CornerRadius::same(15), fill);
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
        if resp.has_focus() {
            ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::same(17), stroke(2.0, ACCENT), StrokeKind::Outside);
        }
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &text));
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, scope: &dyn Fn(&Entry) -> bool) {
        let q = self.search.trim().to_lowercase();
        let base: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| scope(e))
            .filter(|e| q.is_empty() || format!("{} {} {} {}", e.name, e.raw_name, e.publisher, e.command).to_lowercase().contains(&q))
            .collect();
        let all = base.len();
        let safe = base.iter().filter(|e| e.safe_to_disable()).count();
        let third = base.iter().filter(|e| e.third_party()).count();
        let high = base.iter().filter(|e| e.impact() == Impact::Alto).count();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (f, label, n) in [
                (Filter::Todas, "Todas", all),
                (Filter::Seguras, "Seguras de apagar", safe),
                (Filter::Terceros, "De terceros", third),
                (Filter::AltoImpacto, "Impacto alto", high),
            ] {
                if Self::chip(ui, label, n, self.filter == f) { self.filter = f; }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                egui::ComboBox::from_id_salt("sort")
                    .selected_text(match self.sort { Sort::Nombre => "Ordenar: nombre", Sort::Impacto => "Ordenar: impacto" })
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.sort, Sort::Nombre, "Nombre");
                        ui.selectable_value(&mut self.sort, Sort::Impacto, "Impacto");
                    });
            });
        });
        ui.add_space(10.0);
    }

    fn view_resumen(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let total = self.entries.len();
        let active = self.entries.iter().filter(|e| e.enabled).count();
        let off = total - active;
        let third = self.entries.iter().filter(|e| e.enabled && e.third_party()).count();
        let safe_ids: Vec<String> = self.entries.iter().filter(|e| e.enabled && e.safe_to_disable()).map(|e| e.id.clone()).collect();
        let safe_on = safe_ids.len();

        // Tarjeta principal: la respuesta a «¿qué puedo apagar sin miedo?».
        egui::Frame::new()
            .fill(ACCENT_SOFT)
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::symmetric(24, 20))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(12), SURFACE);
                    power_glyph(ui.painter(), r.center() + vec2(0.0, 1.5), 10.0, stroke(3.0, ACCENT), stroke(3.0, POS));
                    ui.add_space(6.0);
                    let text_w = (ui.available_width() - 230.0).max(220.0);
                    ui.allocate_ui_with_layout(vec2(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        let (title, body) = if safe_on > 0 {
                            (
                                format!("Puedes apagar {safe_on} programa{} sin perder nada", if safe_on == 1 { "" } else { "s" }),
                                "Siguen instalados y funcionan igual al abrirlos; solo dejan de encenderse solos con tu PC. Se revierte con un clic.".to_string(),
                            )
                        } else {
                            ("Tu inicio ya está limpio".to_string(), "No queda nada marcado como «seguro de apagar». Revisa la lista si quieres afinar más.".to_string())
                        };
                        ui.add(egui::Label::new(RichText::new(title).font(semibold(19.0)).color(ACCENT_DEEP)).wrap());
                        ui.add(egui::Label::new(RichText::new(body).font(regular(13.5)).color(MUTED)).wrap());
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if safe_on > 0 {
                            if button(ui, "Revisar y apagar", Btn::Primary).clicked() {
                                self.open_dialog(Dialog::BulkOff(safe_ids.iter().cloned().collect()));
                            }
                        } else if button(ui, "Ver aplicaciones", Btn::Secondary).clicked() {
                            self.tab = Tab::Aplicaciones;
                        }
                    });
                });
            });

        ui.add_space(14.0);
        // Cifras: tipografía, sin tarjetas de colores.
        egui::Frame::new()
            .stroke(stroke(1.0, RULE))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(22, 16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.columns(4, |cols| {
                    stat(&mut cols[0], "Se encienden ahora", active, None);
                    stat(&mut cols[1], "De terceros", third, None);
                    stat(&mut cols[2], "Seguras de apagar", safe_on, Some(POS));
                    stat(&mut cols[3], "Apagadas", off, None);
                });
                ui.add_space(10.0);
                // Composición de lo que arranca hoy, por recomendación.
                let leave = self.entries.iter().filter(|e| e.enabled && (e.explanation.protected || e.explanation.recommendation == Recommendation::Dejar)).count();
                let review = self.entries.iter().filter(|e| e.enabled && !e.explanation.protected && e.explanation.recommendation == Recommendation::Revisar).count();
                let parts = [(safe_on, POS, "Seguras de apagar"), (review, WARN, "Revisar"), (leave, SEG_LEAVE, "Sistema y recomendadas")];
                let w = ui.available_width();
                let (bar, _) = ui.allocate_exact_size(vec2(w, 10.0), Sense::hover());
                let sum: usize = parts.iter().map(|p| p.0).sum();
                if sum > 0 {
                    let mut x = bar.left();
                    let gaps = parts.iter().filter(|p| p.0 > 0).count().saturating_sub(1) as f32 * 3.0;
                    for (n, color, _) in parts.iter() {
                        if *n == 0 { continue; }
                        let pw = (bar.width() - gaps) * (*n as f32 / sum as f32);
                        ui.painter().rect_filled(Rect::from_min_size(pos2(x, bar.top()), vec2(pw, bar.height())), CornerRadius::same(5), *color);
                        x += pw + 3.0;
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (n, color, label) in parts {
                        let (d, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                        ui.painter().circle_filled(d.center(), 4.0, color);
                        ui.label(RichText::new(format!("{label} {n}")).font(regular(12.5)).color(MUTED));
                        ui.add_space(10.0);
                    }
                });
            });

        ui.add_space(16.0);
        let mut review: Vec<usize> = self.entries.iter().enumerate()
            .filter(|(_, e)| e.enabled && e.third_party() && e.safe_to_disable())
            .map(|(i, _)| i)
            .collect();
        review.sort_by(|&a, &b| {
            self.entries[b].impact().rank().cmp(&self.entries[a].impact().rank())
                .then(self.entries[a].name.to_lowercase().cmp(&self.entries[b].name.to_lowercase()))
        });
        let more = review.len().saturating_sub(5);
        review.truncate(5);
        section_title(ui, "Las que más te conviene revisar", if more > 0 { Some(format!("y {more} más en Aplicaciones")) } else { None });
        if review.is_empty() {
            empty_state(ui, "Nada pendiente: lo de terceros que se puede apagar sin riesgo ya está apagado.");
        } else {
            let width = ui.available_width();
            for idx in review {
                ui.scope(|ui| {
                    ui.set_max_width(width);
                    self.entry_row(ui, idx);
                });
                ui.add_space(6.0);
            }
        }

        ui.add_space(10.0);
        section_title(ui, "Por origen", None);
        egui::Frame::new()
            .stroke(stroke(1.0, RULE))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for kind in [
                    SourceKind::RegistryUser, SourceKind::RegistryMachine, SourceKind::StartupFolderUser,
                    SourceKind::StartupFolderMachine, SourceKind::ScheduledTask, SourceKind::Service,
                ] {
                    let n = self.entries.iter().filter(|e| e.kind == kind).count();
                    if n == 0 { continue; }
                    let on = self.entries.iter().filter(|e| e.kind == kind && e.enabled).count();
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                    if resp.hovered() { ui.painter().rect_filled(rect, CornerRadius::same(10), RAISED); }
                    let p = ui.painter();
                    p.text(pos2(rect.left() + 14.0, rect.center().y), Align2::LEFT_CENTER, kind.label(), regular(14.0), INK);
                    let bar_w = 160.0;
                    let bar = Rect::from_min_size(pos2(rect.right() - 40.0 - bar_w, rect.center().y - 3.0), vec2(bar_w, 6.0));
                    p.rect_filled(bar, CornerRadius::same(3), RULE);
                    if on > 0 {
                        let fw = bar_w * on as f32 / n as f32;
                        p.rect_filled(Rect::from_min_size(bar.min, vec2(fw, 6.0)), CornerRadius::same(3), ACCENT);
                    }
                    p.text(pos2(bar.left() - 14.0, rect.center().y), Align2::RIGHT_CENTER, format!("{on} de {n} activas"), regular(12.5), FAINT);
                    chevron(p, pos2(rect.right() - 18.0, rect.center().y), false, FAINT);
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        self.tab = match kind {
                            SourceKind::ScheduledTask => Tab::Tareas,
                            SourceKind::Service => Tab::Servicios,
                            _ => Tab::Aplicaciones,
                        };
                        self.filter = Filter::Todas;
                    }
                }
            });
        let _ = ctx;
    }
}

fn stat(ui: &mut egui::Ui, label: &str, value: usize, color: Option<Color32>) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(label).font(regular(12.5)).color(MUTED));
        ui.label(RichText::new(value.to_string()).font(semibold(28.0)).color(color.unwrap_or(INK)));
    });
}

/// Fila seleccionable (toda la fila es clicable): casilla, nombre y una línea de contexto.
fn check_row(ui: &mut egui::Ui, on: bool, title: &str, sub: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() { p.rect_filled(rect, CornerRadius::same(8), RAISED); }
    let bx = Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y - 8.0), vec2(18.0, 18.0));
    if on {
        p.rect_filled(bx, CornerRadius::same(5), ACCENT);
        let c = bx.center();
        let s = stroke(2.0, Color32::WHITE);
        p.line_segment([c + vec2(-4.5, 0.0), c + vec2(-1.2, 3.4)], s);
        p.line_segment([c + vec2(-1.2, 3.4), c + vec2(4.8, -3.6)], s);
    } else {
        p.rect(bx, CornerRadius::same(5), SURFACE, stroke(1.5, CONTROL), StrokeKind::Inside);
    }
    let x = rect.left() + 42.0;
    let max_w = rect.width() - 52.0;
    let t = p.layout(title.to_string(), semibold(13.5), if on { INK } else { MUTED }, max_w);
    p.galley(pos2(x, rect.top() + 6.0), t, INK);
    let mut job = egui::text::LayoutJob::simple_singleline(sub.to_string(), regular(12.0), FAINT);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let g = p.layout_job(job);
    p.galley(pos2(x, rect.top() + 27.0), g, FAINT);
    if resp.has_focus() {
        p.rect_stroke(rect, CornerRadius::same(8), stroke(2.0, ACCENT), StrokeKind::Inside);
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, title));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Fila de detalle: etiqueta de ancho fijo y valor que ocupa el resto y envuelve.
fn detail(ui: &mut egui::Ui, label: &str, value: &str, monospace: bool) {
    let text = if monospace { RichText::new(value).font(mono(12.0)).color(INK) } else { RichText::new(value).font(regular(13.0)).color(INK) };
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(vec2(150.0, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(150.0);
            ui.label(RichText::new(label).font(semibold(12.5)).color(MUTED));
        });
        let w = ui.available_width().max(160.0);
        ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(w);
            ui.add(egui::Label::new(text).wrap());
        });
    });
}

fn empty_state(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .fill(RAISED)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(18, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).font(regular(13.5)).color(MUTED));
        });
}

fn search_box(ui: &mut egui::Ui, text: &mut String, width: f32) {
    let id = Id::new("search");
    let focused = ui.memory(|m| m.has_focus(id));
    egui::Frame::new()
        .fill(if focused { SURFACE } else { RAISED })
        .stroke(stroke(if focused { 1.5 } else { 1.0 }, if focused { ACCENT } else { BORDER }))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin { left: 10, right: 8, top: 5, bottom: 5 })
        .show(ui, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 22.0), Sense::hover());
                let c = r.center() + vec2(-1.0, -1.0);
                ui.painter().circle_stroke(c, 5.0, stroke(1.6, FAINT));
                ui.painter().line_segment([c + vec2(3.6, 3.6), c + vec2(6.8, 6.8)], stroke(1.6, FAINT));
                let clear_w = if text.is_empty() { 0.0 } else { 22.0 };
                ui.add(
                    egui::TextEdit::singleline(text)
                        .id(id)
                        .frame(false)
                        .font(regular(13.5))
                        .hint_text(RichText::new("Buscar programa, fabricante o ruta   Ctrl+F").color(FAINT))
                        .desired_width(width - 30.0 - clear_w),
                );
                if !text.is_empty() {
                    let (cr, cresp) = ui.allocate_exact_size(vec2(18.0, 22.0), Sense::click());
                    let col = if cresp.hovered() { INK } else { FAINT };
                    let c = cr.center();
                    ui.painter().line_segment([c + vec2(-3.5, -3.5), c + vec2(3.5, 3.5)], stroke(1.6, col));
                    ui.painter().line_segment([c + vec2(-3.5, 3.5), c + vec2(3.5, -3.5)], stroke(1.6, col));
                    if cresp.on_hover_text("Borrar búsqueda").clicked() { text.clear(); }
                }
            });
        });
}

fn nav_row(ui: &mut egui::Ui, tab: Tab, label: &str, count: Option<String>, active: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    let p = ui.painter();
    if active {
        p.rect_filled(rect, CornerRadius::same(9), SURFACE);
        p.rect_stroke(rect, CornerRadius::same(9), stroke(1.0, BORDER), StrokeKind::Inside);
        p.rect_filled(Rect::from_min_size(pos2(rect.left() + 1.0, rect.center().y - 8.0), vec2(3.0, 16.0)), CornerRadius::same(2), ACCENT);
    } else if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(9), ACTIVE_BG);
    }
    let color = if active { ACCENT } else { MUTED };
    nav_glyph(p, Rect::from_center_size(pos2(rect.left() + 22.0, rect.center().y), vec2(18.0, 18.0)), tab, color);
    p.text(pos2(rect.left() + 42.0, rect.center().y), Align2::LEFT_CENTER, label, if active { semibold(14.0) } else { regular(14.0) }, if active { INK } else { MUTED });
    if let Some(n) = count {
        p.text(pos2(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, n, regular(12.5), FAINT);
    }
    if resp.has_focus() {
        p.rect_stroke(rect.expand(1.0), CornerRadius::same(10), stroke(2.0, ACCENT), StrokeKind::Outside);
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, label));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

// ------------------------------------------------------------------ marco
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_scan();
        self.hovered = None;
        let now = ctx.input(|i| i.time);
        if self.toast.as_ref().is_some_and(|t| now > t.until) { self.toast = None; }
        if let Some(t) = &self.toast { ctx.request_repaint_after(Duration::from_secs_f64((t.until - now).max(0.05))); }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
            ctx.memory_mut(|m| m.request_focus(Id::new("search")));
        }
        if self.dialog.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.expanded.is_some() { self.expanded = None; } else { self.search.clear(); }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F5)) { self.refresh(ctx); }

        // Barra lateral sobre el marco tintado.
        egui::SidePanel::left("sidebar")
            .exact_width(244.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(GROUND).inner_margin(Margin { left: 16, right: 14, top: 18, bottom: 16 }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
                    ui.painter().image(self.logo.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    ui.add_space(2.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new("Arranque").font(semibold(17.0)).color(INK));
                        ui.label(RichText::new("Inicio de Windows").font(regular(12.5)).color(FAINT));
                    });
                });
                ui.add_space(22.0);
                ui.spacing_mut().item_spacing.y = 4.0;

                let c_app = self.entries.iter().filter(|e| e.kind.is_app()).count();
                let c_svc = self.entries.iter().filter(|e| e.kind == SourceKind::Service).count();
                let c_task = self.entries.iter().filter(|e| e.kind == SourceKind::ScheduledTask).count();
                let c_off = self.entries.iter().filter(|e| !e.enabled).count();
                for (tab, label, count) in [
                    (Tab::Resumen, "Resumen", None),
                    (Tab::Aplicaciones, "Aplicaciones", Some(c_app.to_string())),
                    (Tab::Servicios, "Servicios", Some(c_svc.to_string())),
                    (Tab::Tareas, "Tareas programadas", Some(if self.tasks_ready { c_task.to_string() } else { "…".to_string() })),
                    (Tab::Desactivados, "Apagadas", Some(c_off.to_string())),
                ] {
                    if nav_row(ui, tab, label, count, self.tab == tab) {
                        self.tab = tab;
                        self.filter = Filter::Todas;
                        self.expanded = None;
                    }
                }

                // Tarjeta de permisos anclada abajo: se mide en cada fotograma.
                let card_h = ctx.data(|d| d.get_temp::<f32>(Id::new("side-card-h"))).unwrap_or(190.0);
                let gap = ui.available_height() - card_h - 30.0;
                if gap > 12.0 { ui.add_space(gap); } else { ui.add_space(12.0); }
                {
                    let mut open_admin = false;
                    let card = egui::Frame::new()
                        .fill(SURFACE)
                        .stroke(stroke(1.0, BORDER))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 6.0;
                            ui.horizontal(|ui| {
                                let (d, _) = ui.allocate_exact_size(vec2(8.0, 16.0), Sense::hover());
                                ui.painter().circle_filled(d.center(), 4.0, if self.admin { POS } else { WARN });
                                ui.label(RichText::new(if self.admin { "Modo administrador" } else { "Modo estándar" }).font(semibold(13.5)).color(INK));
                            });
                            let txt = if self.admin {
                                "Puedes cambiar todo: también servicios y lo que arranca para todo el equipo."
                            } else {
                                "Lo de tu usuario se cambia ya. Los servicios y lo de todo el equipo piden permiso de administrador."
                            };
                            ui.add(egui::Label::new(RichText::new(txt).font(regular(12.5)).color(MUTED)).wrap());
                            if !self.admin {
                                ui.add_space(2.0);
                                if button(ui, "Abrir como administrador", Btn::Secondary).clicked() { open_admin = true; }
                            }
                        });
                    let h = card.response.rect.height();
                    ctx.data_mut(|d| d.insert_temp(Id::new("side-card-h"), h));
                    ui.add_space(8.0);
                    ui.label(RichText::new("Hecho con Muse Ember").font(regular(11.5)).color(FAINT));
                    if open_admin { self.open_as_admin(ctx); }
                }
            });

        // Hoja blanca con el contenido.
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(GROUND).inner_margin(Margin { left: 0, right: 10, top: 10, bottom: 10 }))
            .show(ctx, |ui| {
                let avail = ui.available_size();
                egui::Frame::new()
                    .fill(SURFACE)
                    .stroke(stroke(1.0, BORDER))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::symmetric(28, 22))
                    .show(ui, |ui| {
                        ui.set_width((avail.x - 58.0).max(300.0));
                        ui.set_min_height((avail.y - 46.0).max(200.0));
                        self.sheet(ui);
                    });
            });

        self.dialogs(ctx);
        self.toast_ui(ctx);
    }
}

impl App {
    fn header(&mut self, ui: &mut egui::Ui, title: &str, subtitle: &str) {
        let full = ui.available_width();
        let tools_w = 470.0_f32.min(full * 0.55);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(full - tools_w - 16.0, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.add(egui::Label::new(RichText::new(title).font(semibold(24.0)).color(INK)).wrap());
                ui.add(egui::Label::new(RichText::new(subtitle).font(regular(13.5)).color(MUTED)).wrap());
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let label = if self.loading() { "Leyendo…" } else { "Actualizar" };
                if button(ui, label, Btn::Secondary).on_hover_text("Volver a leer el inicio de Windows (F5)").clicked() {
                    let ctx = ui.ctx().clone();
                    self.refresh(&ctx);
                }
                search_box(ui, &mut self.search, (tools_w - 130.0).max(160.0));
            });
        });
        ui.add_space(18.0);
    }

    fn sheet(&mut self, ui: &mut egui::Ui) {
        if !self.base_ready && self.entries.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(160.0);
                // Indicador propio a ~30 fps: el Spinner de egui repinta sin límite.
                let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                let t = ui.input(|i| i.time) as f32;
                let start = t * 5.0;
                let pts: Vec<egui::Pos2> = (0..=24)
                    .map(|i| {
                        let a = start + i as f32 * (4.4 / 24.0);
                        r.center() + vec2(a.cos(), a.sin()) * 12.0
                    })
                    .collect();
                ui.painter().circle_stroke(r.center(), 12.0, stroke(3.0, RULE));
                ui.painter().add(egui::Shape::line(pts, stroke(3.0, ACCENT)));
                ui.ctx().request_repaint_after(Duration::from_millis(33));
                ui.add_space(14.0);
                ui.label(RichText::new("Leyendo el inicio de Windows…").font(semibold(16.0)).color(INK));
                ui.label(RichText::new("Registro, carpetas de inicio, tareas, servicios y el icono de cada programa.").font(regular(13.0)).color(FAINT));
            });
            return;
        }

        match self.tab {
            Tab::Resumen => {
                self.header(ui, "Qué se enciende con tu PC", "Todo lo que arranca solo al encender Windows, explicado. Cada cambio se puede deshacer.");
                if !self.search.trim().is_empty() {
                    self.tab = Tab::Aplicaciones;
                    return;
                }
                egui::ScrollArea::vertical().id_salt("s-resumen").auto_shrink([false, false]).show(ui, |ui| {
                    self.view_resumen(ui);
                    ui.add_space(8.0);
                });
            }
            Tab::Aplicaciones => {
                self.header(ui, "Aplicaciones", "Lo que ves en el Administrador de tareas, más lo que este no enseña. Se apagan con el mismo método que usa Windows.");
                self.toolbar(ui, &|e: &Entry| e.kind.is_app());
                egui::ScrollArea::vertical().id_salt("s-apps").auto_shrink([false, false]).show(ui, |ui| {
                    let mut any = false;
                    for kind in [SourceKind::RegistryUser, SourceKind::RegistryMachine, SourceKind::StartupFolderUser, SourceKind::StartupFolderMachine] {
                        let idxs: Vec<usize> = self.entries.iter().enumerate().filter(|(_, e)| e.kind == kind && self.matches(e)).map(|(i, _)| i).collect();
                        if idxs.is_empty() { continue; }
                        any = true;
                        let on = idxs.iter().filter(|&&i| self.entries[i].enabled).count();
                        section_title(ui, kind.label(), Some(format!("{on} de {} activas", idxs.len())));
                        self.list(ui, idxs, "");
                        ui.add_space(8.0);
                    }
                    if !any { empty_state(ui, "Nada coincide con la búsqueda o el filtro."); }
                });
            }
            Tab::Servicios => {
                self.header(ui, "Servicios", "Programas que arrancan con Windows aunque no abras nada. Los de terceros se pueden apagar; los centrales de Windows están protegidos.");
                ui.horizontal(|ui| {
                    let r = toggle_switch(ui, Id::new("ms-svc"), self.show_ms_services, false, "Mostrar servicios de Windows");
                    if r.clicked() { self.show_ms_services = !self.show_ms_services; }
                    ui.label(RichText::new("Mostrar también los servicios de Windows (protegidos)").font(regular(13.5)).color(INK));
                });
                ui.add_space(10.0);
                let show_ms = self.show_ms_services;
                self.toolbar(ui, &move |e: &Entry| e.kind == SourceKind::Service && (show_ms || !e.explanation.protected));
                egui::ScrollArea::vertical().id_salt("s-svc").auto_shrink([false, false]).show(ui, |ui| {
                    let idxs: Vec<usize> = self.entries.iter().enumerate()
                        .filter(|(_, e)| e.kind == SourceKind::Service && (show_ms || !e.explanation.protected) && self.matches(e))
                        .map(|(i, _)| i).collect();
                    self.list(ui, idxs, "Ningún servicio coincide con la búsqueda o el filtro.");
                });
            }
            Tab::Tareas => {
                self.header(ui, "Tareas programadas", "Se ejecutan al iniciar sesión o al arrancar Windows. Las de Windows piden confirmación y, a menudo, permiso de administrador.");
                self.toolbar(ui, &|e: &Entry| e.kind == SourceKind::ScheduledTask);
                egui::ScrollArea::vertical().id_salt("s-tasks").auto_shrink([false, false]).show(ui, |ui| {
                    let idxs: Vec<usize> = self.entries.iter().enumerate()
                        .filter(|(_, e)| e.kind == SourceKind::ScheduledTask && self.matches(e))
                        .map(|(i, _)| i).collect();
                    if !self.tasks_ready && idxs.is_empty() {
                        empty_state(ui, "Leyendo las tareas programadas… aparecerán aquí en unos segundos.");
                        ui.ctx().request_repaint_after(Duration::from_millis(250));
                    } else {
                        self.list(ui, idxs, "Ninguna tarea coincide con la búsqueda o el filtro.");
                    }
                });
            }
            Tab::Desactivados => {
                let off = self.entries.iter().filter(|e| !e.enabled).count();
                self.header(ui, "Apagadas", "Lo que ya no se enciende solo, tanto si lo apagaste aquí como en el Administrador de tareas. Nada se ha borrado.");
                if off > 0 {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{off} entradas apagadas")).font(regular(13.5)).color(MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button(ui, "Volver a encender todas", Btn::Secondary).clicked() { self.open_dialog(Dialog::BulkOn); }
                        });
                    });
                    ui.add_space(10.0);
                }
                egui::ScrollArea::vertical().id_salt("s-off").auto_shrink([false, false]).show(ui, |ui| {
                    let idxs: Vec<usize> = self.entries.iter().enumerate().filter(|(_, e)| !e.enabled && self.matches(e)).map(|(i, _)| i).collect();
                    self.list(ui, idxs, "Todavía no hay nada apagado. Cuando apagues algo, aparecerá aquí para volver a encenderlo.");
                });
            }
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog.take() else { return };
        // En su primer fotograma, el clic que abrió el diálogo cae fuera de él:
        // no cuenta como «clic en el fondo para cerrar».
        let first = !self.dialog_shown;
        self.dialog_shown = true;
        let frame = egui::Frame::new()
            .fill(SURFACE)
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(24))
            .shadow(Shadow { offset: [0, 16], blur: 40, spread: 0, color: Color32::from_black_alpha(50) });
        let mut keep: Option<Dialog> = None;
        let mut run: Option<(Vec<String>, bool)> = None;

        match dialog {
            Dialog::DisableOne(id) => {
                let Some(idx) = self.index_of(&id) else { return };
                let e = self.entries[idx].clone();
                let mut close = false;
                let resp = egui::Modal::new(Id::new("dlg-one")).frame(frame).backdrop_color(Color32::from_black_alpha(70)).show(ctx, |ui| {
                    ui.set_width(440.0);
                    ui.label(RichText::new(format!("¿Apagar «{}» al iniciar?", e.name)).font(semibold(18.0)).color(INK));
                    ui.add_space(8.0);
                    ui.add(egui::Label::new(RichText::new(&e.explanation.if_disabled).font(regular(13.5)).color(MUTED)).wrap());
                    ui.add_space(6.0);
                    let extra = if e.kind.needs_admin() && !self.admin {
                        "Este cambio necesita permiso de administrador; si Windows lo rechaza, te lo diremos."
                    } else {
                        "Se aplica en el próximo inicio y se puede deshacer cuando quieras."
                    };
                    ui.add(egui::Label::new(RichText::new(extra).font(regular(13.0)).color(FAINT)).wrap());
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button(ui, "Apagar", Btn::Danger).clicked() { run = Some((vec![e.id.clone()], false)); close = true; }
                            if button(ui, "Cancelar", Btn::Secondary).clicked() { close = true; }
                        });
                    });
                });
                if !(close || (resp.should_close() && !first)) { keep = Some(Dialog::DisableOne(id)); }
            }
            Dialog::BulkOff(mut sel) => {
                let candidates: Vec<(String, String, String)> = self.entries.iter()
                    .filter(|e| e.enabled && e.safe_to_disable())
                    .map(|e| (e.id.clone(), e.name.clone(), e.explanation.what.clone()))
                    .collect();
                let mut close = false;
                let resp = egui::Modal::new(Id::new("dlg-bulk")).frame(frame).backdrop_color(Color32::from_black_alpha(70)).show(ctx, |ui| {
                    ui.set_width(500.0);
                    ui.label(RichText::new("Apagar al iniciar").font(semibold(18.0)).color(INK));
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(RichText::new("Marcadas como seguras: no se desinstalan ni pierden funciones, solo dejan de abrirse solas. Desmarca lo que quieras conservar.").font(regular(13.5)).color(MUTED)).wrap());
                    ui.add_space(10.0);
                    egui::Frame::new().stroke(stroke(1.0, RULE)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(6)).show(ui, |ui| {
                        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for (id, name, what) in &candidates {
                                let on = sel.contains(id);
                                if check_row(ui, on, name, &truncate(what, 110)) {
                                    if on { sel.remove(id); } else { sel.insert(id.clone()); }
                                }
                            }
                        });
                    });
                    ui.add_space(16.0);
                    let n = sel.len();
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let label = format!("Apagar {n}");
                            if n > 0 && button(ui, &label, Btn::Primary).clicked() {
                                run = Some((sel.iter().cloned().collect(), false));
                                close = true;
                            }
                            if button(ui, "Cancelar", Btn::Secondary).clicked() { close = true; }
                        });
                    });
                });
                if !(close || (resp.should_close() && !first)) { keep = Some(Dialog::BulkOff(sel)); }
            }
            Dialog::BulkOn => {
                let ids: Vec<String> = self.entries.iter().filter(|e| !e.enabled).map(|e| e.id.clone()).collect();
                let mut close = false;
                let resp = egui::Modal::new(Id::new("dlg-on")).frame(frame).backdrop_color(Color32::from_black_alpha(70)).show(ctx, |ui| {
                    ui.set_width(420.0);
                    ui.label(RichText::new(format!("¿Volver a encender las {}?", ids.len())).font(semibold(18.0)).color(INK));
                    ui.add_space(8.0);
                    ui.add(egui::Label::new(RichText::new("Todas volverán a arrancar con Windows, como antes de apagarlas. Puedes deshacerlo justo después.").font(regular(13.5)).color(MUTED)).wrap());
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button(ui, "Encender todas", Btn::Primary).clicked() { run = Some((ids.clone(), true)); close = true; }
                            if button(ui, "Cancelar", Btn::Secondary).clicked() { close = true; }
                        });
                    });
                });
                if !(close || (resp.should_close() && !first)) { keep = Some(Dialog::BulkOn); }
            }
        }
        self.dialog = keep;
        if let Some((ids, enable)) = run { self.apply(ctx, ids, enable); }
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some(t) = &self.toast else { return };
        let (text, error, action) = (t.text.clone(), t.error, t.action.clone());
        let mut close = false;
        let mut do_action = false;
        egui::Area::new(Id::new("toast"))
            .anchor(Align2::CENTER_BOTTOM, vec2(122.0, -26.0))
            .order(egui::Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgb(0x1B, 0x1F, 0x23))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin { left: 16, right: 10, top: 10, bottom: 10 })
                    .shadow(Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(60) })
                    .show(ui, |ui| {
                        ui.set_max_width(620.0);
                        ui.horizontal(|ui| {
                            let (d, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
                            ui.painter().circle_filled(d.center(), 4.0, if error { Color32::from_rgb(0xF0, 0x6B, 0x63) } else { MINT });
                            ui.add(egui::Label::new(RichText::new(&text).font(regular(13.5)).color(Color32::WHITE)).wrap());
                            let label = match &action {
                                ToastAction::Undo(_) => Some("Deshacer"),
                                ToastAction::Admin => Some("Abrir como administrador"),
                                ToastAction::None => None,
                            };
                            if let Some(l) = label {
                                let g = ui.painter().layout_no_wrap(l.to_string(), semibold(13.5), MINT);
                                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 16.0, 28.0), Sense::click());
                                if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(7), Color32::from_white_alpha(18)); }
                                ui.painter().galley(r.center() - g.size() / 2.0, g, MINT);
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { do_action = true; }
                            }
                            let (r, resp) = ui.allocate_exact_size(vec2(24.0, 28.0), Sense::click());
                            let c = r.center();
                            let col = if resp.hovered() { Color32::WHITE } else { Color32::from_gray(150) };
                            ui.painter().line_segment([c + vec2(-4.0, -4.0), c + vec2(4.0, 4.0)], stroke(1.6, col));
                            ui.painter().line_segment([c + vec2(-4.0, 4.0), c + vec2(4.0, -4.0)], stroke(1.6, col));
                            if resp.on_hover_text("Cerrar").clicked() { close = true; }
                        });
                    });
            });
        if do_action {
            self.toast = None;
            match action {
                ToastAction::Undo(items) => self.undo(ctx, items),
                ToastAction::Admin => self.open_as_admin(ctx),
                ToastAction::None => {}
            }
        } else if close {
            self.toast = None;
        }
    }
}

// ------------------------------------------------------------------ arranque
#[cfg(windows)]
extern "system" {
    fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
    fn AttachConsole(pid: u32) -> i32;
    fn GetStdHandle(n: u32) -> isize;
}

/// Engancha los modos de texto a la consola desde la que se lanzaron
/// (si la salida no está ya redirigida a un archivo o tubería).
fn attach_console() {
    #[cfg(windows)]
    unsafe {
        const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        if h == 0 || h == -1 {
            AttachConsole(u32::MAX);
        }
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let cli = args.iter().any(|a| matches!(a.as_str(), "--scan" | "--set" | "--version" | "-V" | "--help" | "-h"));
    if cli {
        attach_console();
        if args.iter().any(|a| a == "--help" || a == "-h") {
            println!("Arranque {}\n\n  arranque.exe              abre la ventana\n  arranque.exe --scan       imprime todas las entradas en JSON\n  arranque.exe --set <id> on|off\n  arranque.exe --version", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        if args.iter().any(|a| a == "--version" || a == "-V") {
            println!("Arranque {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        if args.iter().any(|a| a == "--scan") {
            let entries = scan::scan_all();
            println!("{}", serde_json::to_string_pretty(&entries).unwrap_or_default());
            eprintln!("{} entradas", entries.len());
            return Ok(());
        }
        if let Some(pos) = args.iter().position(|a| a == "--set") {
            let id = args.get(pos + 1).cloned().unwrap_or_default();
            let on = match args.get(pos + 2).map(String::as_str) {
                Some("on") => true,
                Some("off") => false,
                _ => {
                    eprintln!("ERROR uso: --set <id> on|off");
                    std::process::exit(2);
                }
            };
            let entries = scan::scan_all();
            let Some(entry) = entries.iter().find(|e| e.id == id) else {
                eprintln!("ERROR no se encontró la entrada: {id}");
                std::process::exit(2);
            };
            match scan::set_enabled(entry, on) {
                Ok(msg) => println!("OK {msg}"),
                Err(e) => {
                    eprintln!("ERROR {e}");
                    std::process::exit(2);
                }
            }
            return Ok(());
        }
    }

    // DPI real (PerMonitorV2): nítido al 125 %, 150 %, 200 %…
    #[cfg(windows)]
    unsafe {
        let _ = SetProcessDpiAwarenessContext(-4);
    }

    let icon = egui::IconData { rgba: ICON_RGBA.to_vec(), width: 128, height: 128 };
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Arranque — qué se enciende con tu PC")
            .with_app_id("Arranque")
            .with_icon(Arc::new(icon))
            .with_inner_size([1120.0, 720.0])
            .with_min_inner_size([880.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native("Arranque", opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
