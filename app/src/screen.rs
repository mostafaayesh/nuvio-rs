//! Nuvio's first real screen: focusable home rows plus the direct TorBox sign-in/library page,
//! drawn with the design system's own ink.
//!
//! The v2 bundle in one crate: `NuvioHost` (the seven associated types the machine asks for),
//! `NuvioScreen` (`Machine` + `Focusable` + `Screen` — the engine drives focus through
//! `neighbour`/`place`, activation lands in `step`), and `NuvioRig` (the dispatcher's host-side
//! bundle: the real `TtfMeasure`, a null mounter's replacement, and the no-op platform legs a
//! desktop has). Background TorBox workers communicate through [`torbox_ui::Shared`]; a model
//! revision bump becomes a dispatcher store landing and repaints the screen.

use crate::torbox_ui;
use nuvio_gfx::text::TtfMeasure;
use nuvio_machine::machine::{
    AppEffect, Canon, Chrome, Cx, EffectDisposition, Effects, EntryId, FocusKey, GroupId, Handled,
    Host, InlineFx, InputKind, InstanceId, Key, LogicalState, Machine, MachineId, ScreenEvent,
    ScreenId, Tick, TimerId,
};
use nuvio_machine::present::{Present, Provenance};
use nuvio_ui::{
    dispatch::{CxParts, Rig, Split},
    frame::Budget,
    screen::{
        At, AxisMask, Dir, DrawFrame, EdgeRule, ElemKind, Focusable, GroupKind, GroupSpec, Mounter,
        Placed, RenderStrategy, ReturnState, Screen, ScreenArg, Seat, Step,
    },
    theme, Painter, Rect,
};
use std::borrow::Cow;

/// The rows, in order. TorBox is the first real service wired into the native app.
const HOME_ROWS: [&str; 4] = ["TorBox", "Movies", "Series", "Settings"];
const GROUP: GroupId = GroupId(0);

/// Full-canvas 10-foot layout: brand and section header on top, a single wide content column.
const PANEL: Rect = Rect::new(0.0, 0.0, 1920.0, 1080.0);
const CONTENT_X: f32 = 140.0;
const CONTENT_W: f32 = 1640.0;
const ROW_X: f32 = CONTENT_X;
const ROW_Y0: f32 = 280.0;
const ROW_W: f32 = CONTENT_W;
const ROW_H: f32 = 116.0;
const ROW_PITCH: f32 = 132.0;
const ACTION_Y0: f32 = 440.0;
const ACTION_H: f32 = 84.0;
const ACTION_PITCH: f32 = 94.0;
const CATALOG_Y0: f32 = 270.0;
const CATALOG_H: f32 = 88.0;
const CATALOG_PITCH: f32 = 98.0;
const LIBRARY_Y0: f32 = 270.0;
const LIBRARY_H: f32 = 92.0;
const LIBRARY_PITCH: f32 = 104.0;
const SEARCH_X: f32 = 250.0;
const SEARCH_Y0: f32 = 380.0;
const SEARCH_TILE_W: f32 = 100.0;
const SEARCH_TILE_H: f32 = 72.0;
const SEARCH_GAP_X: f32 = 10.0;
const SEARCH_PITCH_Y: f32 = 84.0;

/// Surface colours for the app-shell look: flat dark cards with a gold focus edge.
const CARD_IDLE: [f32; 4] = [0.082, 0.102, 0.153, 0.9];
const CARD_FOCUS: [f32; 4] = [0.157, 0.196, 0.278, 1.0];

/// The home rows as label + one-line description.
const HOME_ITEMS: [(&str, &str); 4] = [
    ("TorBox", "Your cloud downloads and direct streaming"),
    ("Movies", "Popular movies from Cinemeta"),
    ("Series", "Popular shows and episodes"),
    ("Settings", "Playback and app preferences"),
];

fn row_rect(i: u32) -> Rect {
    Rect::new(ROW_X, ROW_Y0 + i as f32 * ROW_PITCH, ROW_W, ROW_H)
}

fn action_rect(i: u32) -> Rect {
    Rect::new(ROW_X, ACTION_Y0 + i as f32 * ACTION_PITCH, ROW_W, ACTION_H)
}

fn catalog_rect(i: u32) -> Rect {
    Rect::new(
        ROW_X,
        CATALOG_Y0 + i as f32 * CATALOG_PITCH,
        ROW_W,
        CATALOG_H,
    )
}

fn library_rect(i: usize) -> Rect {
    let row = i % torbox_ui::SEARCH_LIBRARY_VISIBLE;
    Rect::new(
        ROW_X,
        LIBRARY_Y0 + row as f32 * LIBRARY_PITCH,
        ROW_W,
        LIBRARY_H,
    )
}

