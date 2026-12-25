//! Nuvio's screen set: focusable content plus the floating sidebar. Drawn in the Cabin
//! "Little Meridian" style (see `look`): flat dark surfaces, rounded cards, stepped shadows,
//! blue-noise dithered backdrop and a single Fire accent on the focused item.

use crate::look;
use crate::torbox_ui;
use nuvio_gfx::text::TtfMeasure;
use nuvio_machine::machine::{
    AppEffect, Canon, Chrome, Cx, Edge, EffectDisposition, Effects, EntryId, FocusKey, GroupId,
    Handled, Host, InlineFx, InputKind, InstanceId, Key, LogicalState, Machine, MachineId,
    ScreenEvent, ScreenId, Tick, TimerId,
};
use nuvio_machine::present::{Present, Provenance};
use nuvio_ui::{
    dispatch::{CxParts, Rig, Split},
    frame::Budget,
    screen::{
        At, AxisMask, Dir, DrawFrame, EdgeRule, ElemKind, Focusable, GroupKind, GroupSpec, Mounter,
        Placed, RenderStrategy, ReturnState, Screen, ScreenArg, Seat, Step,
    },
    Painter, Rect,
};
use std::borrow::Cow;
use std::cell::Cell;

/// Sidebar entries on Home: five destinations and the TorBox account block.
const HOME_ITEMS: usize = 7;
const GROUP: GroupId = GroupId(0);

const PANEL: Rect = Rect::new(0.0, 0.0, 1920.0, 1080.0);
const CONTENT_X: f32 = 96.0;
const CONTENT_W: f32 = 1728.0;
const CONTENT_RIGHT: f32 = 1824.0;

const SIDEBAR_X: f32 = 48.0;
const SIDEBAR_Y0: f32 = 182.0;
const SIDEBAR_W: f32 = 204.0;
const SIDEBAR_H: f32 = 66.0;
const SIDEBAR_PITCH: f32 = 70.0;

const ROW_X: f32 = CONTENT_X;
const ROW_W: f32 = CONTENT_W;

const ACTION_Y0: f32 = 470.0;
const ACTION_H: f32 = 84.0;
const ACTION_PITCH: f32 = 98.0;

const CATALOG_Y0: f32 = 228.0;
const CATALOG_H: f32 = 92.0;
const CATALOG_PITCH: f32 = 106.0;

const LIBRARY_Y0: f32 = 228.0;
const LIBRARY_H: f32 = 96.0;
const LIBRARY_PITCH: f32 = 112.0;

const SEARCH_X: f32 = 340.0;
const SEARCH_Y0: f32 = 360.0;
const SEARCH_TILE_W: f32 = 96.0;
const SEARCH_TILE_H: f32 = 64.0;
const SEARCH_GAP_X: f32 = 12.0;
const SEARCH_PITCH_Y: f32 = 76.0;

fn sidebar_rect(i: u32) -> Rect {
    Rect::new(
        SIDEBAR_X,
        SIDEBAR_Y0 + i as f32 * SIDEBAR_PITCH,
        SIDEBAR_W,
        SIDEBAR_H,
    )
}

fn page_content_count(model: &torbox_ui::TorBoxModel) -> usize {
    match model.page {
        torbox_ui::Page::Home => 0,
        torbox_ui::Page::TorBox => torbox_ui::action_labels(model).len().max(1),
        torbox_ui::Page::Settings => torbox_ui::settings_labels(model).len().max(1),
        torbox_ui::Page::Library => torbox_ui::library_row_count(model),
        torbox_ui::Page::Search => torbox_ui::SEARCH_TILES.len(),
        torbox_ui::Page::SearchResults => torbox_ui::search_results_row_count(model),
        torbox_ui::Page::Movies | torbox_ui::Page::Series => torbox_ui::catalog_row_count(model),
        torbox_ui::Page::Detail => torbox_ui::detail_labels(model).len().max(1),
    }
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

fn search_row_geom(row: usize) -> (f32, usize) {
    let count = match row {
        0 | 1 => 13,
        2 => 12,
        _ => 3,
    };
    let row_w = count as f32 * SEARCH_TILE_W + (count as f32 - 1.0) * SEARCH_GAP_X;
    (SEARCH_X + (CONTENT_W - row_w) * 0.5, count)
}

fn search_tile_rect(i: usize) -> Rect {
    let (row, col) = torbox_ui::search_tile_pos(i);
    let (x0, _) = search_row_geom(row);
    Rect::new(
        x0 + col as f32 * (SEARCH_TILE_W + SEARCH_GAP_X),
        SEARCH_Y0 + row as f32 * SEARCH_PITCH_Y,
        SEARCH_TILE_W,
        SEARCH_TILE_H,
    )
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
        format!("{:.1} GB", bytes as f64 / GB)
    } else if bytes as f64 >= MB {
        format!("{:.0} MB", bytes as f64 / MB)
    } else {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    }
}

