//! Nuvio's screen set: focusable content over the TorBox model, with the Lamplight sectors drawn
//! through the shared UI dispatcher and the machine focus engine.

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
    Rect,
};
use std::borrow::Cow;
use std::cell::Cell;

/// Sidebar entries on Home: five destinations and the TorBox account block.
const HOME_ITEMS: usize = 7;
const GROUP: GroupId = GroupId(0);

const PANEL: Rect = Rect::new(0.0, 0.0, 1920.0, 1080.0);
const CONTENT_X: f32 = 96.0;
const CONTENT_W: f32 = 1728.0;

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
        torbox_ui::Page::Downloads => torbox_ui::downloads_row_count(model),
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
    let grid = crate::components::Grid::LIBRARY;
    grid.rect(i, (i / grid.cols).saturating_sub(1), 0.0)
}

fn search_tile_rect(i: usize) -> Rect {
    torbox_ui::search_tile_rect(i)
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
    /// Unified Back stack: the page and focus we came from, at most eight entries deep.
    back_stack: Vec<BackEntry>,
    /// Top-bar section the TorBox page was opened from (3 = Library, 5 = Settings).
    torbox_return: usize,
    /// One-shot focus element applied on the next reconcile (restores catalog position on Back).
    pending_focus: Cell<Option<u32>>,
    search_key: Cell<u32>,
    section: usize,
    /// Held-key repeats on a long episode season (after 8 repeats: move five at a time).
    detail_repeat: u32,
    /// Tracks when the model gained/lost a playback error so focus can return to Play once.
    play_error_seen: bool,
    /// Wall time of the latest Tick, for page transitions on every screen.
    now_ms: u32,
    /// The page drawn last frame and when it changed (0 = no transition on first paint).
    drawn_page: Option<torbox_ui::Page>,
    page_start_ms: u32,
    /// True when the latest page change went deeper (rise); Back is an opacity-only fade.
    page_deeper: bool,
    /// The page was chosen on the navigation line, which counts as going deeper.
    from_line: bool,
    /// Detail restarts its entrance once its title data arrives.
    detail_loaded: bool,
}

#[derive(Clone, Copy)]
struct BackEntry {
    page: torbox_ui::Page,
    focus: u32,
}

impl NuvioScreen {
    pub fn new(entry: EntryId, shared: torbox_ui::Shared) -> Self {
        Self {
            entry,
            state: NuvioState::default(),
            shared,
            lamplight: crate::lamplight::State::default(),
            back_stack: Vec::new(),
            torbox_return: 5,
            pending_focus: Cell::new(None),
            search_key: Cell::new(0),
            section: 0,
            detail_repeat: 0,
            play_error_seen: false,
            now_ms: 0,
            drawn_page: None,
            page_start_ms: 0,
            page_deeper: false,
            from_line: false,
            detail_loaded: false,
        }
    }

    fn push_back(&mut self, page: torbox_ui::Page, focus: u32) {
        if self.back_stack.len() >= 8 {
            self.back_stack.remove(0);
        }
        self.back_stack.push(BackEntry { page, focus });
    }

    fn restore_back_entry(&mut self, entry: BackEntry) {
        match entry.page {
            torbox_ui::Page::Home => {
                torbox_ui::open_home(&self.shared);
                self.section = 0;
            }
            torbox_ui::Page::Movies => {
                torbox_ui::restore_catalog(&self.shared, "movie");
                self.section = 1;
                self.pending_focus.set(Some(entry.focus));
            }
            torbox_ui::Page::Series => {
                torbox_ui::restore_catalog(&self.shared, "series");
                self.section = 2;
                self.pending_focus.set(Some(entry.focus));
            }
            torbox_ui::Page::Library => {
                torbox_ui::open_library(&self.shared);
                let len = {
                    let model = self.shared.lock().unwrap_or_else(|p| p.into_inner());
                    model.saved.len()
                };
                let target = if len == 0 {
                    0
                } else {
                    (entry.focus as usize).min(len - 1)
                };
                self.pending_focus.set(Some(target as u32));
                self.section = 3;
            }
            torbox_ui::Page::Search => {
                torbox_ui::resume_search(&self.shared);
                self.section = 4;
                self.lamplight.set_search_result(Some(entry.focus as usize));
                self.pending_focus.set(Some(self.search_key.get()));
            }
            torbox_ui::Page::Settings => {
                torbox_ui::open_settings(&self.shared);
                self.section = 5;
            }
            _ => {}
        }
        self.state.selected = None;
    }

    fn back_from(&self, page: torbox_ui::Page, focus: u32) -> BackEntry {
        BackEntry { page, focus }
    }

    fn page(&self) -> torbox_ui::Page {
        self.shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .page
    }

    fn page_depth(page: torbox_ui::Page) -> u8 {
        use torbox_ui::Page;
        match page {
            Page::Home => 0,
            Page::Detail => 2,
            Page::Downloads => 2,
            _ => 1,
        }
    }

    fn enter_page(&mut self, page: torbox_ui::Page) {
        if self.drawn_page != Some(page) {
            let first = self.drawn_page.is_none();
            let previous = self.drawn_page;
            self.drawn_page = Some(page);
            self.page_deeper = previous
                .is_some_and(|old| Self::page_depth(page) > Self::page_depth(old))
                || std::mem::take(&mut self.from_line);
            self.lamplight.enter_picture(&self.shared, page);
            if page == torbox_ui::Page::Detail {
                self.lamplight.reset_detail_focus();
                self.detail_loaded = false;
            }
            self.page_start_ms = if first {
                self.now_ms.wrapping_sub(1000)
            } else {
                self.now_ms
            };
            crate::crash::log(&format!("page {page:?}"));
            crate::profile::mark(&format!("page {page:?}"));
        }
        if page == torbox_ui::Page::Detail {
            let loaded = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .detail
                .meta
                .is_some();
            if loaded && !self.detail_loaded {
                self.detail_loaded = true;
                self.page_start_ms = self.now_ms;
            }
        }
    }

    fn entrance_painter(&self, painter: nuvio_ui::Painter) -> nuvio_ui::Painter {
        let elapsed = self.now_ms.wrapping_sub(self.page_start_ms);
        let mode = crate::prefs::motion_mode();
        let entrance_ms = if mode.reduced() {
            crate::motion::REDUCED_PAGE_MS
        } else if self.page_deeper {
            crate::motion::PAGE_MS
        } else {
            crate::motion::BACK_PAGE_MS
        };
        if elapsed >= entrance_ms {
            return painter;
        }
        let t = crate::motion::progress(elapsed, entrance_ms);
        // Whole-pixel steps: a fractional rise makes the glyph/icon mask textures resample
        // through GL_LINEAR and the whole page reads soft until the entrance settles.
        let rise = if self.page_deeper {
            (crate::motion::page_rise_px(mode) * (1.0 - t)).round()
        } else {
            0.0
        };
        let from = if mode.reduced() { 0.0 } else { 0.12 };
        painter.alpha(from + (1.0 - from) * t).translate(0.0, rise)
    }