fn search_tile_rect(i: usize) -> Rect {
    let (row, col) = torbox_ui::search_tile_pos(i);
    Rect::new(
        SEARCH_X + col as f32 * (SEARCH_TILE_W + SEARCH_GAP_X),
        SEARCH_Y0 + row as f32 * SEARCH_PITCH_Y,
        SEARCH_TILE_W,
        SEARCH_TILE_H,
    )
}

fn search_tile_at(x: f32, y: f32) -> usize {
    let col = ((x - SEARCH_X) / (SEARCH_TILE_W + SEARCH_GAP_X))
        .floor()
        .clamp(0.0, 12.0) as usize;
    let row = ((y - SEARCH_Y0) / SEARCH_PITCH_Y).floor().clamp(0.0, 3.0) as usize;
    torbox_ui::search_tile_index(row, col).unwrap_or(0)
}

// ---------------------------------------------------------------------------------------------
// drawing helpers
// ---------------------------------------------------------------------------------------------

thread_local! {
    /// One reusable C string buffer for text drawing, so every label does not allocate.
    static TEXT_BUF: std::cell::RefCell<[u8; 1024]> = const { std::cell::RefCell::new([0u8; 1024]) };
}

/// The painter's own `text` takes seven arguments; this wrapper passes a NUL-safe byte slice
/// through a thread-local scratch buffer (no heap allocation per label).
#[allow(clippy::too_many_arguments)]
fn text(
    p: Painter,
    value: &str,
    x: f32,
    y: f32,
    size: i32,
    color: [f32; 4],
    align: i32,
    bold: i32,
) {
    // Keep the text within the buffer on a UTF-8 character boundary.
    let mut end = value.len().min(1023);
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    let source = &value[..end];
    TEXT_BUF.with(|cell| {
        let mut buf = cell.borrow_mut();
        for (dst, byte) in buf.iter_mut().zip(source.bytes()) {
            *dst = if byte == 0 { b' ' } else { byte };
        }
        buf[source.len()] = 0;
        p.text(buf.as_ptr().cast(), x, y, size, color, align, bold);
    });
}

/// One content card: a flat surface with a gold pointer bar on the focused row.
fn card(p: Painter, r: Rect, focused: bool) {
    let fill = if focused { CARD_FOCUS } else { CARD_IDLE };
    p.rect(r, 18.0, fill, fill, 0.0);
    if focused {
        p.rring(r, 18.0, 2.5, theme::ACCENT);
        let bar = Rect::new(r.x + 14.0, r.y + 20.0, 6.0, r.h - 40.0);
        p.rect(bar, 3.0, theme::ACCENT, theme::ACCENT, 0.0);
    }
}

/// App header: brand line, section title, subtitle, and an optional right-aligned meta line.
fn header(p: Painter, title: &str, subtitle: &str, meta: &str) {
    text(p, "NUVIO", CONTENT_X, 44.0, 22, theme::ACCENT, 0, 1);
    text(p, title, CONTENT_X, 80.0, 68, theme::TEXT_PRIMARY, 0, 1);
    text(
        p,
        subtitle,
        CONTENT_X,
        170.0,
        28,
        theme::TEXT_TERTIARY,
        0,
        0,
    );
    if !meta.is_empty() {
        text(
            p,
            meta,
            CONTENT_X + CONTENT_W,
            96.0,
            26,
            theme::TEXT_TERTIARY,
            2,
            0,
        );
    }
}

/// Two-line card text: primary label on top, muted meta line below.
fn card_text(p: Painter, r: Rect, title: &str, meta: &str, focused: bool, title_size: i32) {
    text(
        p,
        title,
        r.x + 40.0,
        r.y + 18.0,
        title_size,
        if focused {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_READING
        },
        0,
        if focused { 1 } else { 0 },
    );
    if !meta.is_empty() {
        text(
            p,
            meta,
            r.x + 40.0,
            r.y + r.h - 32.0,
            24,
            theme::TEXT_TERTIARY,
            0,
            0,
        );
    }
}