/// Page header: large title at the content column, subtitle underneath, optional right meta.
fn page_header(p: Painter, title: &str, subtitle: &str, meta: &str) {
    look::text_vcenter(p, title, CONTENT_X, 156.0, 60, look::T5, 0, 1);
    look::text(p, subtitle, CONTENT_X, 194.0, 20, look::T4, 0, 0);
    if !meta.is_empty() {
        look::text_vcenter(p, meta, CONTENT_RIGHT, 156.0, 15, look::T4, 2, 1);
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
    lamplight: crate::lamplight::State,
    detail_entry: Option<(String, String)>,
    detail_from_search: Option<(String, String)>,
    search_return_index: Option<usize>,
    /// Top-bar section the TorBox page was opened from (3 = Library, 5 = Settings).
    torbox_return: usize,
    /// Last focused poster index in Movies / Series, restored when Back returns from a title.
    catalog_return: [u32; 2],
    /// One-shot focus element applied on the next reconcile (restores catalog position on Back).
    pending_focus: Cell<Option<u32>>,
    section: usize,
    /// Wall time of the latest Tick, for page transitions on every screen.
    now_ms: u32,
    /// The page drawn last frame and when it changed (0 = no transition on first paint).
    drawn_page: Option<torbox_ui::Page>,
    page_start_ms: u32,
}

impl NuvioScreen {
    pub fn new(entry: EntryId, shared: torbox_ui::Shared) -> Self {
        Self {
            entry,
            state: NuvioState::default(),
            shared,
            lamplight: crate::lamplight::State::default(),
            detail_entry: None,
            detail_from_search: None,
            search_return_index: None,
            torbox_return: 5,
            catalog_return: [0, 0],
            pending_focus: Cell::new(None),
            section: 0,
            now_ms: 0,
            drawn_page: None,
            page_start_ms: 0,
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
        if model.page == torbox_ui::Page::Home {
            HOME_ITEMS
        } else {
            page_content_count(&model).max(1)
        }
    }

    fn content_count(&self) -> usize {
        let model = self
            .shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        page_content_count(&model)
    }

    fn invalidate(&self, fx: &mut Effects<'_, NuvioHost>) {
        fx.invalidate(Provenance::Landing(fx.from()));
    }

    /// Lamplight Home events: navigation lives in the focused card row and the top bar; sky/art
    /// workers wake the screen through `StoreChanged`, and `Tick` owns the delayed backdrop change.
    fn step_lamplight(
        &mut self,
        ev: &ScreenEvent<NuvioHost>,
        fx: &mut Effects<'_, NuvioHost>,
    ) -> Handled {
        match ev {
            ScreenEvent::StoreChanged(_, _) => {
                self.invalidate(fx);
                Handled::Yes
            }
            ScreenEvent::Tick(t) => {
                if self.lamplight.tick(t.ms, &self.shared) {
                    self.invalidate(fx);
                }
                Handled::Yes
            }
            ScreenEvent::Input(event) => {
                let (key, edge, ms) = match &event.kind {
                    InputKind::Key { key, edge, .. } => (*key, *edge, event.at.ms),
                    _ => return Handled::No,
                };
                let pressed = matches!(edge, Edge::Down | Edge::Repeat);
                let mut redraw = false;
                match key {
                    Key::Up if pressed => {
                        if self.lamplight.bar_focus().is_none() {
                            if self.lamplight.row() > 0 {
                                if self.lamplight.move_row(-1, &self.shared, ms) {
                                    redraw = true;
                                }
                            } else {
                                self.lamplight.set_bar_focus(Some(0));
                                redraw = true;
                            }
                        }
                    }
                    Key::Down if pressed => {
                        if self.lamplight.bar_focus().is_some() {
                            self.lamplight.set_bar_focus(None);
                            redraw = true;
                        } else if self.lamplight.move_row(1, &self.shared, ms) {
                            redraw = true;
                        }
                    }
                    Key::Left if pressed => {
                        if self.lamplight.bar_focus().is_some() {
                            redraw = self.lamplight.move_bar(-1);
                        } else if self.lamplight.move_focus(-1, &self.shared, ms) {
                            redraw = true;
                        }
                    }
                    Key::Right if pressed => {
                        if self.lamplight.bar_focus().is_some() {
                            redraw = self.lamplight.move_bar(1);
                        } else if self.lamplight.move_focus(1, &self.shared, ms) {
                            redraw = true;
                        }
                    }
                    Key::Ok if edge == Edge::Down => {
                        if let Some(index) = self.lamplight.bar_focus() {
                            self.lamplight.set_bar_focus(None);
                            self.open_section(index);
                            redraw = true;
                        } else if let Some((kind, id)) = self.focused_identity() {
                            self.detail_entry = Some((kind.clone(), id.clone()));
                            self.detail_from_search = None;
                            self.section = 0;
                            torbox_ui::open_detail(&self.shared, &kind, &id);
                            redraw = true;
                        }
                    }
                    Key::Back if edge == Edge::Down => {
                        if self.lamplight.bar_focus().is_some() {
                            self.lamplight.set_bar_focus(None);
                            redraw = true;
                        } else if self.lamplight.row() > 0
                            && self.lamplight.move_row(
                                -(self.lamplight.row() as i32),
                                &self.shared,
                                ms,
                            )
                        {
                            redraw = true;
                        }
                    }
                    _ => {}
                }
                if redraw {
                    self.invalidate(fx);
                }
                Handled::Yes
            }
            ScreenEvent::Activate(_) => Handled::Yes,
            _ => Handled::No,
        }
    }

    /// Pointer hover/click routing into the shared focus model and existing actions.
    fn handle_pointer(&mut self, events: Vec<crate::pointer::PointerEvent>) -> bool {
        let mut redraw = false;
        for event in events {
            match event {
                crate::pointer::PointerEvent::Motion { x, y } => {
                    redraw = true;
                    if self.page() == torbox_ui::Page::Home {
                        self.lamplight.pointer_home(&self.shared, x, y);
                    } else if let Some(index) = crate::lamplight::pointer_bar_hit(x, y) {
                        self.lamplight.set_bar_focus(Some(index));
                    } else if self.lamplight.bar_focus().is_some() {
                        self.lamplight.set_bar_focus(None);
                    }
                }
                crate::pointer::PointerEvent::Click { x, y } => {
                    redraw = true;
                    if let Some(index) = crate::lamplight::pointer_bar_hit(x, y) {
                        self.lamplight.set_bar_focus(None);
                        self.open_section(index);
                        continue;
                    }
                    let page = self.page();
                    match page {
                        torbox_ui::Page::Home => {
                            if self.lamplight.pointer_home(&self.shared, x, y) {
                                if let Some((kind, id)) = self.focused_identity() {
                                    self.detail_entry = Some((kind.clone(), id.clone()));
                                    self.detail_from_search = None;
                                    self.section = 0;
                                    torbox_ui::open_detail(&self.shared, &kind, &id);
                                }
                            }
                        }
                        torbox_ui::Page::Movies | torbox_ui::Page::Series => {
                            let kind = if page == torbox_ui::Page::Series {
                                "series"
                            } else {
                                "movie"
                            };
                            if let Some(index) =
                                self.lamplight
                                    .pointer_catalog_item(&self.shared, kind, x, y)
                            {
                                let item = {
                                    let model =
                                        self.shared.lock().unwrap_or_else(|p| p.into_inner());
                                    model.catalog.items.get(index).cloned()
                                };
                                if let Some(item) = item {
                                    self.detail_entry = Some((item.kind.clone(), item.id.clone()));
                                    self.detail_from_search = None;
                                    self.section = if page == torbox_ui::Page::Series {
                                        2
                                    } else {
                                        1
                                    };
                                    torbox_ui::open_detail(&self.shared, &item.kind, &item.id);
                                }
                            }
                        }
                        torbox_ui::Page::Settings => {
                            if (416.0..=900.0).contains(&y) && (96.0..=1824.0).contains(&x) {
                                let index = ((y - 416.0) / 88.0).floor() as usize;
                                let len = {
                                    let model =
                                        self.shared.lock().unwrap_or_else(|p| p.into_inner());
                                    torbox_ui::settings_labels(&model).len()
                                };
                                if index < len {
                                    torbox_ui::on_action(&self.shared, index as u32);
                                }
                            }
                        }
                        torbox_ui::Page::TorBox => {
                            if (652.0..=1100.0).contains(&y) && (96.0..=816.0).contains(&x) {
                                let index = ((y - 652.0) / 88.0).floor() as usize;
                                let len = {
                                    let model =
                                        self.shared.lock().unwrap_or_else(|p| p.into_inner());
                                    torbox_ui::action_labels(&model).len()
                                };
                                if index < len {
                                    torbox_ui::on_action(&self.shared, index as u32);
                                }
                            }
                        }
                        torbox_ui::Page::Library
                            if (256.0..=900.0).contains(&y) && (96.0..=1824.0).contains(&x) =>
                        {
                            let slot = ((y - 256.0) / 92.0).floor() as usize;
                            let model = self.shared.lock().unwrap_or_else(|p| p.into_inner());
                            if model.status == torbox_ui::Status::SignedIn
                                && !model.library_view.items.is_empty()
                            {
                                let start = model
                                    .selected
                                    .unwrap_or(0)
                                    .min(model.library_view.items.len().saturating_sub(1) as u32)
                                    as usize;
                                let idx = start + slot;
                                if idx < model.library_view.items.len() && idx < start + 7 {
                                    drop(model);
                                    torbox_ui::on_action(&self.shared, idx as u32);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                crate::pointer::PointerEvent::Scroll { delta, x, y } => {
                    if self.page() == torbox_ui::Page::Home && x >= 96.0 && y >= 120.0 {
                        let now = self.now_ms;
                        let moved = if delta > 0.0 {
                            self.lamplight.move_row(1, &self.shared, now)
                        } else {
                            self.lamplight.move_row(-1, &self.shared, now)
                        };
                        redraw |= moved;
                    }
                }
            }
        }
        redraw
    }

    fn open_section(&mut self, index: usize) {
        self.section = index;
        self.detail_entry = None;
        self.detail_from_search = None;
        self.search_return_index = None;
        self.lamplight.set_search_result(None);
        match index {
            0 => torbox_ui::open_home(&self.shared),
            1 => torbox_ui::open_catalog(&self.shared, "movie"),
            2 => torbox_ui::open_catalog(&self.shared, "series"),
            3 => torbox_ui::open_library(&self.shared),
            4 => torbox_ui::open_search(&self.shared),
            5 => {
                self.torbox_return = 5;
                torbox_ui::open_settings(&self.shared);
            }
            _ => {}
        }
    }

    fn active_section(&self) -> usize {
        match self.page() {
            torbox_ui::Page::Home => 0,
            torbox_ui::Page::Movies => 1,
            torbox_ui::Page::Series => 2,
            torbox_ui::Page::Library => 3,
            torbox_ui::Page::Search | torbox_ui::Page::SearchResults => 4,
            torbox_ui::Page::Settings => 5,
            torbox_ui::Page::TorBox => self.torbox_return,
            torbox_ui::Page::Detail => self.section,
        }
    }

    /// The selected episode (id, "S1 E4" label) when the open title is a series.
    fn selected_episode(&self, meta: &nuvio_data::Meta) -> Option<(String, String)> {
        if meta.videos.is_empty() {
            return None;
        }
        let index = self
            .lamplight
            .detail_episode()
            .min(meta.videos.len().saturating_sub(1));
        let video = meta.videos.get(index)?;
        Some((
            video.id.clone(),
            format!(
                "S{} E{}",
                video.season.unwrap_or(1),
                video.episode.unwrap_or(0)
            ),
        ))
    }

    /// Start the debounced source preview for whichever episode is highlighted.
    fn preview_highlighted_episode(&self, meta: &nuvio_data::Meta) {
        if let Some((video_id, label)) = self.selected_episode(meta) {
            torbox_ui::preview_episode(&self.shared, &video_id, &label);
        }
    }

    /// Detail sheet focus: Play first, Right/Down into sources, series episodes on Down.
    fn step_detail_key(
        &mut self,
        key: Key,
        edge: Edge,
        pressed: bool,
        fx: &mut Effects<'_, NuvioHost>,
    ) -> Option<Handled> {
        let (kind, id, meta, videos_len, streams_len, stream_loading, stream_error) = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let meta = model.detail.meta.clone();
            let videos_len = meta.as_ref().map(|m| m.videos.len()).unwrap_or(0);
            (
                model.detail.kind.clone(),
                meta.as_ref().map(|m| m.id.clone()).unwrap_or_default(),
                meta,
                videos_len,
                model.detail.streams.len(),
                model.detail.stream_loading,
                model.detail.stream_error.clone(),
            )
        };
        meta.as_ref()?;
        let first_regular = meta
            .as_ref()
            .and_then(|m| {
                m.videos.iter().position(|video| {
                    video.season.unwrap_or(0) >= 1 && video.episode.unwrap_or(0) >= 1
                })
            })
            .unwrap_or(0);
        self.lamplight.ensure_detail(&kind, &id, first_regular);
        let is_series = kind == "series" || meta.as_ref().is_some_and(|m| m.kind == "series");
        let zone = self.lamplight.detail_zone();
        match zone {
            crate::lamplight::DetailZone::Play => match key {
                Key::Up if pressed => {
                    let active = self.active_section();
                    self.lamplight.set_bar_focus(Some(active));
                    self.invalidate(fx);
                    Some(Handled::Yes)
                }
                Key::Right if pressed => {
                    self.lamplight
                        .set_detail_zone(crate::lamplight::DetailZone::Sources);
                    self.invalidate(fx);
                    Some(Handled::Yes)
                }
                Key::Down if pressed => {
                    let next = if is_series && videos_len > 0 {
                        crate::lamplight::DetailZone::Episodes
                    } else {
                        crate::lamplight::DetailZone::Sources
                    };
                    self.lamplight.set_detail_zone(next);
                    self.invalidate(fx);
                    Some(Handled::Yes)
                }
                Key::Ok if edge == Edge::Down => {
                    if is_series {
                        if let Some((video_id, label)) =
                            meta.as_ref().and_then(|m| self.selected_episode(m))
                        {
                            let current = {
                                let model = self
                                    .shared
                                    .lock()
                                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                                model.detail.stream_video_id.clone()
                            };
                            if current.as_deref() != Some(video_id.as_str()) {
                                // Sources on screen belong to another episode: load this one first.
                                torbox_ui::lookup_episode(&self.shared, &video_id, &label);
                                self.lamplight.set_detail_source(0);
                                self.invalidate(fx);
                                return Some(Handled::Yes);
                            }
                        }
                    }
                    if streams_len > 0 {
                        let index = self.lamplight.detail_source().min(streams_len - 1);
                        torbox_ui::play_stream(&self.shared, index);
                    } else if stream_loading {
                        // Pressed while sources load: start as soon as they land.
                        torbox_ui::queue_play(&self.shared);
                    } else if stream_error
                        .as_deref()
                        .is_some_and(|err| err.contains("No stream addon"))
                    {
                        self.open_section(5);
                    } else {
                        torbox_ui::start_stream_lookup(&self.shared);
                        torbox_ui::queue_play(&self.shared);
                    }
                    self.invalidate(fx);
                    Some(Handled::Yes)
                }
                _ => None,
            },
            crate::lamplight::DetailZone::Sources => match key {
                Key::Left if pressed => {
                    self.lamplight
                        .set_detail_zone(crate::lamplight::DetailZone::Play);
                    self.invalidate(fx);
                    Some(Handled::Yes)
                }
                Key::Up if pressed => {
                    let current = self.lamplight.detail_source();
                    if current > 0 {
                        self.lamplight.set_detail_source(current - 1);
                    } else {
                        self.lamplight
                            .set_detail_zone(crate::lamplight::DetailZone::Play);
                    }
                    self.invalidate(fx);
                    Some(Handled::Yes)
                }
                Key::Down if pressed => {
                    let current = self.lamplight.detail_source();
                    if current + 1 < streams_len {
                        self.lamplight.set_detail_source(current + 1);
                        self.invalidate(fx);
                    }
                    Some(Handled::Yes)
                }
                Key::Ok if edge == Edge::Down => {
                    if streams_len > 0 {
                        let index = self.lamplight.detail_source().min(streams_len - 1);
                        torbox_ui::play_stream(&self.shared, index);
                        self.invalidate(fx);
                    }
                    Some(Handled::Yes)
                }
                Key::Back if edge == Edge::Down => {
                    self.lamplight
                        .set_detail_zone(crate::lamplight::DetailZone::Play);
                    self.invalidate(fx);
                    Some(Handled::Yes)
                }
                _ => Some(Handled::Yes),
            },
            crate::lamplight::DetailZone::Episodes => match key {
                Key::Left if pressed => {
                    let current = self.lamplight.detail_episode();
                    if current > 0 {
                        self.lamplight.set_detail_episode(current - 1);
                        if let Some(meta) = meta.as_ref() {
                            self.preview_highlighted_episode(meta);
                        }
                        self.invalidate(fx);
                    }
                    Some(Handled::Yes)
                }
                Key::Right if pressed => {
                    let current = self.lamplight.detail_episode();
                    if current + 1 < videos_len {
                        self.lamplight.set_detail_episode(current + 1);
                        if let Some(meta) = meta.as_ref() {
                            self.preview_highlighted_episode(meta);
                        }
                        self.invalidate(fx);
                    }
                    Some(Handled::Yes)
                }
                Key::Up if pressed => {
                    self.lamplight
                        .set_detail_zone(crate::lamplight::DetailZone::Play);
                    self.invalidate(fx);
                    Some(Handled::Yes)
                }
                Key::Down if pressed => {
                    let next = if streams_len > 0 || stream_loading {
                        crate::lamplight::DetailZone::Sources
                    } else {
                        crate::lamplight::DetailZone::Play
                    };
                    self.lamplight.set_detail_zone(next);
                    self.invalidate(fx);
                    Some(Handled::Yes)
                }
                Key::Ok if edge == Edge::Down => {
                    let video = {
                        let model = self
                            .shared
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        model.detail.meta.as_ref().and_then(|m| {
                            m.videos
                                .get(
                                    self.lamplight
                                        .detail_episode()
                                        .min(m.videos.len().saturating_sub(1)),
                                )
                                .cloned()
                        })
                    };
                    if let Some(video) = video {
                        let label = format!(
                            "S{} E{}",
                            video.season.unwrap_or(1),
                            video.episode.unwrap_or(0)
                        );
                        torbox_ui::lookup_episode(&self.shared, &video.id, &label);
                        self.lamplight.set_detail_source(0);
                        self.lamplight
                            .set_detail_zone(crate::lamplight::DetailZone::Play);
                        self.invalidate(fx);
                    }
                    Some(Handled::Yes)
                }
                Key::Back if edge == Edge::Down => {
                    self.lamplight
                        .set_detail_zone(crate::lamplight::DetailZone::Play);
                    self.invalidate(fx);
                    Some(Handled::Yes)
                }
                _ => Some(Handled::Yes),
            },
        }
    }

    fn at_top_content(&self, cx: &Cx<'_, NuvioHost>) -> bool {
        let elem = cx.focus.current.map(|k| k.elem).unwrap_or(0);
        match self.page() {
            torbox_ui::Page::Search => elem < 10,
            torbox_ui::Page::Movies | torbox_ui::Page::Series => elem < 7,
            _ => elem == 0 || self.content_count() == 0,
        }
    }

    fn focused_identity(&self) -> Option<(String, String)> {
        let model = self
            .shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let items: &[MetaPreview] = match self.lamplight.row() {
            0 => &model.home.items,
            1 if !model.home.series.is_empty() => &model.home.series,
            _ => &model.history_items,
        };
        let item = items.get(self.lamplight.focus())?;
        Some((item.kind.clone(), item.id.clone()))
    }
}

use nuvio_data::MetaPreview;

impl Machine<NuvioHost> for NuvioScreen {
    type Ev = ScreenEvent<NuvioHost>;

    fn step(
        &mut self,
        ev: &Self::Ev,
        cx: &Cx<'_, NuvioHost>,
        fx: &mut Effects<'_, NuvioHost>,
    ) -> Handled {
        let pointer_events = crate::pointer::take_events();
        if !pointer_events.is_empty() && self.handle_pointer(pointer_events) {
            self.invalidate(fx);
        }
        if let ScreenEvent::Tick(t) = ev {
            self.now_ms = t.ms;
        }
        if let ScreenEvent::Input(event) = ev {
            if let InputKind::Key { edge, .. } = &event.kind {
                if matches!(edge, Edge::Down | Edge::Repeat) {
                    self.lamplight.skip_splash(event.at.ms);
                }
            }
        }
        if self.page() == torbox_ui::Page::Home {
            return self.step_lamplight(ev, fx);
        }
        match ev {
            ScreenEvent::Tick(_) => {
                // Keep ticking while a page transition is running (and one settling frame).
                let same = self.drawn_page == Some(self.page());
                if !same || self.now_ms.wrapping_sub(self.page_start_ms) < 240 {
                    self.invalidate(fx);
                    Handled::Yes
                } else {
                    Handled::No
                }
            }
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
            ScreenEvent::Input(event) => {
                let (key, edge) = match &event.kind {
                    InputKind::Key { key, edge, .. } => (*key, *edge),
                    _ => return Handled::No,
                };
                let pressed = matches!(edge, Edge::Down | Edge::Repeat);
                if let Some(index) = self.lamplight.bar_focus() {
                    let mut redraw = false;
                    match key {
                        Key::Left if pressed => redraw = self.lamplight.move_bar(-1),
                        Key::Right if pressed => redraw = self.lamplight.move_bar(1),
                        Key::Down if edge == Edge::Down => {
                            self.lamplight.set_bar_focus(None);
                            redraw = true;
                        }
                        Key::Ok if edge == Edge::Down => {
                            self.lamplight.set_bar_focus(None);
                            self.open_section(index);
                            redraw = true;
                        }
                        Key::Back if edge == Edge::Down => {
                            self.lamplight.set_bar_focus(None);
                            redraw = true;
                        }
                        _ => {}
                    }
                    if redraw {
                        self.invalidate(fx);
                    }
                    return Handled::Yes;
                }
                if self.page() == torbox_ui::Page::Detail && self.lamplight.bar_focus().is_none() {
                    if let Some(handled) = self.step_detail_key(key, edge, pressed, fx) {
                        return handled;
                    }
                }
                if self.page() == torbox_ui::Page::Search {
                    let (results, text_mode) = {
                        let model = self
                            .shared
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        (model.search_results.clone(), model.search_text_mode)
                    };
                    if let Some(selected) = self.lamplight.search_result() {
                        if results.is_empty() || selected >= results.len() {
                            self.lamplight.set_search_result(None);
                            self.invalidate(fx);
                            return Handled::Yes;
                        }
                        match key {
                            Key::Left if pressed => {
                                let next = selected.saturating_sub(1);
                                self.lamplight.set_search_result(Some(next));
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                            Key::Right if pressed => {
                                let next = (selected + 1).min(results.len() - 1);
                                self.lamplight.set_search_result(Some(next));
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                            Key::Ok if edge == Edge::Down => {
                                let item = &results[selected];
                                let kind = item.kind.clone();
                                let id = item.id.clone();
                                self.detail_from_search = Some((kind.clone(), id.clone()));
                                self.detail_entry = None;
                                self.search_return_index = Some(selected);
                                self.section = 4;
                                self.lamplight.set_search_result(None);
                                torbox_ui::open_detail(&self.shared, &kind, &id);
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                            Key::Down if pressed => {
                                self.lamplight.set_search_result(None);
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                            Key::Up if pressed => {
                                self.lamplight.set_search_result(None);
                                self.lamplight.set_bar_focus(Some(4));
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                            Key::Back if edge == Edge::Down => {
                                self.lamplight.set_search_result(None);
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                            _ => return Handled::Yes,
                        }
                    } else if !results.is_empty() {
                        if text_mode
                            && matches!(key, Key::Up | Key::Down | Key::Left | Key::Right)
                            && pressed
                        {
                            torbox_ui::clear_text_mode(&self.shared);
                            self.lamplight.set_search_result(Some(0));
                            self.invalidate(fx);
                            return Handled::Yes;
                        }
                        if text_mode && key == Key::Ok && edge == Edge::Down {
                            let item = &results[0];
                            let kind = item.kind.clone();
                            let id = item.id.clone();
                            self.detail_from_search = Some((kind.clone(), id.clone()));
                            self.detail_entry = None;
                            self.search_return_index = Some(0);
                            self.section = 4;
                            torbox_ui::open_detail(&self.shared, &kind, &id);
                            self.invalidate(fx);
                            return Handled::Yes;
                        }
                        if key == Key::Back && edge == Edge::Down {
                            // Leaving Search with nothing selected returns Home (keeps the
                            // query/results if the user comes back through Search later).
                            torbox_ui::clear_text_mode(&self.shared);
                            torbox_ui::open_home(&self.shared);
                            self.section = 0;
                            self.state.selected = None;
                            self.invalidate(fx);
                            return Handled::Yes;
                        }
                        if !text_mode && key == Key::Up && edge == Edge::Down {
                            // handled below by the shared Up branch (keeps the last result)
                        }
                        if !text_mode
                            && cfg!(feature = "wayland")
                            && torbox_ui::osk_available()
                            && key == Key::Down
                            && edge == Edge::Down
                        {
                            self.lamplight.set_search_result(Some(0));
                            self.invalidate(fx);
                            return Handled::Yes;
                        }
                        if key == Key::Up && edge == Edge::Down {
                            let elem = cx.focus.current.map(|k| k.elem).unwrap_or(0) as usize;
                            let (row, _) = torbox_ui::search_tile_pos(
                                elem.min(torbox_ui::SEARCH_TILES.len() - 1),
                            );
                            if row == 0 {
                                let kept = self.lamplight.search_kept().unwrap_or(0);
                                self.lamplight.set_search_result(Some(kept));
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                        }
                    }
                }
                if key == Key::Up && edge == Edge::Down && self.at_top_content(cx) {
                    let active = self.active_section();
                    self.lamplight.set_bar_focus(Some(active));
                    self.invalidate(fx);
                    return Handled::Yes;
                }
                if key == Key::Ok && edge == Edge::Down {
                    if let Some(focus) = cx.focus.current {
                        self.state.keys += 1;
                        self.state.selected = Some(focus.elem);
                        self.detail_from_search = None;
                        self.detail_entry = None;
                        let before = self.page();
                        match before {
                            torbox_ui::Page::Movies => self.catalog_return[0] = focus.elem,
                            torbox_ui::Page::Series => self.catalog_return[1] = focus.elem,
                            _ => {}
                        }
                        torbox_ui::on_action(&self.shared, focus.elem);
                        let after = self.page();
                        match after {
                            torbox_ui::Page::Detail => {
                                self.section = match before {
                                    torbox_ui::Page::Movies => 1,
                                    torbox_ui::Page::Series => 2,
                                    torbox_ui::Page::Search => 4,
                                    _ => self.section,
                                };
                            }
                            torbox_ui::Page::TorBox => {
                                if before == torbox_ui::Page::Library {
                                    self.torbox_return = 3;
                                    self.section = 3;
                                } else if before == torbox_ui::Page::Settings {
                                    self.torbox_return = 5;
                                }
                            }
                            _ => {}
                        }
                        self.invalidate(fx);
                        Handled::Yes
                    } else {
                        Handled::No
                    }
                } else if key == Key::Back && edge == Edge::Down {
                    let from_search =
                        self.page() == torbox_ui::Page::Detail && self.detail_from_search.is_some();
                    let from_home =
                        self.page() == torbox_ui::Page::Detail && self.detail_entry.is_some();
                    if from_search {
                        torbox_ui::resume_search(&self.shared);
                        self.detail_from_search = None;
                        self.section = 4;
                        let index = self.search_return_index.take();
                        self.lamplight.set_search_result(index);
                        self.state.selected = None;
                        self.invalidate(fx);
                        Handled::Yes
                    } else if from_home {
                        torbox_ui::open_home(&self.shared);
                        self.detail_entry = None;
                        self.section = 0;
                        self.state.selected = None;
                        self.invalidate(fx);
                        Handled::Yes
                    } else if self.page() == torbox_ui::Page::Library {
                        torbox_ui::open_home(&self.shared);
                        self.section = 0;
                        self.state.selected = None;
                        self.invalidate(fx);
                        Handled::Yes
                    } else if self.page() == torbox_ui::Page::TorBox {
                        if self.torbox_return == 3 {
                            torbox_ui::open_library(&self.shared);
                            self.section = 3;
                        } else {
                            torbox_ui::open_settings(&self.shared);
                            self.section = 5;
                        }
                        self.state.selected = None;
                        self.invalidate(fx);
                        Handled::Yes
                    } else if torbox_ui::back(&self.shared) {
                        self.section = self.active_section();
                        if self.section == 1 || self.section == 2 {
                            self.pending_focus
                                .set(Some(self.catalog_return[self.section - 1]));
                        }
                        self.state.selected = None;
                        self.invalidate(fx);
                        Handled::Yes
                    } else {
                        Handled::No
                    }
                } else {
                    // Every key press invalidates, even when the engine (not `step`) consumes it:
                    // directional focus moves must repaint on the same turn or the UI feels laggy.
                    self.invalidate(fx);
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
            seat: Seat::First,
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
        if self.page() == torbox_ui::Page::Home {
            return match dir {
                Dir::Left if i == 1 => Step::Move(FocusKey {
                    entry: key.entry,
                    elem: 0,
                }),
                Dir::Left if i <= 1 => Step::Move(FocusKey {
                    entry: key.entry,
                    elem: 2,
                }),
                Dir::Right if i == 0 => Step::Move(FocusKey {
                    entry: key.entry,
                    elem: 1,
                }),
                Dir::Right if i >= 2 => Step::Move(FocusKey {
                    entry: key.entry,
                    elem: 0,
                }),
                Dir::Up if i >= 3 => Step::Move(FocusKey {
                    entry: key.entry,
                    elem: key.elem - 1,
                }),
                Dir::Down if i <= 1 => {
                    if rows > 2 {
                        Step::Move(FocusKey {
                            entry: key.entry,
                            elem: 2,
                        })
                    } else {
                        Step::Edge
                    }
                }
                Dir::Down if i + 1 < rows => Step::Move(FocusKey {
                    entry: key.entry,
                    elem: key.elem + 1,
                }),
                _ => Step::Edge,
            };
        }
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
                Dir::Down => torbox_ui::search_tile_index(row + 1, col).or_else(|| {
                    if row == 3 && col == 9 {
                        Some(torbox_ui::SEARCH_TILES.len() - 1)
                    } else {
                        None
                    }
                }),
            };
            return match target {
                Some(elem) => Step::Move(FocusKey {
                    entry: key.entry,
                    elem: elem as u32,
                }),
                None => Step::Edge,
            };
        }
        if matches!(
            self.page(),
            torbox_ui::Page::Movies | torbox_ui::Page::Series
        ) {
            const COLS: usize = 7;
            let rows = self.row_count();
            return match dir {
                Dir::Left if i > 0 => Step::Move(FocusKey {
                    entry: key.entry,
                    elem: key.elem - 1,
                }),
                Dir::Right if i + 1 < rows => Step::Move(FocusKey {
                    entry: key.entry,
                    elem: key.elem + 1,
                }),
                Dir::Up if i >= COLS => Step::Move(FocusKey {
                    entry: key.entry,
                    elem: key.elem - COLS as u32,
                }),
                Dir::Down if i + COLS < rows => Step::Move(FocusKey {
                    entry: key.entry,
                    elem: key.elem + COLS as u32,
                }),
                _ => Step::Edge,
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
            if model.page == torbox_ui::Page::Home {
                match *key {
                    0 => Rect::new(CONTENT_X, 902.0, 196.0, 62.0),
                    1 => Rect::new(554.0, 902.0, 204.0, 62.0),
                    k => sidebar_rect(k - 2),
                }
            } else {
                match model.page {
                    torbox_ui::Page::TorBox
                    | torbox_ui::Page::Detail
                    | torbox_ui::Page::Settings => action_rect(*key),
                    torbox_ui::Page::Movies
                    | torbox_ui::Page::Series
                    | torbox_ui::Page::SearchResults => catalog_rect(*key),
                    torbox_ui::Page::Library => library_rect(*key as usize),
                    torbox_ui::Page::Search => search_tile_rect(*key as usize),
                    torbox_ui::Page::Home => unreachable!(),
                }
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
        let max = self.row_count().saturating_sub(1) as u32;
        if let Some(elem) = self.pending_focus.take() {
            return FocusKey {
                entry: want.entry,
                elem: elem.min(max),
            };
        }
        FocusKey {
            entry: want.entry,
            elem: want.elem.min(max),
        }
    }

    fn seat(&self, _g: GroupId, _from: Placed, _cx: &Cx<'_, NuvioHost>) -> FocusKey<u32> {
        let max = self.row_count().saturating_sub(1) as u32;
        let elem = match self.page() {
            torbox_ui::Page::Movies => self.catalog_return[0].min(max),
            torbox_ui::Page::Series => self.catalog_return[1].min(max),
            _ => 0,
        };
        FocusKey {
            entry: self.entry,
            elem,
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

    fn render(&self) -> RenderStrategy {
        RenderStrategy::Page
    }

    fn draw(&mut self, f: &mut DrawFrame<'_, '_, NuvioHost>) {
        let cursor_p = f.painter;
        let page = self.page();
        if self.drawn_page != Some(page) {
            let first = self.drawn_page.is_none();
            self.drawn_page = Some(page);
            self.page_start_ms = if first {
                self.now_ms.wrapping_sub(1000)
            } else {
                self.now_ms
            };
        }
        let elapsed = self.now_ms.wrapping_sub(self.page_start_ms);
        let p = if elapsed < crate::motion::PAGE_MS {
            let t = crate::motion::progress(elapsed, crate::motion::PAGE_MS);
            let rise = crate::motion::RISE * 0.4 * (1.0 - t);
            f.painter.alpha(0.12 + 0.88 * t).translate(0.0, rise)
        } else {
            f.painter
        };
        if page == torbox_ui::Page::Home {
            crate::lamplight::draw(p, &self.shared, &mut self.lamplight, self.now_ms);
            crate::pointer::draw_cursor(f.painter);
            return;
        }
        let focus = f.cx.focus.current.map(|k| k.elem);

        // Temporary shared Lamplight shell over the old page content: valley + top bar, no
        // sidebar. The old Cabin rows stay until each screen gets its Lamplight rebuild.
        let shell_focus = self.lamplight.bar_focus();
        crate::lamplight::prepare_accent(&self.shared, page, focus, &self.lamplight);
        crate::lamplight::draw_shell(p, self.active_section(), shell_focus);
        let content_focus = if shell_focus.is_some() { None } else { focus };

        match page {
            torbox_ui::Page::Home => self.draw_home(p, content_focus),
            torbox_ui::Page::Movies | torbox_ui::Page::Series => {
                let kind = if page == torbox_ui::Page::Series {
                    "series"
                } else {
                    "movie"
                };
                crate::lamplight::draw_catalog(
                    p,
                    &self.shared,
                    &mut self.lamplight,
                    content_focus,
                    kind,
                );
            }
            torbox_ui::Page::Detail => {
                let active = self.active_section();
                crate::lamplight::draw_detail(
                    p,
                    &self.shared,
                    &mut self.lamplight,
                    active,
                    shell_focus,
                )
            }
            torbox_ui::Page::Library => {
                crate::lamplight::draw_library(p, &self.shared, content_focus)
            }
            torbox_ui::Page::Search => crate::lamplight::draw_search(
                p,
                &self.shared,
                &mut self.lamplight,
                content_focus,
                cfg!(feature = "wayland") && torbox_ui::osk_available(),
            ),
            torbox_ui::Page::SearchResults => crate::lamplight::draw_search(
                p,
                &self.shared,
                &mut self.lamplight,
                content_focus,
                cfg!(feature = "wayland") && torbox_ui::osk_available(),
            ),
            torbox_ui::Page::Settings => {
                crate::lamplight::draw_settings(p, &self.shared, content_focus)
            }
            torbox_ui::Page::TorBox => {
                crate::lamplight::draw_torbox(p, &self.shared, content_focus)
            }
        }
        crate::pointer::draw_cursor(cursor_p);
    }
}

impl NuvioScreen {
    #[allow(dead_code)]
    fn draw_home(&self, p: Painter, focus: Option<u32>) {
        look::draw_hero(p);

        let (loading, error, featured, next_items) = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let featured = model.home.items.first().cloned();
            let next_items = model
                .home
                .items
                .iter()
                .skip(1)
                .take(3)
                .map(|item| {
                    let mut facts = Vec::new();
                    if let Some(year) = item
                        .release_info
                        .as_deref()
                        .or(item.released.as_deref())
                        .filter(|v| !v.is_empty())
                    {
                        let year = if year.len() > 10 { &year[..10] } else { year };
                        facts.push(year.to_owned());
                    }
                    let kind = if item.kind == "series" {
                        "Series"
                    } else {
                        "Movie"
                    };
                    facts.push(kind.to_owned());
                    if let Some(rating) = item.imdb_rating.as_deref().filter(|v| !v.is_empty()) {
                        facts.push(format!("IMDb {rating}"));
                    }
                    (truncate(&item.name, 34), facts.join("  ·  "))
                })
                .collect::<Vec<_>>();
            (
                model.home.loading,
                model.home.error.clone(),
                featured,
                next_items,
            )
        };

        look::tracked(
            p,
            "FEATURED TONIGHT",
            CONTENT_X,
            684.0,
            15,
            look::T4,
            0,
            1,
            2.0,
        );
        if loading && featured.is_none() {
            look::text(p, "Loading catalog…", CONTENT_X, 700.0, 56, look::T5, 0, 1);
        } else if let Some(error) = error.filter(|_| featured.is_none()) {
            for (i, line) in wrap(&error, 70).into_iter().take(2).enumerate() {
                look::text(
                    p,
                    &line,
                    CONTENT_X,
                    700.0 + i as f32 * 42.0,
                    36,
                    [1.0, 0.46, 0.46, 1.0],
                    0,
                    0,
                );
            }
        } else if let Some(item) = featured {
            look::text(
                p,
                &truncate(&item.name, 30),
                CONTENT_X,
                700.0,
                68,
                look::T5,
                0,
                1,
            );
            let description = item.description.clone().unwrap_or_default();
            if description.is_empty() {
                look::text(
                    p,
                    "Browse Movies, Series or Search across Cinemeta.",
                    CONTENT_X,
                    792.0,
                    24,
                    look::T4,
                    0,
                    0,
                );
            } else {
                for (i, line) in wrap(&description, 70).into_iter().take(2).enumerate() {
                    look::text(
                        p,
                        &line,
                        CONTENT_X,
                        792.0 + i as f32 * 32.0,
                        24,
                        look::T4,
                        0,
                        0,
                    );
                }
            }
            let mut facts = Vec::new();
            if let Some(year) = item
                .release_info
                .as_deref()
                .or(item.released.as_deref())
                .filter(|v| !v.is_empty())
            {
                let year = if year.len() > 10 { &year[..10] } else { year };
                facts.push(year.to_owned());
            }
            if let Some(rating) = item.imdb_rating.as_deref().filter(|v| !v.is_empty()) {
                facts.push(format!("IMDb {rating}"));
            }
            if !item.genres.is_empty() {
                facts.push(item.genres.join(", "));
            }
            let kind = if item.kind == "series" {
                "SERIES"
            } else {
                "MOVIE"
            };
            facts.push(kind.to_owned());
            look::text(
                p,
                &truncate(&facts.join("  ·  "), 84),
                CONTENT_X,
                864.0,
                18,
                look::T4,
                0,
                0,
            );
        } else {
            look::text(
                p,
                "Nothing loaded yet",
                CONTENT_X,
                700.0,
                56,
                look::T5,
                0,
                1,
            );
        }

        let play_rect = Rect::new(CONTENT_X, 902.0, 196.0, 62.0);
        let details_rect = Rect::new(554.0, 902.0, 204.0, 62.0);
        let play_focus = focus == Some(0);
        let details_focus = focus == Some(1);
        draw_pill(p, play_rect, play_focus);
        let tri_w = 20.0f32;
        let play_w = look::text_width("PLAY", 27, 1);
        let gap = 12.0f32;
        let total = tri_w + gap + play_w + 9.0;
        let gx = play_rect.x + (play_rect.w - total) * 0.5;
        look::icon(p, gx, play_rect.y + 21.0, &look::ICON_PLAY, look::T0, 2.0);
        look::tracked_vcenter(
            p,
            "PLAY",
            gx + tri_w + gap,
            play_rect.y + 31.0,
            27,
            look::T0,
            0,
            1,
            3.0,
        );
        draw_pill(p, details_rect, details_focus);
        look::tracked_vcenter(
            p,
            "DETAILS",
            details_rect.x + details_rect.w * 0.5,
            details_rect.y + 31.0,
            27,
            if details_focus { look::T0 } else { look::T5 },
            1,
            1,
            3.0,
        );

        // Up Next: catalog titles, never raw library file names.
        let ux = 1264.0;
        let ur = CONTENT_RIGHT;
        look::tracked(p, "UP NEXT", ux + 24.0, 690.0, 15, look::T4, 0, 1, 2.0);
        let mut qy = 722.0f32;
        if next_items.is_empty() {
            let r = Rect::new(ux, qy, ur - ux, 78.0);
            look::surface(p, r, 18.0, look::with_a(look::T1, 0.72));
            look::outline(p, r, 18.0, 2.0, look::with_a(look::T5, 0.08));
            look::text_vcenter(
                p,
                "Popular titles appear here",
                ux + 24.0,
                qy + 39.0,
                26,
                look::T4,
                0,
                0,
            );
        }
        for (title, sub) in &next_items {
            let r = Rect::new(ux, qy, ur - ux, 78.0);
            look::card(p, r, 18.0, false, false);
            look::text_vcenter(p, title, ux + 24.0, qy + 28.0, 30, look::T5, 0, 1);
            look::text_vcenter(p, sub, ux + 24.0, qy + 56.0, 15, look::T4, 0, 0);
            qy += 88.0;
        }
    }

    #[allow(dead_code)]
    fn draw_catalog(&self, p: Painter, focus: Option<u32>, page: torbox_ui::Page) {
        let heading = if page == torbox_ui::Page::Series {
            "Series"
        } else {
            "Movies"
        };
        page_header(p, heading, "Popular · Cinemeta", "");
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
            look::text_vcenter(
                p,
                "Loading catalog…",
                CONTENT_X,
                CATALOG_Y0 + 30.0,
                32,
                look::T4,
                0,
                0,
            );
            return;
        }
        if let Some(error) = error {
            for (i, line) in wrap(&error, 72).into_iter().take(2).enumerate() {
                look::text(
                    p,
                    &line,
                    CONTENT_X,
                    CATALOG_Y0 + 10.0 + i as f32 * 38.0,
                    30,
                    [1.0, 0.46, 0.46, 1.0],
                    0,
                    0,
                );
            }
            return;
        }
        if items.is_empty() {
            look::text_vcenter(
                p,
                "This catalog returned no titles.",
                CONTENT_X,
                CATALOG_Y0 + 30.0,
                32,
                look::T4,
                0,
                0,
            );
            return;
        }
        for (i, (name, year, rating)) in items.iter().enumerate() {
            let r = catalog_rect(i as u32);
            let focused = focus == Some(i as u32);
            look::card(p, r, if focused { 18.0 } else { 16.0 }, focused, true);
            let (title_col, sub_col) = if focused {
                (look::T0, look::T0)
            } else {
                (look::T5, look::T4)
            };
            look::text_vcenter(
                p,
                &truncate(name, 52),
                r.x + 28.0,
                r.y + 34.0,
                32,
                title_col,
                0,
                1,
            );
            let mut facts = Vec::new();
            if let Some(year) = year.as_deref() {
                let year = if year.len() > 10 { &year[..10] } else { year };
                if !year.is_empty() {
                    facts.push(year.to_owned());
                }
            }
            if let Some(note) = rating.as_deref().filter(|v| !v.is_empty()) {
                facts.push(format!("IMDb {note}"));
            }
            look::text_vcenter(
                p,
                &facts.join("  ·  "),
                r.x + 28.0,
                r.y + 66.0,
                16,
                sub_col,
                0,
                0,
            );
        }
    }

    #[allow(dead_code)]
    fn draw_detail(&self, p: Painter, focus: Option<u32>) {
        let (
            loading,
            error,
            meta,
            stream_loading,
            stream_error,
            stream_count,
            stream_title,
            play_note,
            play_error,
            labels,
        ) = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                model.detail.loading,
                model.detail.error.clone(),
                model.detail.meta.clone(),
                model.detail.stream_loading,
                model.detail.stream_error.clone(),
                model.detail.streams.len(),
                model.detail.stream_title.clone(),
                model.stream_note.clone(),
                model.stream_error.clone(),
                torbox_ui::detail_labels(&model),
            )
        };
        if loading {
            page_header(p, "Loading title…", "", "");
            return;
        }
        if let Some(error) = error {
            page_header(p, "Title", "", "");
            for (i, line) in wrap(&error, 70).into_iter().take(3).enumerate() {
                look::text(
                    p,
                    &line,
                    CONTENT_X,
                    200.0 + i as f32 * 38.0,
                    30,
                    [1.0, 0.46, 0.46, 1.0],
                    0,
                    0,
                );
            }
            self.draw_actions(p, &labels, focus);
            return;
        }
        let Some(meta) = meta else {
            page_header(p, "No details available", "", "");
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
        page_header(
            p,
            &truncate(&meta.name, 40),
            &truncate(&facts.join("  ·  "), 90),
            "",
        );
        let mut y = 206.0f32;
        if let Some(description) = meta.description.as_deref().filter(|v| !v.is_empty()) {
            for line in wrap(description, 88).into_iter().take(2) {
                look::text(p, &line, CONTENT_X, y, 26, look::T4, 0, 0);
                y += 34.0;
            }
            y += 8.0;
        }
        if stream_loading {
            look::text(p, "Finding streams…", CONTENT_X, y, 26, look::FIRE, 0, 0);
            y += 34.0;
        } else if let Some(error) = stream_error.as_deref().filter(|v| !v.is_empty()) {
            for line in wrap(error, 88).into_iter().take(2) {
                look::text(p, &line, CONTENT_X, y, 26, [1.0, 0.46, 0.46, 1.0], 0, 0);
                y += 32.0;
            }
        } else if stream_count > 0 {
            let label = match stream_title.as_deref().filter(|v| !v.is_empty()) {
                Some(title) => format!("{stream_count} sources ready · {title}"),
                None => format!("{stream_count} sources ready"),
            };
            look::text(p, &label, CONTENT_X, y, 26, look::FIRE, 0, 0);
            y += 34.0;
        }
        if let Some(note) = play_note.as_deref().filter(|v| !v.is_empty()) {
            look::text(p, &truncate(note, 88), CONTENT_X, y, 24, look::T4, 0, 0);
            y += 30.0;
        }
        if let Some(error) = play_error.as_deref().filter(|v| !v.is_empty()) {
            for line in wrap(error, 88).into_iter().take(2) {
                look::text(p, &line, CONTENT_X, y, 24, [1.0, 0.46, 0.46, 1.0], 0, 0);
                y += 28.0;
            }
        }
        let _ = y;
        self.draw_actions(p, &labels, focus);
    }

    fn draw_actions<S: AsRef<str>>(&self, p: Painter, labels: &[S], focus: Option<u32>) {
        for (i, label) in labels.iter().enumerate() {
            let r = action_rect(i as u32);
            let focused = focus == Some(i as u32);
            look::card(p, r, 18.0, focused, true);
            let label = label.as_ref();
            let size = if label.chars().count() > 48 { 24 } else { 30 };
            look::text_vcenter(
                p,
                label,
                r.x + 40.0,
                r.y + r.h * 0.5,
                size,
                if focused { look::T0 } else { look::T5 },
                0,
                1,
            );
        }
    }

    #[allow(dead_code)]
    fn draw_library(&self, p: Painter, focus: Option<u32>) {
        let visible = torbox_ui::SEARCH_LIBRARY_VISIBLE;
        let page_start = (focus.unwrap_or(0) as usize / visible) * visible;
        let (title, total, loading, error, items, stream_note, stream_error) = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let view = &model.library_view;
            let items = view
                .items
                .iter()
                .skip(page_start)
                .take(visible)
                .map(|item| {
                    let name = truncate(item.name.as_deref().unwrap_or("(unnamed)"), 56);
                    let kind = kind_label(&item.download_type);
                    let size = item.size.map(human_size).unwrap_or_default();
                    let state = item.download_state.clone().unwrap_or_default();
                    let meta = [kind.to_owned(), size.clone(), state]
                        .into_iter()
                        .filter(|part| !part.is_empty())
                        .collect::<Vec<_>>()
                        .join("  ·  ");
                    (name, meta, size)
                })
                .collect::<Vec<_>>();
            (
                view.title.clone(),
                view.items.len(),
                view.loading,
                view.error.clone(),
                items,
                model.stream_note.clone(),
                model.stream_error.clone(),
            )
        };
        let meta = if total > visible {
            format!(
                "{first}–{last} of {total}  ·  NEWEST FIRST",
                first = page_start + 1,
                last = (page_start + visible).min(total)
            )
        } else if total > 0 {
            format!("{total} ITEM{}", if total == 1 { "" } else { "S" })
        } else {
            String::new()
        };
        page_header(
            p,
            &truncate(&title, 36),
            "Select a video to stream · Back to return",
            &meta,
        );
        if loading {
            look::text_vcenter(
                p,
                "Loading TorBox library…",
                CONTENT_X,
                LIBRARY_Y0 + 30.0,
                32,
                look::T4,
                0,
                0,
            );
            return;
        }
        if let Some(error) = error {
            for (i, line) in wrap(&error, 72).into_iter().take(2).enumerate() {
                look::text(
                    p,
                    &line,
                    CONTENT_X,
                    LIBRARY_Y0 + 10.0 + i as f32 * 38.0,
                    30,
                    [1.0, 0.46, 0.46, 1.0],
                    0,
                    0,
                );
            }
            return;
        }
        if items.is_empty() {
            look::text_vcenter(
                p,
                "No items in this TorBox list.",
                CONTENT_X,
                LIBRARY_Y0 + 30.0,
                32,
                look::T4,
                0,
                0,
            );
            return;
        }
        if let Some(message) = stream_error
            .as_deref()
            .or(stream_note.as_deref())
            .filter(|value| !value.is_empty())
        {
            let is_error = stream_error.is_some();
            look::text(
                p,
                &truncate(message, 60),
                CONTENT_RIGHT,
                168.0,
                22,
                if is_error {
                    [1.0, 0.46, 0.46, 1.0]
                } else {
                    look::FIRE
                },
                2,
                0,
            );
        }
        for (slot, (name, sub, size)) in items.iter().enumerate() {
            let element = (page_start + slot) as u32;
            let r = library_rect(element as usize);
            let focused = focus == Some(element);
            look::card(p, r, if focused { 20.0 } else { 16.0 }, focused, true);
            let (title_col, sub_col) = if focused {
                (look::T0, look::T0)
            } else {
                (look::T5, look::T4)
            };
            look::text_vcenter(p, name, r.x + 28.0, r.y + 34.0, 34, title_col, 0, 1);
            look::text_vcenter(p, sub, r.x + 28.0, r.y + 68.0, 16, sub_col, 0, 0);
            look::text_vcenter(
                p,
                size,
                r.x + r.w - 28.0,
                r.y + r.h * 0.5,
                18,
                sub_col,
                2,
                1,
            );
        }
    }

    #[allow(dead_code)]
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
        page_header(
            p,
            "Search",
            "Type a movie or series title, then choose Search.",
            "",
        );
        let field = Rect::new(CONTENT_X, 208.0, CONTENT_W, 92.0);
        look::surface(p, field, 46.0, look::with_a(look::T1, 0.31));
        look::outline(p, field, 46.0, 2.0, look::with_a(look::T2, 0.65));
        look::rim(p, field, 46.0, 2.0, 0.10, 0.82);
        if query.is_empty() {
            look::text_vcenter(
                p,
                "Movie or series title…",
                378.0,
                254.0,
                36,
                look::with_a(look::T4, 0.72),
                0,
                0,
            );
        } else {
            look::text_vcenter(p, &truncate(&query, 54), 378.0, 254.0, 36, look::T5, 0, 0);
            let caret_x = 378.0 + look::text_width(&query, 36, 0) + 7.0;
            look::surface(p, Rect::new(caret_x, 231.0, 3.0, 46.0), 1.0, look::T5);
        }
        if loading {
            look::text(
                p,
                "Searching movies and series…",
                CONTENT_X,
                316.0,
                22,
                look::FIRE,
                0,
                0,
            );
        } else if let Some(error) = error {
            look::text(
                p,
                &truncate(&error, 72),
                CONTENT_X,
                316.0,
                22,
                [1.0, 0.46, 0.46, 1.0],
                0,
                0,
            );
        }
        for (i, label) in torbox_ui::SEARCH_TILES.iter().enumerate() {
            let r = search_tile_rect(i);
            let focused = focus == Some(i as u32);
            look::card(p, r, 16.0, focused, true);
            let fg = if focused { look::T0 } else { look::T5 };
            let (text, size) = if label.chars().count() == 1 {
                (*label, 34)
            } else {
                (*label, 22)
            };
            look::text_vcenter(p, text, r.x + r.w * 0.5, r.y + r.h * 0.5, size, fg, 1, 1);
        }
    }

    #[allow(dead_code)]
    fn draw_search_results(&self, p: Painter, focus: Option<u32>) {
        let (query, loading, error, items) = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let items = model
                .search_results
                .iter()
                .map(|item| {
                    let kind = if item.kind == "series" {
                        "SERIES"
                    } else {
                        "MOVIE"
                    };
                    let mut facts = Vec::new();
                    if let Some(year) = item
                        .release_info
                        .as_deref()
                        .or(item.released.as_deref())
                        .filter(|v| !v.is_empty())
                    {
                        let year = if year.len() > 10 { &year[..10] } else { year };
                        facts.push(year.to_owned());
                    }
                    facts.push(kind.to_owned());
                    if let Some(rating) = item.imdb_rating.as_deref().filter(|v| !v.is_empty()) {
                        facts.push(format!("IMDb {rating}"));
                    }
                    (item.name.clone(), facts.join("  ·  "))
                })
                .collect::<Vec<_>>();
            (
                model.search_query.clone(),
                model.search_loading,
                model.search_error.clone(),
                items,
            )
        };
        let meta = if loading {
            String::new()
        } else {
            format!(
                "{} RESULT{}",
                items.len(),
                if items.len() == 1 { "" } else { "S" }
            )
        };
        page_header(
            p,
            "Search results",
            &format!("Movies & Series · “{}”", truncate(&query, 48)),
            &meta,
        );
        if loading {
            look::text_vcenter(
                p,
                "Searching movies and series…",
                CONTENT_X,
                CATALOG_Y0 + 30.0,
                32,
                look::T4,
                0,
                0,
            );
            return;
        }
        if let Some(error) = error {
            for (i, line) in wrap(&error, 72).into_iter().take(2).enumerate() {
                look::text(
                    p,
                    &line,
                    CONTENT_X,
                    CATALOG_Y0 + 10.0 + i as f32 * 38.0,
                    30,
                    [1.0, 0.46, 0.46, 1.0],
                    0,
                    0,
                );
            }
            return;
        }
        if items.is_empty() {
            look::text_vcenter(
                p,
                "No titles matched that search.",
                CONTENT_X,
                CATALOG_Y0 + 30.0,
                32,
                look::T4,
                0,
                0,
            );
            return;
        }
        for (i, (name, sub)) in items.iter().enumerate() {
            let r = catalog_rect(i as u32);
            let focused = focus == Some(i as u32);
            look::card(p, r, if focused { 18.0 } else { 16.0 }, focused, true);
            let (title_col, sub_col) = if focused {
                (look::T0, look::T0)
            } else {
                (look::T5, look::T4)
            };
            look::text_vcenter(
                p,
                &truncate(name, 52),
                r.x + 28.0,
                r.y + 34.0,
                32,
                title_col,
                0,
                1,
            );
            look::text_vcenter(p, sub, r.x + 28.0, r.y + 66.0, 16, sub_col, 0, 0);
        }
    }

    #[allow(dead_code)]
    fn draw_settings(&self, p: Painter, focus: Option<u32>) {
        let (status, email, plan, count, labels) = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                model.status.clone(),
                model.user.as_ref().and_then(|user| user.email.clone()),
                torbox_ui::plan_name(model.user.as_ref().and_then(|user| user.plan)),
                model.library.len(),
                torbox_ui::settings_labels(&model),
            )
        };
        page_header(p, "Settings", "Account, sources and downloads.", "");
        let left = CONTENT_X;
        let mut y = 220.0f32;
        match &status {
            torbox_ui::Status::SignedIn => {
                look::text(
                    p,
                    &format!(
                        "TorBox: Connected{} · {plan} plan · {count} items cached",
                        email
                            .as_deref()
                            .map(|value| format!(" ({value})"))
                            .unwrap_or_default()
                    ),
                    left,
                    y,
                    30,
                    look::T5,
                    0,
                    1,
                );
            }
            torbox_ui::Status::SignedOut => {
                look::text(
                    p,
                    "TorBox: Not connected · choose Connect TorBox account below.",
                    left,
                    y,
                    30,
                    look::T5,
                    0,
                    1,
                );
            }
            torbox_ui::Status::Starting | torbox_ui::Status::Checking => {
                look::text(p, "TorBox: Checking account…", left, y, 30, look::T5, 0, 1);
            }
            torbox_ui::Status::Awaiting { .. } => {
                look::text(
                    p,
                    "TorBox: Waiting for device authorization…",
                    left,
                    y,
                    30,
                    look::T5,
                    0,
                    1,
                );
            }
        }
        y += 46.0;
        let addon = if torbox_ui::stream_addon_base().is_some() {
            "Stream addon: configured (used to find links for any title)"
        } else {
            "Stream addon: not configured · add a Comet/Stremio URL file"
        };
        look::text(p, addon, left, y, 26, look::T4, 0, 0);
        y += 38.0;
        look::text(
            p,
            "TorBox sits behind playback: titles are discovered from Cinemeta, then sources resolve through the addon and provider.",
            left,
            y,
            24,
            look::T4,
            0,
            0,
        );
        self.draw_actions(p, labels, focus);
    }

    #[allow(dead_code)]
    fn draw_torbox(&self, p: Painter, focus: Option<u32>) {
        let (status, email, plan, note, error, count, labels) = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                model.status.clone(),
                model.user.as_ref().and_then(|u| u.email.clone()),
                torbox_ui::plan_name(model.user.as_ref().and_then(|u| u.plan)),
                model.note.clone(),
                model.error.clone(),
                model.library.len(),
                torbox_ui::action_labels(&model),
            )
        };
        page_header(p, "TorBox", "Direct cloud account and streaming.", "");
        let left = CONTENT_X;
        let mut y = 220.0f32;
        let line = |p: Painter, value: &str, y: f32, size: i32, color: [f32; 4], bold: i32| {
            look::text(p, value, left, y, size, color, 0, bold);
        };
        match &status {
            torbox_ui::Status::SignedOut => {
                line(
                    p,
                    "Sign in to your TorBox account to see your cloud library.",
                    y,
                    32,
                    look::T4,
                    0,
                );
                y += 48.0;
                line(
                    p,
                    "You will get a short code to enter on torbox.app.",
                    y,
                    26,
                    look::T4,
                    0,
                );
                if let Some(error) = &error {
                    y += 48.0;
                    for wrapped in wrap(error, 76).into_iter().take(2) {
                        line(p, &wrapped, y, 28, [1.0, 0.46, 0.46, 1.0], 0);
                        y += 36.0;
                    }
                }
            }
            torbox_ui::Status::Starting => line(p, "Starting TorBox sign-in…", y, 34, look::T5, 1),
            torbox_ui::Status::Checking => {
                line(p, "Checking your saved TorBox account…", y, 34, look::T5, 1);
                if let Some(error) = &error {
                    y += 50.0;
                    for wrapped in wrap(error, 76).into_iter().take(2) {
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
                    32,
                    look::T4,
                    0,
                );
                y += 46.0;
                let url = if start.verification_url.is_empty() {
                    &start.friendly_verification_url
                } else {
                    &start.verification_url
                };
                line(p, url, y, 34, look::T5, 1);
                y += 50.0;
                line(p, "Enter this code on torbox.app:", y, 28, look::T4, 0);
                y += 34.0;
                look::text(p, &start.user_code, 1080.0, y, 76, look::FIRE, 1, 1);
                y += 70.0;
                line(
                    p,
                    &note
                        .clone()
                        .unwrap_or_else(|| "Waiting for authorization…".into()),
                    y,
                    24,
                    look::T4,
                    0,
                );
            }
            torbox_ui::Status::SignedIn => {
                line(
                    p,
                    email.as_deref().unwrap_or("TorBox account"),
                    y,
                    38,
                    look::T5,
                    1,
                );
                y += 48.0;
                line(
                    p,
                    &format!("{plan} plan · {count} items in TorBox cloud"),
                    y,
                    28,
                    look::T4,
                    0,
                );
                y += 44.0;
                line(
                    p,
                    "Open library to browse your TorBox downloads.",
                    y,
                    26,
                    look::T4,
                    0,
                );
                y += 40.0;
                if let Some(note) = &note {
                    line(p, note, y, 24, look::T4, 0);
                    y += 34.0;
                }
                if let Some(error) = &error {
                    for wrapped in wrap(error, 76).into_iter().take(2) {
                        line(p, &wrapped, y, 26, [1.0, 0.46, 0.46, 1.0], 0);
                        y += 32.0;
                    }
                }
            }
        }
        self.draw_actions(p, labels, focus);
    }
}

fn kind_label(download_type: &str) -> &'static str {
    match download_type.to_ascii_lowercase().as_str() {
        "torrent" | "torrents" => "Torrent",
        "usenet" => "Usenet",
        "webdl" | "web_download" | "webdownload" => "Web",
        _ => "Item",
    }
}

fn draw_pill(p: Painter, r: Rect, focused: bool) {
    if focused {
        look::surface(p, r, 31.0, look::FIRE);
        look::gloss_fire(p, r, 31.0);
        look::rim(p, r, 31.0, 2.0, 0.20, 1.0);
    } else {
        look::surface(p, r, 31.0, look::with_a(look::T1, 0.72));
        look::outline(p, r, 31.0, 2.0, look::T5);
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