    /// Shared redraw gate: page entrance is active until its settle margin has elapsed.
    fn page_transition_active(&self) -> bool {
        let same = self.drawn_page == Some(self.page());
        !same || self.now_ms.wrapping_sub(self.page_start_ms) < crate::motion::PAGE_SETTLE_MS
    }

    fn row_count(&self) -> usize {
        let model = self
            .shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if model.page == torbox_ui::Page::Home {
            HOME_ITEMS
        } else if model.page == torbox_ui::Page::Library {
            torbox_ui::library_filtered_indices(&model).len().max(1)
        } else {
            page_content_count(&model).max(1)
        }
    }

    fn catalog_has_items(&self) -> bool {
        let model = self
            .shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        !model.catalog.items.is_empty()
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
    /// OK on a Home card: open Detail (focus Play), or start playing at once for a Keep-watching
    /// card when that preference is on.
    fn open_home_item(&mut self, kind: &str, id: &str) {
        let keep_watching = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            model
                .home_shelves
                .get(self.lamplight.row())
                .is_some_and(|s| s.kind == crate::shelves::ShelfKind::KeepWatching)
        };
        let entry = self.back_from(torbox_ui::Page::Home, 0);
        self.push_back(entry.page, entry.focus);
        self.section = 0;
        self.lamplight.reset_detail_focus();
        torbox_ui::open_detail(&self.shared, kind, id);
        if keep_watching && crate::prefs::keep_watching_play() {
            torbox_ui::queue_play(&self.shared);
        }
    }

    fn step_leave_confirm(
        &mut self,
        key: Key,
        edge: Edge,
        fx: &mut Effects<'_, NuvioHost>,
    ) -> Handled {
        let pressed = matches!(edge, Edge::Down | Edge::Repeat);
        match key {
            Key::Left if pressed => self.lamplight.set_leave_leave(false),
            Key::Right if pressed => self.lamplight.set_leave_leave(true),
            Key::Ok if edge == Edge::Down => {
                let leave = self.lamplight.leave_leave();
                self.lamplight.set_leave_confirm(false);
                if leave {
                    nuvio_base::process::exit_now(0);
                }
            }
            Key::Back if edge == Edge::Down => self.lamplight.set_leave_confirm(false),
            _ => {}
        }
        self.invalidate(fx);
        Handled::Yes
    }