fn wrap(value: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in value.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > max_chars {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn truncate(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        value.to_owned()
    } else {
        let mut out: String = value.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn human_size(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= GB {
        format!("{:.2} GB", bytes as f64 / GB)
    } else {
        format!("{:.0} MB", bytes as f64 / MB)
    }
}

// ---------------------------------------------------------------------------------------------
// the host
// ---------------------------------------------------------------------------------------------

pub struct NuvioHost;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NuvioArg {
    Home,
}

impl ScreenArg for NuvioArg {
    fn chrome(&self) -> Chrome {
        Chrome::None
    }
    fn id(&self) -> ScreenId {
        ScreenId(1)
    }
    fn title(&self) -> Option<&str> {
        None
    }
    fn same_instance(&self, other: &Self) -> bool {
        self == other
    }
}

/// No effects yet: the screen changes its own/shared state and asks the adapters for nothing.
#[derive(Clone, Copy, Debug)]
pub enum NuvioFx {}

impl AppEffect for NuvioFx {
    type Inline = Self;
    type ExternalFx = Self;
    fn route(self) -> EffectDisposition<Self, Self> {
        match self {}
    }
}

#[derive(Clone, Copy, Debug)]
pub enum NuvioMsg {}

#[derive(Default)]
pub struct NuvioInit;

impl LogicalState for NuvioArg {
    fn write(&self, w: &mut Canon) {
        w.u32(0);
    }
    fn probe(&self, out: &mut String) {
        out.push_str("nuvio_arg");
    }
}

impl LogicalState for NuvioInit {
    fn write(&self, w: &mut Canon) {
        w.u32(0);
    }
    fn probe(&self, out: &mut String) {
        out.push_str("nuvio_init");
    }
}

impl Host for NuvioHost {
    type Arg = NuvioArg;
    type Fx = NuvioFx;
    type Msg = NuvioMsg;
    type Elem = u32;
    type Views<'a> = ();
    type Init = NuvioInit;
    type Memory = ();
}

// ---------------------------------------------------------------------------------------------
// the screen
// ---------------------------------------------------------------------------------------------

#[derive(Default)]
pub struct NuvioState {
    pub keys: u32,
    pub selected: Option<u32>,
}

impl LogicalState for NuvioState {
    fn write(&self, w: &mut Canon) {
        w.u32(self.keys).u32(self.selected.unwrap_or(u32::MAX));
    }
    fn probe(&self, out: &mut String) {
        out.push_str(&format!("keys={} selected={:?}", self.keys, self.selected));
    }
}

pub struct NuvioScreen {
    entry: EntryId,
    pub state: NuvioState,
    shared: torbox_ui::Shared,
}

impl NuvioScreen {
    pub fn new(entry: EntryId, shared: torbox_ui::Shared) -> Self {
        Self {
            entry,
            state: NuvioState::default(),
            shared,
        }
    }

    fn page(&self) -> torbox_ui::Page {
        self.shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .page
    }

    fn row_count(&self) -> usize {
        let model = self
            .shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match model.page {
            torbox_ui::Page::Home => HOME_ROWS.len(),
            torbox_ui::Page::TorBox => torbox_ui::action_labels(&model).len().max(1),
            torbox_ui::Page::Library => torbox_ui::library_row_count(&model),
            torbox_ui::Page::Search => torbox_ui::SEARCH_TILES.len(),
            torbox_ui::Page::Movies | torbox_ui::Page::Series => {
                torbox_ui::catalog_row_count(&model)
            }
            torbox_ui::Page::Detail => torbox_ui::detail_labels(&model).len().max(1),
        }
    }

    fn invalidate(&self, fx: &mut Effects<'_, NuvioHost>) {
        fx.invalidate(Provenance::Landing(fx.from()));
    }
}

impl Machine<NuvioHost> for NuvioScreen {
    type Ev = ScreenEvent<NuvioHost>;

    fn step(
        &mut self,
        ev: &Self::Ev,
        _cx: &Cx<'_, NuvioHost>,
        fx: &mut Effects<'_, NuvioHost>,
    ) -> Handled {
        match ev {
            ScreenEvent::StoreChanged(_, _) => {
                self.invalidate(fx);
                Handled::Yes
            }
            ScreenEvent::Activate(elem) => {
                self.state.keys += 1;
                self.state.selected = Some(*elem);
                torbox_ui::on_action(&self.shared, *elem);
                self.invalidate(fx);
                Handled::Yes
            }
            ScreenEvent::Input(event)
                if matches!(&event.kind, InputKind::Key { key: Key::Ok, .. }) =>
            {
                if let Some(focus) = _cx.focus.current {
                    self.state.keys += 1;
                    self.state.selected = Some(focus.elem);
                    torbox_ui::on_action(&self.shared, focus.elem);
                    self.invalidate(fx);
                    Handled::Yes
                } else {
                    Handled::No
                }
            }
            ScreenEvent::Input(event)
                if matches!(&event.kind, InputKind::Key { key: Key::Back, .. }) =>
            {
                if torbox_ui::back(&self.shared) {
                    self.state.selected = None;
                    self.invalidate(fx);
                    Handled::Yes
                } else {
                    Handled::No
                }
            }
            _ => Handled::No,
        }
    }
}

impl Focusable<NuvioHost> for NuvioScreen {
    fn groups(&self, _cx: &Cx<'_, NuvioHost>, out: &mut Vec<GroupSpec>) {
        out.push(GroupSpec {
            id: GROUP,
            kind: GroupKind::Row { wrap: false },
            seat: Seat::Nearest,
            reachable: AxisMask::BOTH,
            edge: [EdgeRule::Geometric; 4],
            extent: PANEL,
            len: self.row_count(),
            elem: ElemKind::Card,
        });
    }

    fn group_of(&self, key: &u32, _cx: &Cx<'_, NuvioHost>) -> Option<GroupId> {
        ((*key as usize) < self.row_count()).then_some(GROUP)
    }

    fn neighbour(&self, key: FocusKey<u32>, dir: Dir, _cx: &Cx<'_, NuvioHost>) -> Step<u32> {
        let rows = self.row_count();
        let i = key.elem as usize;
        if self.page() == torbox_ui::Page::Search {
            let (row, col) = torbox_ui::search_tile_pos(i.min(torbox_ui::SEARCH_TILES.len() - 1));
            let target = match dir {
                Dir::Left => col
                    .checked_sub(1)
                    .and_then(|c| torbox_ui::search_tile_index(row, c)),
                Dir::Right => torbox_ui::search_tile_index(row, col + 1),
                Dir::Up => row
                    .checked_sub(1)
                    .and_then(|r| torbox_ui::search_tile_index(r, col)),
                Dir::Down => torbox_ui::search_tile_index(row + 1, col),
            };
            return match target {
                Some(elem) => Step::Move(FocusKey {
                    entry: key.entry,
                    elem: elem as u32,
                }),
                None => Step::Edge,
            };
        }
        match dir {
            Dir::Up if i > 0 => Step::Move(FocusKey {
                entry: key.entry,
                elem: key.elem - 1,
            }),
            Dir::Down if i + 1 < rows => Step::Move(FocusKey {
                entry: key.entry,
                elem: key.elem + 1,
            }),
            _ => Step::Edge,
        }
    }

    fn place(&self, key: &u32, _cx: &Cx<'_, NuvioHost>, _at: At) -> Option<Placed> {
        if (*key as usize) >= self.row_count() {
            return None;
        }
        let r = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match model.page {
                torbox_ui::Page::Home => row_rect(*key),
                torbox_ui::Page::TorBox | torbox_ui::Page::Detail => action_rect(*key),
                torbox_ui::Page::Movies | torbox_ui::Page::Series => catalog_rect(*key),
                torbox_ui::Page::Library => library_rect(*key as usize),
                torbox_ui::Page::Search => search_tile_rect(*key as usize),
            }
        };
        Some(Placed {
            rect: r,
            rest_rect: r,
            clip: Rect::FULL,
            index: Some(*key),
        })
    }

    fn reconcile(&self, want: FocusKey<u32>, _cx: &Cx<'_, NuvioHost>) -> FocusKey<u32> {
        FocusKey {
            entry: want.entry,
            elem: want.elem.min(self.row_count().saturating_sub(1) as u32),
        }
    }

    fn seat(&self, _g: GroupId, from: Placed, _cx: &Cx<'_, NuvioHost>) -> FocusKey<u32> {
        let elem = match self.page() {
            torbox_ui::Page::Search => search_tile_at(from.rect.x, from.rect.y),
            torbox_ui::Page::Library => ((from.rect.y - LIBRARY_Y0) / LIBRARY_PITCH)
                .floor()
                .clamp(0.0, torbox_ui::SEARCH_LIBRARY_VISIBLE as f32 - 1.0)
                as usize,
            page => {
                let (y0, pitch) = match page {
                    torbox_ui::Page::Home => (ROW_Y0, ROW_PITCH),
                    torbox_ui::Page::TorBox | torbox_ui::Page::Detail => (ACTION_Y0, ACTION_PITCH),
                    _ => (CATALOG_Y0, CATALOG_PITCH),
                };
                ((from.rect.y - y0) / pitch).floor().max(0.0) as usize
            }
        };
        FocusKey {
            entry: self.entry,
            elem: (elem as u32).min(self.row_count().saturating_sub(1) as u32),
        }
    }
}

impl Screen<NuvioHost> for NuvioScreen {
    fn name(&self) -> &'static str {
        "nuvio-home"
    }

    fn state(&self) -> &dyn LogicalState {
        &self.state
    }

    fn crumb(&self, _cx: &Cx<'_, NuvioHost>) -> Option<Cow<'_, str>> {
        None
    }

    fn prepare(&mut self, _b: &mut Budget, _cx: &Cx<'_, NuvioHost>) {}

    fn draw(&mut self, f: &mut DrawFrame<'_, '_, NuvioHost>) {
        let p = f.painter;
        // No panel paints when the painter is in a layout/recording pass; keeping one block makes
        // the whole frame skip consistently.
        let focus = f.cx.focus.current.map(|k| k.elem);
        p.rect(
            PANEL,
            0.0,
            [0.043, 0.062, 0.106, 1.0],
            [0.016, 0.024, 0.043, 1.0],
            0.0,
        );

        match self.page() {
            torbox_ui::Page::Home => self.draw_home(p, focus),
            torbox_ui::Page::TorBox => self.draw_torbox(p, focus),
            torbox_ui::Page::Library => self.draw_library(p, focus),
            torbox_ui::Page::Search => self.draw_search(p, focus),
            torbox_ui::Page::Movies | torbox_ui::Page::Series => self.draw_catalog(p, focus),
            torbox_ui::Page::Detail => self.draw_detail(p, focus),
        }
    }

    fn render(&self) -> RenderStrategy {
        RenderStrategy::Page
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

impl NuvioScreen {
    fn draw_rows<S: AsRef<str>>(
        p: Painter,
        labels: &[S],
        focus: Option<u32>,
        rect: impl Fn(u32) -> Rect,
    ) {
        for (i, label) in labels.iter().enumerate() {
            let r = rect(i as u32);
            let focused = focus == Some(i as u32);
            card(p, r, focused);
            text(
                p,
                label.as_ref(),
                r.x + 40.0,
                r.y + (r.h - 38.0 * 1.2) * 0.5,
                38,
                if focused {
                    theme::TEXT_PRIMARY
                } else {
                    theme::TEXT_SECONDARY
                },
                0,
                if focused { 1 } else { 0 },
            );
        }
    }

    fn draw_home(&self, p: Painter, focus: Option<u32>) {
        header(p, "Nuvio", "Your media, on the big screen.", "");
        for (i, (label, description)) in HOME_ITEMS.iter().enumerate() {
            let r = row_rect(i as u32);
            let focused = focus == Some(i as u32);
            card(p, r, focused);
            card_text(p, r, label, description, focused, 40);
        }
    }

    fn draw_catalog(&self, p: Painter, focus: Option<u32>) {
        let page = self.page();
        let left = CONTENT_X;
        let heading = if page == torbox_ui::Page::Series {
            "Series"
        } else {
            "Movies"
        };
        header(p, heading, "Popular · Cinemeta", "");
        let (loading, error, items) = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                model.catalog.loading,
                model.catalog.error.clone(),
                model
                    .catalog
                    .items
                    .iter()
                    .take(8)
                    .map(|item| {
                        (
                            item.name.clone(),
                            item.release_info.clone().or_else(|| item.released.clone()),
                            item.imdb_rating.clone(),
                        )
                    })
                    .collect::<Vec<_>>(),
            )
        };
        if loading {
            text(
                p,
                "Loading catalog…",
                left,
                CATALOG_Y0 + 40.0,
                34,
                theme::TEXT_SECONDARY,
                0,
                0,
            );
            return;
        }
        if let Some(error) = error {
            let mut y = CATALOG_Y0 + 40.0;
            for line in wrap(&error, 60).into_iter().take(2) {
                text(p, &line, left, y, 32, [1.0, 0.46, 0.46, 1.0], 0, 0);
                y += 40.0;
            }
            Self::draw_rows(p, &["Back"], focus, catalog_rect);
            return;
        }
        if items.is_empty() {
            text(
                p,
                "This catalog returned no titles.",
                left,
                CATALOG_Y0 + 40.0,
                34,
                theme::TEXT_SECONDARY,
                0,
                0,
            );
            Self::draw_rows(p, &["Back"], focus, catalog_rect);
            return;
        }
        for (i, (name, year, rating)) in items.iter().enumerate() {
            let r = catalog_rect(i as u32);
            let focused = focus == Some(i as u32);
            card(p, r, focused);
            let mut facts = Vec::new();
            if let Some(year) = year.as_deref() {
                let year = if year.len() > 10 { &year[..10] } else { year };
                if !year.is_empty() {
                    facts.push(year.to_owned());
                }
            }
            if let Some(rating) = rating.as_deref().filter(|v| !v.is_empty()) {
                facts.push(format!("IMDb {rating}"));
            }
            card_text(p, r, &truncate(name, 54), &facts.join(" · "), focused, 36);
        }
    }

    fn draw_detail(&self, p: Painter, focus: Option<u32>) {
        let (loading, error, meta, match_note, stream_note, stream_error, labels) = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                model.detail.loading,
                model.detail.error.clone(),
                model.detail.meta.clone(),
                model.detail.match_note.clone(),
                model.stream_note.clone(),
                model.stream_error.clone(),
                torbox_ui::detail_labels(&model),
            )
        };
        let left = CONTENT_X;
        if loading {
            header(p, "Loading title…", "", "");
            return;
        }
        if let Some(error) = error {
            header(p, "Title", "", "");
            for (i, line) in wrap(&error, 64).into_iter().take(3).enumerate() {
                text(
                    p,
                    &line,
                    left,
                    230.0 + i as f32 * 38.0,
                    30,
                    [1.0, 0.46, 0.46, 1.0],
                    0,
                    0,
                );
            }
            Self::draw_rows(p, &labels, focus, action_rect);
            return;
        }
        let Some(meta) = meta else {
            header(p, "No details available", "", "");
            return;
        };
        let mut facts = Vec::new();
        if let Some(info) = meta.release_info.as_deref().filter(|v| !v.is_empty()) {
            facts.push(info.to_owned());
        }
        if let Some(rating) = meta.imdb_rating.as_deref().filter(|v| !v.is_empty()) {
            facts.push(format!("IMDb {rating}"));
        }
        if let Some(runtime) = meta.runtime.as_deref().filter(|v| !v.is_empty()) {
            facts.push(runtime.to_owned());
        }
        if !meta.genres.is_empty() {
            facts.push(meta.genres.join(", "));
        }
        header(
            p,
            &truncate(&meta.name, 46),
            &truncate(&facts.join(" · "), 84),
            "",
        );
        let mut y = 222.0;
        if let Some(description) = meta.description.as_deref().filter(|v| !v.is_empty()) {
            for line in wrap(description, 86).into_iter().take(2) {
                text(p, &line, left, y, 28, theme::TEXT_READING, 0, 0);
                y += 38.0;
            }
        }
        if let Some(note) = match_note {
            for line in wrap(&note, 86).into_iter().take(1) {
                text(p, &line, left, y, 26, theme::TEXT_SECONDARY, 0, 0);
                y += 36.0;
            }
        }
        if let Some(note) = stream_note {
            for line in wrap(&note, 86).into_iter().take(1) {
                text(p, &line, left, y, 26, theme::ACCENT, 0, 0);
                y += 36.0;
            }
        }
        if let Some(error) = stream_error {
            for line in wrap(&error, 86).into_iter().take(2) {
                text(p, &line, left, y, 26, [1.0, 0.46, 0.46, 1.0], 0, 0);
                y += 34.0;
            }
        }
        Self::draw_rows(p, &labels, focus, action_rect);
    }

    fn draw_library(&self, p: Painter, focus: Option<u32>) {
        let visible = torbox_ui::SEARCH_LIBRARY_VISIBLE;
        let page_start = (focus.unwrap_or(0) as usize / visible) * visible;
        let model = self
            .shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let view = &model.library_view;
        let total = view.items.len();
        let title = truncate(&view.title, 44);
        let meta = if total > visible {
            format!(
                "{}-{} of {total}",
                page_start + 1,
                (page_start + visible).min(total)
            )
        } else {
            String::new()
        };
        header(
            p,
            &title,
            "Select a video to stream · Back to go back",
            &meta,
        );
        if view.loading {
            text(
                p,
                "Loading TorBox library…",
                CONTENT_X,
                LIBRARY_Y0 + 40.0,
                34,
                theme::TEXT_SECONDARY,
                0,
                0,
            );
            return;
        }
        if let Some(error) = &view.error {
            for (i, line) in wrap(error, 68).into_iter().take(2).enumerate() {
                text(
                    p,
                    &line,
                    CONTENT_X,
                    LIBRARY_Y0 + 40.0 + i as f32 * 40.0,
                    32,
                    [1.0, 0.46, 0.46, 1.0],
                    0,
                    0,
                );
            }
            Self::draw_rows(p, &["Back"], focus, |i| library_rect(i as usize));
            return;
        }
        if view.items.is_empty() {
            text(
                p,
                "No items in this TorBox list.",
                CONTENT_X,
                LIBRARY_Y0 + 40.0,
                34,
                theme::TEXT_SECONDARY,
                0,
                0,
            );
            Self::draw_rows(p, &["Back"], focus, |i| library_rect(i as usize));
            return;
        }
        if let Some(message) = model
            .stream_error
            .as_deref()
            .or(model.stream_note.as_deref())
            .filter(|value| !value.is_empty())
        {
            let is_error = model.stream_error.is_some();
            text(
                p,
                &truncate(message, 84),
                CONTENT_X + CONTENT_W,
                168.0,
                26,
                if is_error {
                    [1.0, 0.46, 0.46, 1.0]
                } else {
                    theme::ACCENT
                },
                2,
                0,
            );
        }
        for (slot, item) in view.items.iter().skip(page_start).take(visible).enumerate() {
            let element = (page_start + slot) as u32;
            let r = library_rect(element as usize);
            let focused = focus == Some(element);
            card(p, r, focused);
            let name = truncate(item.name.as_deref().unwrap_or("(unnamed)"), 62);
            let kind = match item.download_type.to_ascii_lowercase().as_str() {
                "torrent" | "torrents" => "Torrent",
                "usenet" => "Usenet",
                "webdl" | "web_download" | "webdownload" => "Web",
                _ => "Item",
            };
            let mut facts = vec![kind.to_owned()];
            if let Some(size) = item.size {
                facts.push(human_size(size));
            }
            if let Some(state) = item.download_state.as_deref().filter(|v| !v.is_empty()) {
                facts.push(state.to_owned());
            }
            card_text(p, r, &name, &facts.join(" · "), focused, 36);
        }
    }

    fn draw_search(&self, p: Painter, focus: Option<u32>) {
        let (query, error, loading) = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                model.search_query.clone(),
                model.search_error.clone(),
                model.search_loading,
            )
        };
        header(
            p,
            "Search TorBox",
            "Type a title with the remote, then choose Search.",
            "",
        );
        let field = Rect::new(CONTENT_X, 206.0, CONTENT_W, 96.0);
        p.rect(field, 24.0, CARD_IDLE, CARD_IDLE, 0.0);
        p.rring(field, 24.0, 2.0, [1.0, 1.0, 1.0, 0.12]);
        if query.is_empty() {
            text(
                p,
                "Movie or file name…",
                field.x + 38.0,
                field.y + 26.0,
                36,
                theme::TEXT_TERTIARY,
                0,
                0,
            );
        } else {
            text(
                p,
                &truncate(&query, 62),
                field.x + 38.0,
                field.y + 26.0,
                36,
                theme::TEXT_PRIMARY,
                0,
                0,
            );
        }
        if loading {
            text(
                p,
                "Searching TorBox…",
                CONTENT_X,
                326.0,
                28,
                theme::ACCENT,
                0,
                0,
            );
        } else if let Some(error) = error {
            text(
                p,
                &truncate(&error, 72),
                CONTENT_X,
                326.0,
                28,
                [1.0, 0.46, 0.46, 1.0],
                0,
                0,
            );
        }
        for (i, label) in torbox_ui::SEARCH_TILES.iter().enumerate() {
            let r = search_tile_rect(i);
            let focused = focus == Some(i as u32);
            let fill = if focused { CARD_FOCUS } else { CARD_IDLE };
            p.rect(r, 14.0, fill, fill, 0.0);
            if focused {
                p.rring(r, 14.0, 3.0, theme::ACCENT);
            }
            let size = if label.len() > 1 { 22 } else { 34 };
            text(
                p,
                label,
                r.x + r.w * 0.5,
                r.y + (r.h - size as f32 * 1.2) * 0.5,
                size,
                if focused {
                    theme::TEXT_PRIMARY
                } else {
                    theme::TEXT_SECONDARY
                },
                1,
                if focused { 1 } else { 0 },
            );
        }
    }

    fn draw_torbox(&self, p: Painter, focus: Option<u32>) {
        let snapshot = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            torbox_ui::PageSnapshot {
                status: model.status.clone(),
                user: model.user.clone(),
                library_count: model.library.len(),
                note: model.note.clone(),
                error: model.error.clone(),
                labels: torbox_ui::action_labels(&model),
            }
        };
        header(p, "TorBox", "Direct cloud account and streaming.", "");

        let left = CONTENT_X;
        let mut y = 222.0;
        let line = |p: Painter, value: &str, y: f32, size: i32, color: [f32; 4], bold: i32| {
            text(p, value, left, y, size, color, 0, bold);
        };
        match &snapshot.status {
            torbox_ui::Status::SignedOut => {
                line(
                    p,
                    "Sign in to your TorBox account to see your cloud library.",
                    y,
                    32,
                    theme::TEXT_SECONDARY,
                    0,
                );
                y += 52.0;
                line(
                    p,
                    "You will get a short code to enter on torbox.app.",
                    y,
                    28,
                    theme::TEXT_TERTIARY,
                    0,
                );
                if let Some(error) = &snapshot.error {
                    y += 56.0;
                    for wrapped in wrap(error, 64).into_iter().take(2) {
                        line(p, &wrapped, y, 28, [1.0, 0.46, 0.46, 1.0], 0);
                        y += 36.0;
                    }
                }
            }
            torbox_ui::Status::Starting => {
                line(p, "Starting TorBox sign-in…", y, 34, theme::TEXT_PRIMARY, 1);
            }
            torbox_ui::Status::Checking => {
                line(
                    p,
                    "Checking your saved TorBox account…",
                    y,
                    34,
                    theme::TEXT_PRIMARY,
                    1,
                );
                if let Some(error) = &snapshot.error {
                    y += 52.0;
                    for wrapped in wrap(error, 64).into_iter().take(2) {
                        line(p, &wrapped, y, 28, [1.0, 0.46, 0.46, 1.0], 0);
                        y += 36.0;
                    }
                }
            }
            torbox_ui::Status::Awaiting { start } => {
                line(
                    p,
                    "Open this page on your phone or computer:",
                    y,
                    28,
                    theme::TEXT_SECONDARY,
                    0,
                );
                y += 42.0;
                let url = if start.verification_url.is_empty() {
                    &start.friendly_verification_url
                } else {
                    &start.verification_url
                };
                line(p, url, y, 32, theme::TEXT_PRIMARY, 1);
                y += 46.0;
                line(
                    p,
                    "Enter this code on torbox.app:",
                    y,
                    26,
                    theme::TEXT_SECONDARY,
                    0,
                );
                y += 26.0;
                text(
                    p,
                    &start.user_code,
                    CONTENT_X + CONTENT_W * 0.5,
                    y,
                    76,
                    theme::ACCENT,
                    1,
                    1,
                );
            }
            torbox_ui::Status::SignedIn => {
                let email = snapshot
                    .user
                    .as_ref()
                    .and_then(|user| user.email.as_deref())
                    .unwrap_or("TorBox account");
                let plan = torbox_ui::plan_name(snapshot.user.as_ref().and_then(|user| user.plan));
                line(p, email, y, 38, theme::TEXT_PRIMARY, 1);
                y += 48.0;
                line(
                    p,
                    &format!(
                        "{} plan · {} items in TorBox cloud",
                        plan, snapshot.library_count
                    ),
                    y,
                    28,
                    theme::TEXT_SECONDARY,
                    0,
                );
                y += 46.0;
                line(
                    p,
                    "Open library to browse or Search library to filter.",
                    y,
                    26,
                    theme::TEXT_SECONDARY,
                    0,
                );
                if let Some(note) = &snapshot.note {
                    y += 40.0;
                    line(p, note, y, 26, theme::TEXT_TERTIARY, 0);
                }
                if let Some(error) = &snapshot.error {
                    y += 42.0;
                    for wrapped in wrap(error, 64).into_iter().take(2) {
                        line(p, &wrapped, y, 26, [1.0, 0.46, 0.46, 1.0], 0);
                        y += 32.0;
                    }
                }
            }
        }

        Self::draw_rows(p, snapshot.labels, focus, action_rect);
    }
}

