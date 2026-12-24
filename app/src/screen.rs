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
use std::ffi::CString;

/// The rows, in order. TorBox is the first real service wired into the native app.
const HOME_ROWS: [&str; 4] = ["TorBox", "Movies", "Series", "Settings"];
const GROUP: GroupId = GroupId(0);

/// The panel geometry (canvas space, 1920x1080): the v1 panel, now with content in it.
const PANEL: Rect = Rect::new(460.0, 180.0, 1000.0, 700.0);
const ROW_X: f32 = 510.0;
const ROW_Y0: f32 = 370.0;
const ROW_W: f32 = 900.0;
const ROW_H: f32 = 84.0;
const ROW_PITCH: f32 = 100.0;
const ACTION_Y0: f32 = 690.0;
const ACTION_H: f32 = 80.0;
const ACTION_PITCH: f32 = 92.0;
const CATALOG_Y0: f32 = 290.0;
const CATALOG_H: f32 = 60.0;
const CATALOG_PITCH: f32 = 68.0;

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

// ---------------------------------------------------------------------------------------------
// drawing helpers
// ---------------------------------------------------------------------------------------------

// The painter's own `text` takes seven arguments; this wrapper adds NUL-safe string conversion.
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
    let clean = value.replace('\0', " ");
    if let Ok(value) = CString::new(clean) {
        p.text(value.as_ptr(), x, y, size, color, align, bold);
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
            torbox_ui::Page::Movies | torbox_ui::Page::Series => {
                torbox_ui::catalog_row_count(&model)
            }
            torbox_ui::Page::Detail => torbox_ui::detail_action_labels(&model).len().max(1),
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
        let (y0, pitch) = match self.page() {
            torbox_ui::Page::Home => (ROW_Y0, ROW_PITCH),
            torbox_ui::Page::TorBox | torbox_ui::Page::Detail => (ACTION_Y0, ACTION_PITCH),
            torbox_ui::Page::Movies | torbox_ui::Page::Series => (CATALOG_Y0, CATALOG_PITCH),
        };
        let i = ((from.rect.y - y0) / pitch).floor().max(0.0) as u32;
        FocusKey {
            entry: self.entry,
            elem: i.min(self.row_count().saturating_sub(1) as u32),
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
        p.rect(PANEL, 24.0, theme::PANEL_TOP, theme::PANEL_BOT, 0.0);

        match self.page() {
            torbox_ui::Page::Home => self.draw_home(p, focus),
            torbox_ui::Page::TorBox => self.draw_torbox(p, focus),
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
    fn draw_rows(p: Painter, labels: &[&str], focus: Option<u32>, rect: impl Fn(u32) -> Rect) {
        for (i, label) in labels.iter().enumerate() {
            let r = rect(i as u32);
            let focused = focus == Some(i as u32);
            let bg = if focused {
                [0.145, 0.176, 0.243, 1.0]
            } else {
                [0.086, 0.106, 0.153, 1.0]
            };
            p.rect(r, 14.0, bg, bg, if focused { 1.0 } else { 0.0 });
            text(
                p,
                label,
                r.x + r.w * 0.5,
                r.y + (r.h - 34.0 * 1.2) * 0.5,
                34,
                if focused {
                    theme::TEXT_PRIMARY
                } else {
                    theme::TEXT_SECONDARY
                },
                1,
                if focused { 1 } else { 0 },
            );
            if focused {
                p.rring(r, 14.0, 3.0, theme::ACCENT);
            }
        }
    }

    fn draw_home(&self, p: Painter, focus: Option<u32>) {
        text(
            p,
            "Nuvio",
            PANEL.x + PANEL.w * 0.5,
            PANEL.y + 36.0,
            56,
            theme::TEXT_PRIMARY,
            1,
            1,
        );
        Self::draw_rows(p, &HOME_ROWS, focus, row_rect);
        if let Some(sel) = self
            .state
            .selected
            .filter(|i| (*i as usize) < HOME_ROWS.len())
        {
            text(
                p,
                &format!("selected: {}", HOME_ROWS[sel as usize]),
                PANEL.x + PANEL.w * 0.5,
                PANEL.y + PANEL.h - 56.0,
                24,
                theme::TEXT_TERTIARY,
                1,
                0,
            );
        }
    }

    fn draw_catalog(&self, p: Painter, focus: Option<u32>) {
        let page = self.page();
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
        let cx = PANEL.x + PANEL.w * 0.5;
        let left = PANEL.x + 70.0;
        let heading = if page == torbox_ui::Page::Series {
            "Series"
        } else {
            "Movies"
        };
        text(
            p,
            heading,
            cx,
            PANEL.y + 30.0,
            46,
            theme::TEXT_PRIMARY,
            1,
            1,
        );
        text(
            p,
            "Popular · Cinemeta",
            left,
            PANEL.y + 86.0,
            22,
            theme::TEXT_TERTIARY,
            0,
            0,
        );

        if loading {
            text(
                p,
                "Loading catalog…",
                left,
                PANEL.y + 160.0,
                28,
                theme::TEXT_SECONDARY,
                0,
                0,
            );
            return;
        }
        if let Some(error) = error {
            let mut y = PANEL.y + 160.0;
            for line in wrap(&error, 66).into_iter().take(2) {
                text(p, &line, left, y, 26, [1.0, 0.46, 0.46, 1.0], 0, 0);
                y += 32.0;
            }
            Self::draw_rows(p, &["Back"], focus, catalog_rect);
            return;
        }
        if items.is_empty() {
            text(
                p,
                "This catalog returned no titles.",
                left,
                PANEL.y + 160.0,
                28,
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
            let bg = if focused {
                [0.145, 0.176, 0.243, 1.0]
            } else {
                [0.086, 0.106, 0.153, 1.0]
            };
            p.rect(r, 12.0, bg, bg, if focused { 1.0 } else { 0.0 });
            text(
                p,
                &truncate(name, 46),
                r.x + 22.0,
                r.y + 10.0,
                25,
                if focused {
                    theme::TEXT_PRIMARY
                } else {
                    theme::TEXT_READING
                },
                0,
                if focused { 1 } else { 0 },
            );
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
            if !facts.is_empty() {
                text(
                    p,
                    &facts.join(" · "),
                    r.x + 22.0,
                    r.y + 36.0,
                    17,
                    theme::TEXT_TERTIARY,
                    0,
                    0,
                );
            }
            if focused {
                p.rring(r, 12.0, 3.0, theme::ACCENT);
            }
        }
    }

    fn draw_detail(&self, p: Painter, focus: Option<u32>) {
        let (loading, error, meta, matches, match_note, labels) = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                model.detail.loading,
                model.detail.error.clone(),
                model.detail.meta.clone(),
                model
                    .detail
                    .matches
                    .iter()
                    .map(|item| item.name.clone().unwrap_or_else(|| "(unnamed)".into()))
                    .collect::<Vec<_>>(),
                model.detail.match_note.clone(),
                torbox_ui::detail_action_labels(&model),
            )
        };
        let cx = PANEL.x + PANEL.w * 0.5;
        let left = PANEL.x + 70.0;
        if loading {
            text(
                p,
                "Loading title…",
                left,
                PANEL.y + 160.0,
                28,
                theme::TEXT_SECONDARY,
                0,
                0,
            );
            Self::draw_rows(p, labels, focus, action_rect);
            return;
        }
        if let Some(error) = error {
            let mut y = PANEL.y + 120.0;
            for line in wrap(&error, 66).into_iter().take(3) {
                text(p, &line, left, y, 26, [1.0, 0.46, 0.46, 1.0], 0, 0);
                y += 32.0;
            }
            Self::draw_rows(p, labels, focus, action_rect);
            return;
        }
        let Some(meta) = meta else {
            text(
                p,
                "No details available.",
                left,
                PANEL.y + 160.0,
                28,
                theme::TEXT_SECONDARY,
                0,
                0,
            );
            Self::draw_rows(p, labels, focus, action_rect);
            return;
        };
        text(
            p,
            &truncate(&meta.name, 42),
            cx,
            PANEL.y + 28.0,
            44,
            theme::TEXT_PRIMARY,
            1,
            1,
        );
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
        let mut y = PANEL.y + 96.0;
        if !facts.is_empty() {
            text(
                p,
                &truncate(&facts.join(" · "), 80),
                left,
                y,
                23,
                theme::TEXT_SECONDARY,
                0,
                0,
            );
            y += 38.0;
        }
        if let Some(description) = meta.description.as_deref().filter(|v| !v.is_empty()) {
            for line in wrap(description, 78).into_iter().take(4) {
                text(p, &line, left, y, 22, theme::TEXT_READING, 0, 0);
                y += 29.0;
            }
            y += 14.0;
        }
        if let Some(note) = match_note {
            for line in wrap(&note, 78).into_iter().take(2) {
                text(p, &line, left, y, 22, theme::TEXT_SECONDARY, 0, 0);
                y += 28.0;
            }
        }
        for name in matches.iter().take(4) {
            text(
                p,
                &format!("- {}", truncate(name, 70)),
                left,
                y,
                21,
                theme::TEXT_TERTIARY,
                0,
                0,
            );
            y += 27.0;
        }
        Self::draw_rows(p, labels, focus, action_rect);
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
                library: model
                    .library
                    .iter()
                    .map(|item| {
                        let name = item.name.as_deref().unwrap_or("(unnamed)");
                        let size = item.size.map(human_size);
                        (truncate(name, 54), size)
                    })
                    .collect(),
                note: model.note.clone(),
                error: model.error.clone(),
                labels: torbox_ui::action_labels(&model),
            }
        };

        let cx = PANEL.x + PANEL.w * 0.5;
        let left = PANEL.x + 70.0;
        text(
            p,
            "TorBox",
            cx,
            PANEL.y + 30.0,
            48,
            theme::TEXT_PRIMARY,
            1,
            1,
        );

        let mut y = PANEL.y + 112.0;
        let line = |p: Painter, value: &str, y: f32, size: i32, color: [f32; 4], bold: i32| {
            text(p, value, left, y, size, color, 0, bold);
        };
        match &snapshot.status {
            torbox_ui::Status::SignedOut => {
                line(
                    p,
                    "Sign in to your TorBox account to see your cloud library.",
                    y,
                    28,
                    theme::TEXT_SECONDARY,
                    0,
                );
                y += 44.0;
                line(
                    p,
                    "You will get a short code to enter on torbox.app.",
                    y,
                    24,
                    theme::TEXT_TERTIARY,
                    0,
                );
                if let Some(error) = &snapshot.error {
                    y += 54.0;
                    for wrapped in wrap(error, 66).into_iter().take(3) {
                        line(p, &wrapped, y, 26, [1.0, 0.46, 0.46, 1.0], 0);
                        y += 32.0;
                    }
                }
            }
            torbox_ui::Status::Starting => {
                line(p, "Starting TorBox sign-in…", y, 30, theme::TEXT_PRIMARY, 1);
            }
            torbox_ui::Status::Checking => {
                line(
                    p,
                    "Checking your saved TorBox account…",
                    y,
                    30,
                    theme::TEXT_PRIMARY,
                    1,
                );
                if let Some(error) = &snapshot.error {
                    y += 50.0;
                    for wrapped in wrap(error, 66).into_iter().take(3) {
                        line(p, &wrapped, y, 26, [1.0, 0.46, 0.46, 1.0], 0);
                        y += 32.0;
                    }
                }
            }
            torbox_ui::Status::Awaiting { start } => {
                line(
                    p,
                    "Open this page on your phone or computer:",
                    y,
                    26,
                    theme::TEXT_SECONDARY,
                    0,
                );
                y += 40.0;
                let url = if start.verification_url.is_empty() {
                    &start.friendly_verification_url
                } else {
                    &start.verification_url
                };
                line(p, url, y, 30, theme::TEXT_PRIMARY, 1);
                y += 52.0;
                line(p, "Enter this code:", y, 26, theme::TEXT_SECONDARY, 0);
                y += 70.0;
                text(p, &start.user_code, cx, y, 70, theme::ACCENT, 1, 1);
                y += 66.0;
                line(
                    p,
                    &snapshot
                        .note
                        .clone()
                        .unwrap_or_else(|| "Waiting for authorization…".into()),
                    y,
                    24,
                    theme::TEXT_TERTIARY,
                    0,
                );
            }
            torbox_ui::Status::SignedIn => {
                let email = snapshot
                    .user
                    .as_ref()
                    .and_then(|user| user.email.as_deref())
                    .unwrap_or("TorBox account");
                let plan = torbox_ui::plan_name(snapshot.user.as_ref().and_then(|user| user.plan));
                line(p, email, y, 32, theme::TEXT_PRIMARY, 1);
                y += 40.0;
                line(
                    p,
                    &format!(
                        "{} plan · {} items in TorBox cloud",
                        plan,
                        snapshot.library.len()
                    ),
                    y,
                    24,
                    theme::TEXT_SECONDARY,
                    0,
                );
                y += 44.0;
                if let Some(note) = &snapshot.note {
                    line(p, note, y, 24, theme::TEXT_TERTIARY, 0);
                    y += 36.0;
                }
                if let Some(error) = &snapshot.error {
                    for wrapped in wrap(error, 66).into_iter().take(2) {
                        line(p, &wrapped, y, 24, [1.0, 0.46, 0.46, 1.0], 0);
                        y += 30.0;
                    }
                }
                if snapshot.library.is_empty() {
                    line(
                        p,
                        "Your TorBox library is empty.",
                        y,
                        24,
                        theme::TEXT_TERTIARY,
                        0,
                    );
                } else {
                    for (name, size) in snapshot.library.iter().take(4) {
                        line(p, name, y, 24, theme::TEXT_READING, 0);
                        if let Some(size) = size {
                            text(
                                p,
                                size,
                                PANEL.x + PANEL.w - 70.0,
                                y,
                                22,
                                theme::TEXT_TERTIARY,
                                2,
                                0,
                            );
                        }
                        y += 34.0;
                    }
                    if snapshot.library.len() > 4 {
                        line(
                            p,
                            &format!("… and {} more", snapshot.library.len() - 4),
                            y,
                            22,
                            theme::TEXT_TERTIARY,
                            0,
                        );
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