    #[expect(
        clippy::cognitive_complexity,
        reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
    )]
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
                if self.lamplight.tick(t.ms, &self.shared)
                    || self.page_transition_active()
                    || self.lamplight.page_animating(t.ms)
                    || crate::pointer::animating()
                {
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
                if self.lamplight.leave_confirm() {
                    return self.step_leave_confirm(key, edge, fx);
                }
                let mut redraw = false;
                match key {
                    Key::Up if pressed => {
                        if self.lamplight.bar_focus().is_none() {
                            if self.lamplight.row() > 0 {
                                redraw = self.lamplight.move_row(-1, &self.shared, ms);
                            } else if edge == Edge::Down {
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
                            self.choose_section(index);
                            redraw = true;
                        } else if let Some((kind, id)) = self.focused_identity() {
                            self.open_home_item(&kind, &id);
                            redraw = true;
                        }
                    }
                    Key::Back if edge == Edge::Down => {
                        if self.lamplight.bar_focus().is_some() {
                            self.lamplight.set_leave_confirm(true);
                            redraw = true;
                        } else if self.lamplight.row() > 0 {
                            if self.lamplight.move_row(
                                -(self.lamplight.row() as i32),
                                &self.shared,
                                ms,
                            ) {
                                redraw = true;
                            }
                        } else {
                            self.lamplight.set_bar_focus(Some(0));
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

    /// Result index under the pointer on Search (4 columns x 2 visible rows).
    fn search_pointer_result(&self, x: f32, y: f32) -> Option<usize> {
        if x < 852.0 || y < 348.0 {
            return None;
        }
        let len = self
            .shared
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .search_results
            .len();
        if len == 0 {
            return None;
        }
        let selected = self.lamplight.search_result().unwrap_or(0);
        let start_row = crate::components::Grid::RESULTS.start_row(selected, len);
        let slot_row = ((y - 348.0) / 360.0).floor() as usize;
        if slot_row > 1 {
            return None;
        }
        let col = (((x - 852.0) / 252.0).floor() as usize).min(3);
        let idx = (start_row + slot_row) * 4 + col;
        (idx < len).then_some(idx)
    }

    fn line_word_at(&self, x: f32, y: f32) -> Option<usize> {
        let home = self.page() == torbox_ui::Page::Home;
        self.lamplight
            .pointer_line(x, y, self.active_section(), home)
    }

    /// Pointer hover/click routing into the shared focus model and existing actions.
    #[expect(
        clippy::too_many_lines,
        clippy::cognitive_complexity,
        reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
    )]
    fn handle_pointer(
        &mut self,
        events: Vec<crate::pointer::PointerEvent>,
        fx: &mut Effects<'_, NuvioHost>,
    ) -> bool {
        let mut redraw = false;
        for event in events {
            match event {
                crate::pointer::PointerEvent::Motion { x, y } => {
                    redraw = true;
                    if self.page() == torbox_ui::Page::Home {
                        self.lamplight.pointer_home(&self.shared, x, y);
                    } else if let Some(index) = self.line_word_at(x, y) {
                        self.lamplight.set_bar_focus(Some(index));
                    } else {
                        if self.lamplight.bar_focus().is_some() {
                            self.lamplight.set_bar_focus(None);
                        }
                        if self.page() == torbox_ui::Page::Detail {
                            self.lamplight.pointer_detail(&self.shared, x, y);
                        } else if self.page() == torbox_ui::Page::Search {
                            if let Some(key) = torbox_ui::search_tile_at(x, y) {
                                self.lamplight.set_search_result(None);
                                self.pending_focus.set(Some(key as u32));
                            } else if let Some(index) = self.search_pointer_result(x, y) {
                                self.lamplight.set_search_result(Some(index));
                            }
                        }
                    }
                }
                crate::pointer::PointerEvent::Click { x, y } => {
                    redraw = true;
                    if let Some(index) = self.line_word_at(x, y) {
                        let home = self.page() == torbox_ui::Page::Home;
                        if !home && self.lamplight.bar_focus().is_none() {
                            self.open_line();
                        } else if home || !self.lamplight.line_just_opened() {
                            self.choose_section(index);
                        }
                        continue;
                    }
                    let page = self.page();
                    match page {
                        torbox_ui::Page::Home => {
                            if self.lamplight.pointer_home(&self.shared, x, y) {
                                if let Some((kind, id)) = self.focused_identity() {
                                    self.push_back(torbox_ui::Page::Home, 0);
                                    self.section = 0;
                                    self.lamplight.reset_detail_focus();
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
                            if let Some(chip) = crate::lamplight::catalog_chip_at(kind, x, y) {
                                if let Some((_, key)) = torbox_ui::catalog_filters(kind).get(chip) {
                                    torbox_ui::select_catalog_filter(&self.shared, key);
                                    self.lamplight.set_catalog_filter_focus(None);
                                    self.pending_focus.set(Some(0));
                                }
                                continue;
                            }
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
                                    self.push_back(page, index as u32);
                                    self.section = if page == torbox_ui::Page::Series {
                                        2
                                    } else {
                                        1
                                    };
                                    self.lamplight.reset_detail_focus();
                                    torbox_ui::open_detail(&self.shared, &item.kind, &item.id);
                                }
                            }
                        }
                        torbox_ui::Page::Settings => {
                            if (crate::lamplight::MARGIN..=crate::lamplight::MARGIN + 320.0)
                                .contains(&x)
                            {
                                if y >= crate::lamplight::BODY_Y + 24.0 {
                                    let i = ((y - (crate::lamplight::BODY_Y + 24.0)) / 68.0).floor()
                                        as usize;
                                    let _ = self.lamplight.pointer_settings_section(i);
                                    self.invalidate(fx);
                                }
                            } else if (480.0..=crate::lamplight::CONTENT_RIGHT).contains(&x)
                                && y >= crate::lamplight::BODY_Y
                            {
                                self.lamplight.pointer_settings_row(&self.shared, x, y);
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
                        torbox_ui::Page::Detail => {
                            if self.lamplight.pointer_detail(&self.shared, x, y) {
                                self.detail_repeat = 0;
                                let _ = self.step_detail_key(Key::Ok, Edge::Down, true, fx);
                            }
                        }
                        torbox_ui::Page::Library => {
                            if let Some(chip) = crate::lamplight::library_chip_at(x, y) {
                                let current = {
                                    let model =
                                        self.shared.lock().unwrap_or_else(|p| p.into_inner());
                                    model.library_filter as i32
                                };
                                torbox_ui::cycle_library_filter(
                                    &self.shared,
                                    chip as i32 - current,
                                );
                                continue;
                            }
                            if let Some(index) =
                                self.lamplight.pointer_library_item(&self.shared, x, y)
                            {
                                let item = {
                                    let model =
                                        self.shared.lock().unwrap_or_else(|p| p.into_inner());
                                    let filtered = torbox_ui::library_filtered_indices(&model);
                                    filtered
                                        .get(index)
                                        .and_then(|&i| model.saved.get(i))
                                        .map(|entry| (entry.kind.clone(), entry.id.clone()))
                                };
                                if let Some((kind, id)) = item {
                                    self.lamplight.set_bar_focus(None);
                                    self.push_back(torbox_ui::Page::Library, index as u32);
                                    self.section = 3;
                                    self.state.selected = Some(index as u32);
                                    self.lamplight.reset_detail_focus();
                                    torbox_ui::open_detail(&self.shared, &kind, &id);
                                }
                            }
                        }
                        torbox_ui::Page::Search => {
                            if let Some(key) = torbox_ui::search_tile_at(x, y) {
                                torbox_ui::search_key(&self.shared, key);
                            } else if let Some(index) = self.search_pointer_result(x, y) {
                                self.lamplight.set_search_result(Some(index));
                                let item = {
                                    let model =
                                        self.shared.lock().unwrap_or_else(|p| p.into_inner());
                                    model.search_results.get(index).cloned()
                                };
                                if let Some(item) = item {
                                    self.push_back(torbox_ui::Page::Search, index as u32);
                                    self.section = 4;
                                    self.lamplight.set_search_result(None);
                                    self.lamplight.reset_detail_focus();
                                    torbox_ui::open_detail(&self.shared, &item.kind, &item.id);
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
                    } else if self.page() == torbox_ui::Page::Search && x >= 852.0 && delta != 0.0 {
                        let len = self
                            .shared
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .search_results
                            .len();
                        if len > 0 {
                            let current = self.lamplight.search_result().unwrap_or(0);
                            let next = if delta > 0.0 {
                                (current + 4).min(len - 1)
                            } else {
                                current.saturating_sub(4)
                            };
                            self.lamplight.set_search_result(Some(next));
                            redraw = true;
                        }
                    }
                }
            }
        }
        redraw
    }

    fn open_section(&mut self, index: usize) {
        self.section = index;
        self.back_stack.clear();
        self.lamplight.set_search_result(None);
        self.lamplight.set_catalog_filter_focus(None);
        self.lamplight.set_library_filter_focus(false);
        self.from_line = index != 0;
        match index {
            0 => torbox_ui::open_home(&self.shared),
            1 | 2 => {
                let kind = if index == 2 { "series" } else { "movie" };
                torbox_ui::open_catalog(&self.shared, kind);
                let at = self.lamplight.catalog_position(index - 1);
                self.pending_focus.set(Some(at as u32));
            }
            3 => torbox_ui::open_library(&self.shared),
            4 => torbox_ui::open_search(&self.shared),
            5 => {
                self.torbox_return = 5;
                torbox_ui::open_settings(&self.shared);
            }
            _ => {}
        }
    }

    /// Pages reached straight from the navigation line, where Back opens it.
    fn on_line_page(&self) -> bool {
        use torbox_ui::Page;
        matches!(
            self.page(),
            Page::Home
                | Page::Movies
                | Page::Series
                | Page::Library
                | Page::Search
                | Page::Settings
        )
    }

    /// OK on the line: open that page, or just close the line on the page already open.
    fn choose_section(&mut self, index: usize) {
        self.lamplight.set_bar_focus(None);
        if !(self.on_line_page() && index == self.active_section()) {
            self.open_section(index);
        }
    }

    fn open_line(&mut self) {
        let active = self.active_section();
        self.lamplight.set_bar_focus(Some(active));
    }

    fn active_section(&self) -> usize {
        match self.page() {
            torbox_ui::Page::Home => 0,
            torbox_ui::Page::Movies => 1,
            torbox_ui::Page::Series => 2,
            torbox_ui::Page::Library => 3,
            torbox_ui::Page::Search | torbox_ui::Page::SearchResults => 4,
            torbox_ui::Page::Settings | torbox_ui::Page::Downloads => 5,
            torbox_ui::Page::TorBox => self.torbox_return,
            torbox_ui::Page::Detail => self.section,
        }
    }

    /// Start the debounced source preview for whichever episode is highlighted.
    fn preview_highlighted_episode(
        &self,
        meta: &nuvio_data::Meta,
        seasons: &[torbox_ui::SeasonIndex],
    ) {
        if let Some(idx) = self.lamplight.selected_video_index(meta, seasons) {
            if let Some(video) = meta.videos.get(idx) {
                if torbox_ui::video_is_out(video) {
                    let label = torbox_ui::episode_short_label(video);
                    torbox_ui::preview_episode(&self.shared, &video.id, &label);
                }
            }
        }
    }

    fn detail_enter_episodes(
        &mut self,
        meta: &nuvio_data::Meta,
        seasons: &[torbox_ui::SeasonIndex],
    ) {
        self.lamplight
            .set_detail_zone(crate::lamplight::DetailZone::Episodes);
        self.preview_highlighted_episode(meta, seasons);
    }

    /// Detail sheet focus, following docs/DETAIL-REDESIGN-V2.md section 10.
    #[expect(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
    )]
    fn step_detail_key(
        &mut self,
        key: Key,
        edge: Edge,
        pressed: bool,
        fx: &mut Effects<'_, NuvioHost>,
    ) -> Option<Handled> {
        let (
            kind,
            meta_arc,
            seasons,
            streams_len,
            stream_loading,
            problem,
            picked,
            stream_video_id,
            stream_title,
            auto_play,
        ) = {
            let model = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                model.detail.kind.clone(),
                model.detail.meta.clone(),
                model.detail.seasons.clone(),
                model.detail.streams.len(),
                model.detail.stream_loading,
                model.detail.stream_problem,
                torbox_ui::play_source_index(&model),
                model.detail.stream_video_id.clone(),
                model.detail.stream_title.clone(),
                model.detail.auto_play,
            )
        };
        let meta_arc = meta_arc?;
        let meta: &nuvio_data::Meta = &meta_arc;
        self.lamplight.ensure_detail(&kind, &meta.id);
        let is_series = kind == "series" || meta.kind == "series";
        let zone = self.lamplight.detail_zone();
        let play_label = if is_series {
            stream_title
                .clone()
                .or_else(|| {
                    stream_video_id
                        .as_deref()
                        .and_then(|id| meta.videos.iter().find(|v| v.id == id))
                        .map(torbox_ui::episode_short_label)
                })
                .unwrap_or_default()
        } else {
            String::new()
        };
        let no_episodes = is_series && seasons.iter().all(|s| s.episodes.is_empty());
        let play_video = if is_series {
            stream_video_id
                .as_deref()
                .and_then(|id| meta.videos.iter().find(|v| v.id == id))
                .or_else(|| meta.videos.first())
        } else {
            None
        };
        let selected_not_out = play_video.is_some_and(|v| !torbox_ui::video_is_out(v));
        let has_restart = crate::history::resume_for(
            &meta.id,
            if is_series {
                stream_video_id.as_deref()
            } else {
                None
            },
            if is_series {
                Some(play_label.as_str())
            } else {
                None
            },
        )
        .is_some()
            && !selected_not_out
            && !no_episodes;

        // In the open source-list state, Back always closes the list first.
        if key == Key::Back && edge == Edge::Down && self.lamplight.detail_sources_open() {
            self.lamplight.set_detail_sources_open(false);
            self.lamplight
                .set_detail_zone(crate::lamplight::DetailZone::SourcesButton);
            self.invalidate(fx);
            return Some(Handled::Yes);
        }

        let fresh = edge == Edge::Down;
        let repaint = |this: &mut Self, fx: &mut Effects<'_, NuvioHost>| {
            this.invalidate(fx);
            Handled::Yes
        };
        let go_up = |this: &mut Self, fx: &mut Effects<'_, NuvioHost>| {
            if is_series && !seasons.is_empty() && !no_episodes {
                this.detail_enter_episodes(meta, &seasons);
            } else {
                let active = this.active_section();
                this.lamplight.set_bar_focus(Some(active));
            }
            Some(repaint(this, fx))
        };

        if key == Key::Ok && edge == Edge::Down {
            match zone {
                crate::lamplight::DetailZone::Play
                | crate::lamplight::DetailZone::Library
                | crate::lamplight::DetailZone::Restart
                | crate::lamplight::DetailZone::SourcesButton => {
                    self.lamplight.press_detail(zone);
                }
                _ => {}
            }
        }
        match zone {
            crate::lamplight::DetailZone::Play => match key {
                Key::Up if fresh => go_up(self, fx),
                Key::Right if pressed => {
                    self.lamplight
                        .set_detail_zone(crate::lamplight::DetailZone::Library);
                    Some(repaint(self, fx))
                }
                Key::Down if fresh => Some(Handled::Yes),
                Key::Ok if edge == Edge::Down => {
                    if no_episodes {
                        self.lamplight.reset_detail_focus();
                        torbox_ui::open_detail(&self.shared, &kind, &meta.id);
                    } else if streams_len > 0 {
                        torbox_ui::play_stream(&self.shared, picked);
                    } else if stream_loading {
                        torbox_ui::queue_play(&self.shared);
                    } else if matches!(problem, Some(torbox_ui::StreamProblem::NoAddon)) {
                        self.open_section(5);
                    } else {
                        torbox_ui::start_stream_lookup(&self.shared);
                        torbox_ui::queue_play(&self.shared);
                    }
                    Some(repaint(self, fx))
                }
                Key::Back if edge == Edge::Down => {
                    if auto_play {
                        torbox_ui::cancel_queued_play(&self.shared);
                        Some(repaint(self, fx))
                    } else {
                        None
                    }
                }
                _ => Some(Handled::Yes),
            },
            crate::lamplight::DetailZone::Library => match key {
                Key::Left if pressed => {
                    self.lamplight
                        .set_detail_zone(crate::lamplight::DetailZone::Play);
                    Some(repaint(self, fx))
                }
                Key::Right if pressed => {
                    if has_restart {
                        self.lamplight
                            .set_detail_zone(crate::lamplight::DetailZone::Restart);
                    } else if streams_len > 0 {
                        self.lamplight
                            .set_detail_zone(crate::lamplight::DetailZone::SourcesButton);
                    }
                    Some(repaint(self, fx))
                }
                Key::Up if fresh => go_up(self, fx),
                Key::Down if fresh => Some(Handled::Yes),
                Key::Ok if edge == Edge::Down => {
                    let saved = torbox_ui::toggle_library(&self.shared);
                    self.lamplight.mark_library_just_added(saved);
                    Some(repaint(self, fx))
                }
                Key::Back if edge == Edge::Down => None,
                _ => Some(Handled::Yes),
            },
            crate::lamplight::DetailZone::Restart => match key {
                Key::Left if pressed => {
                    self.lamplight
                        .set_detail_zone(crate::lamplight::DetailZone::Library);
                    Some(repaint(self, fx))
                }
                Key::Right if pressed => {
                    if streams_len > 0 {
                        self.lamplight
                            .set_detail_zone(crate::lamplight::DetailZone::SourcesButton);
                    }
                    Some(repaint(self, fx))
                }
                Key::Up if fresh => go_up(self, fx),
                Key::Down if fresh => Some(Handled::Yes),
                Key::Ok if edge == Edge::Down => {
                    torbox_ui::play_from_start(&self.shared);
                    Some(repaint(self, fx))
                }
                Key::Back if edge == Edge::Down => None,
                _ => Some(Handled::Yes),
            },
            crate::lamplight::DetailZone::SourcesButton => match key {
                Key::Left if pressed => {
                    let next = if has_restart {
                        crate::lamplight::DetailZone::Restart
                    } else {
                        crate::lamplight::DetailZone::Library
                    };
                    self.lamplight.set_detail_zone(next);
                    Some(repaint(self, fx))
                }
                Key::Right if pressed => Some(Handled::Yes),
                Key::Up if fresh => go_up(self, fx),
                Key::Down if fresh => Some(Handled::Yes),
                Key::Ok if edge == Edge::Down => {
                    if streams_len > 0 {
                        self.lamplight.set_detail_sources_open(true);
                        self.lamplight.set_detail_source(picked);
                        self.lamplight
                            .set_detail_zone(crate::lamplight::DetailZone::Sources);
                        self.invalidate(fx);
                    }
                    Some(Handled::Yes)
                }
                Key::Back if edge == Edge::Down => None,
                _ => Some(Handled::Yes),
            },
            crate::lamplight::DetailZone::Seasons => {
                if !is_series || seasons.len() < 2 {
                    self.lamplight
                        .set_detail_zone(crate::lamplight::DetailZone::Play);
                    return Some(repaint(self, fx));
                }
                match key {
                    Key::Left if pressed => {
                        if self.lamplight.move_season(-1, meta, &seasons) {
                            self.invalidate(fx);
                        }
                        Some(Handled::Yes)
                    }
                    Key::Right if pressed => {
                        if self.lamplight.move_season(1, meta, &seasons) {
                            self.invalidate(fx);
                        }
                        Some(Handled::Yes)
                    }
                    Key::Down if fresh => {
                        self.detail_enter_episodes(meta, &seasons);
                        Some(repaint(self, fx))
                    }
                    Key::Ok if edge == Edge::Down => {
                        self.detail_enter_episodes(meta, &seasons);
                        Some(repaint(self, fx))
                    }
                    Key::Up if fresh => {
                        let active = self.active_section();
                        self.lamplight.set_bar_focus(Some(active));
                        Some(repaint(self, fx))
                    }
                    Key::Back if edge == Edge::Down => {
                        self.lamplight
                            .set_detail_zone(crate::lamplight::DetailZone::Play);
                        Some(repaint(self, fx))
                    }
                    _ => Some(Handled::Yes),
                }
            }
            crate::lamplight::DetailZone::Episodes => {
                if !is_series {
                    self.lamplight
                        .set_detail_zone(crate::lamplight::DetailZone::Play);
                    return Some(repaint(self, fx));
                }
                match key {
                    Key::Left | Key::Right if pressed => {
                        let dir = if key == Key::Left { -1 } else { 1 };
                        if edge == Edge::Down {
                            self.detail_repeat = 0;
                        } else if edge == Edge::Repeat {
                            self.detail_repeat = self.detail_repeat.saturating_add(1);
                        }
                        let step = if edge == Edge::Repeat && self.detail_repeat > 8 {
                            5
                        } else {
                            1
                        };
                        let moved = if step == 1 {
                            self.lamplight.move_episode(dir, meta, &seasons)
                        } else {
                            self.lamplight.move_episode_fast(dir, meta, &seasons)
                        };
                        if moved {
                            torbox_ui::clear_play_error(&self.shared);
                            self.preview_highlighted_episode(meta, &seasons);
                            self.invalidate(fx);
                        }
                        Some(Handled::Yes)
                    }
                    Key::Up if fresh => {
                        if seasons.len() > 1 {
                            self.lamplight
                                .set_detail_zone(crate::lamplight::DetailZone::Seasons);
                        } else {
                            let active = self.active_section();
                            self.lamplight.set_bar_focus(Some(active));
                        }
                        Some(repaint(self, fx))
                    }
                    Key::Down if fresh => {
                        self.lamplight
                            .set_detail_zone(crate::lamplight::DetailZone::Play);
                        Some(repaint(self, fx))
                    }
                    Key::Ok if edge == Edge::Down => {
                        if let Some(idx) = self.lamplight.selected_video_index(meta, &seasons) {
                            if let Some(video) = meta.videos.get(idx) {
                                if torbox_ui::video_is_out(video) {
                                    let label = torbox_ui::episode_short_label(video);
                                    torbox_ui::lookup_episode(&self.shared, &video.id, &label);
                                    torbox_ui::queue_play(&self.shared);
                                    self.lamplight.set_detail_source(0);
                                    self.lamplight.set_detail_sources_open(false);
                                    self.lamplight
                                        .set_detail_zone(crate::lamplight::DetailZone::Play);
                                    self.invalidate(fx);
                                }
                            }
                        }
                        Some(Handled::Yes)
                    }
                    Key::Back if edge == Edge::Down => {
                        self.lamplight
                            .set_detail_zone(crate::lamplight::DetailZone::Play);
                        Some(repaint(self, fx))
                    }
                    _ => Some(Handled::Yes),
                }
            }
            crate::lamplight::DetailZone::Sources => {
                let current = self.lamplight.detail_source();
                let (visible_rows, qualities) = {
                    let model = self
                        .shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    (
                        torbox_ui::detail_visible_rows(
                            &model.detail.rows,
                            self.lamplight.detail_quality(),
                        ),
                        torbox_ui::detail_qualities(&model.detail.rows),
                    )
                };
                let pos = visible_rows.iter().position(|&i| i == current).unwrap_or(0);
                match key {
                    Key::Right if pressed => {
                        let next = match self.lamplight.detail_quality() {
                            None => qualities.first().cloned(),
                            Some(q) => qualities
                                .iter()
                                .position(|x| x == q)
                                .and_then(|i| qualities.get(i + 1).cloned()),
                        };
                        self.lamplight.set_detail_quality(next.clone());
                        let rows = {
                            let model = self
                                .shared
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                            torbox_ui::detail_visible_rows(&model.detail.rows, next.as_deref())
                        };
                        if let Some(&first) = rows.first() {
                            self.lamplight.set_detail_source(first);
                        }
                        self.invalidate(fx);
                        Some(Handled::Yes)
                    }
                    Key::Left if pressed => {
                        let prev = match self.lamplight.detail_quality() {
                            None => {
                                self.lamplight.set_detail_sources_open(false);
                                self.lamplight
                                    .set_detail_zone(crate::lamplight::DetailZone::SourcesButton);
                                return Some(repaint(self, fx));
                            }
                            Some(q) => qualities.iter().position(|x| x == q).and_then(|i| {
                                i.checked_sub(1).and_then(|p| qualities.get(p).cloned())
                            }),
                        };
                        self.lamplight.set_detail_quality(prev.clone());
                        let rows = {
                            let model = self
                                .shared
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                            torbox_ui::detail_visible_rows(&model.detail.rows, prev.as_deref())
                        };
                        if let Some(&first) = rows.first() {
                            self.lamplight.set_detail_source(first);
                        }
                        self.invalidate(fx);
                        Some(Handled::Yes)
                    }
                    Key::Up if pressed => {
                        if pos > 0 {
                            self.lamplight.set_detail_source(visible_rows[pos - 1]);
                            torbox_ui::clear_play_error(&self.shared);
                            self.invalidate(fx);
                        }
                        Some(Handled::Yes)
                    }
                    Key::Down if pressed => {
                        if pos + 1 < visible_rows.len() {
                            self.lamplight.set_detail_source(visible_rows[pos + 1]);
                            torbox_ui::clear_play_error(&self.shared);
                            self.invalidate(fx);
                        }
                        Some(Handled::Yes)
                    }
                    Key::Ok if edge == Edge::Down => {
                        if streams_len > 0 {
                            let index = current.min(streams_len - 1);
                            self.lamplight.set_detail_sources_open(false);
                            self.lamplight
                                .set_detail_zone(crate::lamplight::DetailZone::SourcesButton);
                            torbox_ui::play_stream(&self.shared, index);
                            self.invalidate(fx);
                        }
                        Some(Handled::Yes)
                    }
                    Key::Back if edge == Edge::Down => {
                        self.lamplight.set_detail_sources_open(false);
                        self.lamplight
                            .set_detail_zone(crate::lamplight::DetailZone::SourcesButton);
                        Some(repaint(self, fx))
                    }
                    _ => Some(Handled::Yes),
                }
            }
        }
    }

    fn at_top_content(&self, cx: &Cx<'_, NuvioHost>) -> bool {
        let elem = cx.focus.current.map(|k| k.elem).unwrap_or(0);
        match self.page() {
            torbox_ui::Page::Search => elem < 6,
            torbox_ui::Page::Movies | torbox_ui::Page::Series | torbox_ui::Page::Library => {
                elem < 7
            }
            _ => elem == 0 || self.content_count() == 0,
        }
    }

    fn focused_identity(&self) -> Option<(String, String)> {
        let model = self
            .shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let row = self.lamplight.row();
        let items: &[MetaPreview] = if let Some(shelf) = model.home_shelves.get(row) {
            &shelf.items
        } else {
            match row {
                0 => &model.home.items,
                1 if !model.home.series.is_empty() => &model.home.series,
                _ => &model.history_items,
            }
        };
        let item = items.get(self.lamplight.focus())?;
        Some((item.kind.clone(), item.id.clone()))
    }
}

use nuvio_data::MetaPreview;

impl Machine<NuvioHost> for NuvioScreen {
    type Ev = ScreenEvent<NuvioHost>;

    #[expect(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
    )]
    fn step(
        &mut self,
        ev: &Self::Ev,
        cx: &Cx<'_, NuvioHost>,
        fx: &mut Effects<'_, NuvioHost>,
    ) -> Handled {
        let pointer_events = crate::pointer::take_events();
        if !self.lamplight.splash_active()
            && !pointer_events.is_empty()
            && self.handle_pointer(pointer_events, fx)
        {
            self.invalidate(fx);
        }
        if self.page() == torbox_ui::Page::Detail {
            let has_error = {
                let model = self
                    .shared
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                model.stream_error.is_some()
            };
            if has_error != self.play_error_seen {
                self.play_error_seen = has_error;
                if has_error && self.lamplight.bar_focus().is_none() {
                    self.lamplight
                        .set_detail_zone(crate::lamplight::DetailZone::Play);
                }
                self.invalidate(fx);
            }
        }
        if let ScreenEvent::Tick(t) = ev {
            self.now_ms = t.ms;
        }
        if let ScreenEvent::Input(event) = ev {
            if let InputKind::Key { edge, .. } = &event.kind {
                if self.lamplight.splash_active() {
                    // The first key only ends the splash: it is never passed to Home.
                    if matches!(edge, Edge::Down | Edge::Repeat) {
                        self.lamplight.skip_splash(event.at.ms);
                    }
                    self.invalidate(fx);
                    return Handled::Yes;
                }
            }
        }
        if self.page() == torbox_ui::Page::Home {
            return self.step_lamplight(ev, fx);
        }
        match ev {
            ScreenEvent::Tick(_) => {
                let page = self.page();
                let picture = matches!(
                    page,
                    torbox_ui::Page::Movies | torbox_ui::Page::Series | torbox_ui::Page::Library
                ) && self.lamplight.tick_browse(self.now_ms, &self.shared, page);
                // Keep ticking while a page transition or page micro-animation is running.
                if picture
                    || self.page_transition_active()
                    || self.lamplight.page_animating(self.now_ms)
                    || crate::pointer::animating()
                {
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
                if self.page() == torbox_ui::Page::Library {
                    let len = {
                        let model = self.shared.lock().unwrap_or_else(|p| p.into_inner());
                        torbox_ui::library_filtered_indices(&model).len()
                    };
                    if (*elem as usize) < len {
                        self.lamplight.set_bar_focus(None);
                        self.push_back(torbox_ui::Page::Library, *elem);
                        self.section = 3;
                        self.lamplight.reset_detail_focus();
                    }
                }
                let before_page = self.page();
                torbox_ui::on_action(&self.shared, *elem);
                if self.page() != before_page
                    && self.page() != torbox_ui::Page::Detail
                    && before_page != torbox_ui::Page::Library
                {
                    self.pending_focus.set(Some(0));
                    self.state.selected = None;
                }
                self.invalidate(fx);
                Handled::Yes
            }
            ScreenEvent::Input(event) => {
                let (key, edge) = match &event.kind {
                    InputKind::Key { key, edge, .. } => (*key, *edge),
                    _ => return Handled::No,
                };
                let pressed = matches!(edge, Edge::Down | Edge::Repeat);
                if self.lamplight.leave_confirm() {
                    return self.step_leave_confirm(key, edge, fx);
                }
                if self.lamplight.clear_confirm() {
                    let pressed_c = matches!(edge, Edge::Down | Edge::Repeat);
                    match key {
                        Key::Left if pressed_c => self.lamplight.set_clear_yes(false),
                        Key::Right if pressed_c => self.lamplight.set_clear_yes(true),
                        Key::Ok if edge == Edge::Down => {
                            let yes = self.lamplight.clear_yes();
                            self.lamplight.set_clear_confirm(false);
                            if yes {
                                torbox_ui::clear_play_history(&self.shared);
                            }
                        }
                        Key::Back if edge == Edge::Down => {
                            self.lamplight.set_clear_confirm(false);
                        }
                        _ => {}
                    }
                    self.invalidate(fx);
                    return Handled::Yes;
                }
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
                            self.choose_section(index);
                            redraw = true;
                        }
                        Key::Back if edge == Edge::Down => {
                            if self.page() == torbox_ui::Page::Home {
                                self.lamplight.set_leave_confirm(true);
                                redraw = true;
                            } else {
                                self.lamplight.set_bar_focus(None);
                                self.open_section(0);
                                redraw = true;
                            }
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
                        let len = results.len();
                        let fresh = edge == Edge::Down;
                        let step = match key {
                            Key::Left if pressed => {
                                if selected % 4 > 0 {
                                    Some(selected - 1)
                                } else if fresh {
                                    self.lamplight.set_search_result(None);
                                    self.invalidate(fx);
                                    return Handled::Yes;
                                } else {
                                    None
                                }
                            }
                            Key::Right if pressed => {
                                if selected % 4 < 3 && selected + 1 < len {
                                    Some(selected + 1)
                                } else {
                                    None
                                }
                            }
                            Key::Up if pressed => {
                                if selected >= 4 {
                                    Some(selected - 4)
                                } else if fresh {
                                    self.lamplight.set_bar_focus(Some(4));
                                    self.invalidate(fx);
                                    return Handled::Yes;
                                } else {
                                    None
                                }
                            }
                            Key::Down if pressed => {
                                let last_row = len.saturating_sub(1) / 4;
                                if selected / 4 < last_row {
                                    Some((selected + 4).min(len - 1))
                                } else {
                                    None
                                }
                            }
                            Key::Ok if edge == Edge::Down => {
                                let item = &results[selected];
                                let kind = item.kind.clone();
                                let id = item.id.clone();
                                self.push_back(torbox_ui::Page::Search, selected as u32);
                                self.search_key
                                    .set(cx.focus.current.map(|k| k.elem).unwrap_or(0));
                                self.section = 4;
                                self.lamplight.set_search_result(None);
                                self.lamplight.reset_detail_focus();
                                torbox_ui::open_detail(&self.shared, &kind, &id);
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                            Key::Back if edge == Edge::Down => {
                                self.lamplight.set_search_result(None);
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                            _ => None,
                        };
                        if let Some(next) = step {
                            self.lamplight.set_search_result(Some(next));
                            self.invalidate(fx);
                        }
                        return Handled::Yes;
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
                            self.push_back(torbox_ui::Page::Search, 0);
                            self.search_key
                                .set(cx.focus.current.map(|k| k.elem).unwrap_or(0));
                            self.section = 4;
                            self.lamplight.reset_detail_focus();
                            torbox_ui::open_detail(&self.shared, &kind, &id);
                            self.invalidate(fx);
                            return Handled::Yes;
                        }
                        if key == Key::Back && edge == Edge::Down {
                            // The typed letters and results stay for when the line is closed.
                            torbox_ui::clear_text_mode(&self.shared);
                            self.open_line();
                            self.invalidate(fx);
                            return Handled::Yes;
                        }
                        if key == Key::Right && edge == Edge::Down {
                            let elem = cx.focus.current.map(|k| k.elem).unwrap_or(0) as usize;
                            let idx = elem.min(torbox_ui::SEARCH_TILES.len() - 1);
                            let (_, col) = torbox_ui::search_tile_pos(idx);
                            let span = torbox_ui::search_tile_span(idx);
                            if col + span >= 6 {
                                self.lamplight.set_search_result(Some(0));
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                        }
                    }
                }
                if self.page() == torbox_ui::Page::Library {
                    if self.lamplight.library_filter_focus() {
                        match key {
                            Key::Left if pressed => {
                                torbox_ui::cycle_library_filter(&self.shared, -1)
                            }
                            Key::Right if pressed => {
                                torbox_ui::cycle_library_filter(&self.shared, 1)
                            }
                            Key::Down | Key::Back | Key::Ok if edge == Edge::Down => {
                                self.lamplight.set_library_filter_focus(false);
                            }
                            Key::Up if edge == Edge::Down => {
                                self.lamplight.set_library_filter_focus(false);
                                let active = self.active_section();
                                self.lamplight.set_bar_focus(Some(active));
                            }
                            _ => {}
                        }
                        self.invalidate(fx);
                        return Handled::Yes;
                    }
                    if key == Key::Up
                        && edge == Edge::Down
                        && cx.focus.current.map(|k| k.elem).unwrap_or(0) < 7
                    {
                        self.lamplight.set_library_filter_focus(true);
                        self.invalidate(fx);
                        return Handled::Yes;
                    }
                }
                if matches!(
                    self.page(),
                    torbox_ui::Page::Movies | torbox_ui::Page::Series
                ) {
                    let kind = if self.page() == torbox_ui::Page::Series {
                        "series"
                    } else {
                        "movie"
                    };
                    let filters = torbox_ui::catalog_filters(kind);
                    if let Some(fi) = self.lamplight.catalog_filter_focus() {
                        match key {
                            Key::Left if pressed => {
                                let next = fi.saturating_sub(1);
                                self.lamplight.set_catalog_filter_focus(Some(next));
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                            Key::Right if pressed => {
                                let next = (fi + 1).min(filters.len().saturating_sub(1));
                                self.lamplight.set_catalog_filter_focus(Some(next));
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                            Key::Ok if edge == Edge::Down => {
                                if let Some((_, key)) = filters.get(fi) {
                                    torbox_ui::select_catalog_filter(&self.shared, key);
                                    self.lamplight.set_catalog_filter_focus(None);
                                    self.pending_focus.set(Some(0));
                                }
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                            Key::Down | Key::Back if edge == Edge::Down => {
                                self.lamplight.set_catalog_filter_focus(None);
                                // With no posters to go back to, Back goes on to the line.
                                if key == Key::Back && !self.catalog_has_items() {
                                    self.open_line();
                                }
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                            Key::Up if edge == Edge::Down => {
                                self.lamplight.set_catalog_filter_focus(None);
                                let active = self.active_section();
                                self.lamplight.set_bar_focus(Some(active));
                                self.invalidate(fx);
                                return Handled::Yes;
                            }
                            _ => {}
                        }
                        return Handled::Yes;
                    } else if key == Key::Up && edge == Edge::Down {
                        let elem = cx.focus.current.map(|k| k.elem).unwrap_or(0) as usize;
                        if elem < 7 {
                            let current_key = {
                                let model = self
                                    .shared
                                    .lock()
                                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                                model.catalog.filter.clone()
                            };
                            let idx = filters
                                .iter()
                                .position(|(_, k)| *k == current_key)
                                .unwrap_or(0);
                            self.lamplight.set_catalog_filter_focus(Some(idx));
                            self.invalidate(fx);
                            return Handled::Yes;
                        }
                    }
                }
                if self.page() == torbox_ui::Page::Settings
                    && edge == Edge::Down
                    && matches!(key, Key::Up | Key::Down | Key::Left | Key::Right | Key::Ok)
                {
                    let (section, row, on_sections) = self.lamplight.settings_cursor();
                    if key == Key::Ok && !on_sections {
                        let index = {
                            let model = self
                                .shared
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                            torbox_ui::settings_sections(&model)
                                .get(section)
                                .and_then(|(_, rows)| rows.get(row))
                                .map(|(idx, _)| *idx)
                        };
                        let is_clear = {
                            let model = self
                                .shared
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                            torbox_ui::settings_sections(&model)
                                .get(section)
                                .and_then(|(_, rows)| rows.get(row))
                                .is_some_and(|(_, label)| label.starts_with("Clear play history"))
                        };
                        if is_clear {
                            self.lamplight.set_clear_confirm(true);
                        } else if let Some(index) = index {
                            torbox_ui::on_action(&self.shared, index as u32);
                        }
                        self.invalidate(fx);
                        return Handled::Yes;
                    }
                    if self.lamplight.move_settings(&self.shared, key) {
                        self.invalidate(fx);
                    } else if key == Key::Up {
                        let active = self.active_section();
                        self.lamplight.set_bar_focus(Some(active));
                        self.invalidate(fx);
                    }
                    return Handled::Yes;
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
                        let before = self.page();
                        torbox_ui::on_action(&self.shared, focus.elem);
                        let after = self.page();
                        match after {
                            torbox_ui::Page::Detail => {
                                self.push_back(before, focus.elem);
                                self.section = match before {
                                    torbox_ui::Page::Movies => 1,
                                    torbox_ui::Page::Series => 2,
                                    torbox_ui::Page::Search => 4,
                                    torbox_ui::Page::Library => 3,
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
                    if self.page() == torbox_ui::Page::Detail {
                        if let Some(entry) = self.back_stack.pop() {
                            self.restore_back_entry(entry);
                            self.invalidate(fx);
                            Handled::Yes
                        } else if torbox_ui::back(&self.shared) {
                            self.section = self.active_section();
                            self.state.selected = None;
                            self.invalidate(fx);
                            Handled::Yes
                        } else {
                            Handled::No
                        }
                    } else if self.on_line_page() {
                        self.open_line();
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
            let idx = i.min(torbox_ui::SEARCH_TILES.len() - 1);
            let (row, col) = torbox_ui::search_tile_pos(idx);
            let span = torbox_ui::search_tile_span(idx);
            let target = match dir {
                Dir::Left => col
                    .checked_sub(1)
                    .and_then(|c| torbox_ui::search_tile_index(row, c)),
                Dir::Right => torbox_ui::search_tile_index(row, col + span),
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
        if matches!(
            self.page(),
            torbox_ui::Page::Movies | torbox_ui::Page::Series | torbox_ui::Page::Library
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
                    | torbox_ui::Page::Downloads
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
        let _ = self.row_count();
        FocusKey {
            entry: self.entry,
            elem: 0,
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
        self.enter_page(page);
        let p = self.entrance_painter(f.painter);
        nuvio_ui::icons::begin_batch();
        if page == torbox_ui::Page::Home {
            crate::lamplight::draw(p, &self.shared, &mut self.lamplight, self.now_ms, false);
            if crate::lamplight::chrome_visible(&self.lamplight) {
                self.lamplight.draw_top_bar(
                    cursor_p,
                    0,
                    self.lamplight.bar_focus(),
                    true,
                    self.now_ms,
                );
            }
            if self.lamplight.leave_confirm() {
                crate::lamplight::draw_leave_dialog(cursor_p, self.lamplight.leave_leave());
            }
            if self.lamplight.clear_confirm() {
                crate::lamplight::draw_clear_dialog(cursor_p, self.lamplight.clear_yes());
            }
            self.lamplight.trim_caches();
            nuvio_ui::icons::flush_batch();
            crate::pointer::draw_cursor(cursor_p);
            return;
        }
        let focus = f.cx.focus.current.map(|k| k.elem);

        // Temporary shared Lamplight shell over the old page content: valley + top bar, no
        // sidebar. The old Cabin rows stay until each screen gets its Lamplight rebuild.
        let shell_focus = self.lamplight.bar_focus();
        crate::lamplight::prepare_accent(&self.shared, page, &self.lamplight);
        self.lamplight.set_now(self.now_ms);
        let under_picture = matches!(
            page,
            torbox_ui::Page::Movies | torbox_ui::Page::Series | torbox_ui::Page::Library
        ) && self.lamplight.picture_opaque();
        crate::lamplight::draw_shell(p, under_picture);
        let content_focus = if shell_focus.is_some() { None } else { focus };

        match page {
            torbox_ui::Page::Home => {}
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
                    self.now_ms,
                )
            }
            torbox_ui::Page::Library => {
                crate::lamplight::draw_library(p, &self.shared, &mut self.lamplight, content_focus)
            }
            torbox_ui::Page::Search => {
                crate::lamplight::draw_search(p, &self.shared, &mut self.lamplight, content_focus)
            }
            torbox_ui::Page::SearchResults => {
                crate::lamplight::draw_search(p, &self.shared, &mut self.lamplight, content_focus)
            }
            torbox_ui::Page::Settings => {
                crate::lamplight::draw_settings(p, &self.shared, &mut self.lamplight)
            }
            torbox_ui::Page::TorBox => {
                crate::lamplight::draw_torbox(p, &self.shared, content_focus)
            }
            torbox_ui::Page::Downloads => {
                crate::lamplight::draw_torbox_downloads(p, &self.shared, content_focus)
            }
        }
        // Static chrome: the top bar stays put while the page content enters/exits.
        self.lamplight.draw_top_bar(
            cursor_p,
            self.active_section(),
            shell_focus,
            false,
            self.now_ms,
        );
        self.lamplight.trim_caches();
        nuvio_ui::icons::flush_batch();
        crate::pointer::draw_cursor(cursor_p);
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
    let dt_us = crate::motion::frame_dt_us(ms, last_ms);
    (Tick { ms, dt_us }, ms)
}