// ---------------------------------------------------------------------------------------------
// the rig
// ---------------------------------------------------------------------------------------------

/// The mounter: every argument mounts the one screen, sharing the TorBox model.
pub struct NuvioMounter {
    shared: torbox_ui::Shared,
}

impl Mounter<NuvioHost> for NuvioMounter {
    fn mount(
        &mut self,
        _id: InstanceId,
        _arg: &NuvioArg,
        _ret: &ReturnState<u32>,
        cx: &Cx<'_, NuvioHost>,
        _fx: &mut Effects<'_, NuvioHost>,
    ) -> Box<dyn Screen<NuvioHost>> {
        let entry = match cx.owner {
            nuvio_machine::machine::InputOwner::Entry(e) => e,
            _ => EntryId(0),
        };
        Box::new(NuvioScreen::new(entry, self.shared.clone()))
    }
}

/// The dispatcher's host-side bundle: the real font measure and the no-op platform legs a desktop
/// has (no LS2 bus, no opaque region, no storage helper).
pub struct NuvioRig {
    mounter: NuvioMounter,
    measure: TtfMeasure,
    start: std::time::Instant,
}

impl NuvioRig {
    pub fn new(shared: torbox_ui::Shared) -> Self {
        Self {
            mounter: NuvioMounter { shared },
            measure: TtfMeasure,
            start: std::time::Instant::now(),
        }
    }
}

impl Rig<NuvioHost> for NuvioRig {
    fn split(&mut self) -> Split<'_, NuvioHost> {
        Split {
            mounter: &mut self.mounter,
            views: (),
            measure: &self.measure,
        }
    }

    fn deliver(
        &mut self,
        _to: MachineId,
        _msg: &NuvioMsg,
        _parts: &CxParts<u32>,
        _fx: &mut Effects<'_, NuvioHost>,
    ) -> Handled {
        Handled::No
    }

    fn timer(
        &mut self,
        _owner: MachineId,
        _id: TimerId,
        _parts: &CxParts<u32>,
        _fx: &mut Effects<'_, NuvioHost>,
    ) {
    }

    fn app_fx(
        &mut self,
        _from: MachineId,
        _fx: InlineFx<NuvioHost>,
        _parts: &CxParts<u32>,
        _out: &mut Effects<'_, NuvioHost>,
    ) {
    }

    fn log(&mut self, line: &str) {
        nuvio_base::eventlog::log(line);
    }

    /// The presentation the draw walk folds into the painter's alpha. v2's screen has no entrance:
    /// it stands at full alpha, exactly as the fixture rig does.
    fn navigation_presentation(
        &self,
        _nav: &nuvio_ui::containers::Navigation<NuvioHost>,
    ) -> nuvio_ui::screen::NavPresentation {
        nuvio_ui::screen::NavPresentation {
            page_alpha: 1.0,
            chrome_alpha: 1.0,
            view_tab: None,
            blur_amount: 0.0,
            chrome_lift: 0.0,
        }
    }

    fn prepare(&mut self, _b: &mut Budget, _present: &mut Present) {}

    fn ls2_pump(&mut self) {}

    fn opaque_route(&mut self, _video_plane_bound: bool) {}

    fn clear_opaque_region(&mut self) {}

    fn now_us(&self) -> u64 {
        self.start.elapsed().as_micros() as u64
    }
}

/// The frame's clock: milliseconds since the loop started, with the delta the integrators take.
pub fn frame_tick(start: std::time::Instant, last_ms: u32) -> (Tick, u32) {
    let ms = start.elapsed().as_millis() as u32;
    let dt_us = ms.saturating_sub(last_ms) * 1000;
    (Tick { ms, dt_us }, ms)
}
