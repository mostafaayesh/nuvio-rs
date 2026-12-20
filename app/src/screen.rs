//! Nuvio's first real screen: three focusable rows over the machine, drawn with the design
//! system's own ink.
//!
//! The v2 bundle in one crate: `NuvioHost` (the seven associated types the machine asks for),
//! `NuvioScreen` (`Machine` + `Focusable` + `Screen` — the engine drives focus through
//! `neighbour`/`place`, activation lands in `step`), and `NuvioRig` (the dispatcher's host-side
//! bundle: the real `TtfMeasure`, a null mounter's replacement, and the no-op platform legs a
//! desktop has). The content is Nuvio's own — Movies / Series / Settings — with the theme's
//! panel and ink tokens; the row inks are v2 constants until the theme pass in v3.

use nuvio_gfx::text::TtfMeasure;
use nuvio_machine::machine::{
    AppEffect, Canon, Chrome, Cx, EffectDisposition, Effects, EntryId, FocusKey, GroupId, Handled,
    Host, InlineFx, InputEvent, InputKind, InputOwner, InstanceId, Key, LogicalState, Machine,
    MachineId, ScreenEvent, ScreenId, Tick, TimerId,
};
use nuvio_machine::present::Present;
use nuvio_ui::{
    dispatch::{CxParts, Rig, Split},
    frame::Budget,
    screen::{
        At, AxisMask, Dir, DrawFrame, EdgeRule, ElemKind, Focusable, GroupKind, GroupSpec, Mounter,
        Placed, RenderStrategy, ReturnState, Screen, ScreenArg, Seat, Step,
    },
    theme, Rect,
};
use std::borrow::Cow;
use std::ffi::CString;

/// The rows, in order. The content Nuvio will grow into: the JS app's three doors.
const ROWS: [&str; 3] = ["Movies", "Series", "Settings"];
const GROUP: GroupId = GroupId(0);

/// The panel geometry (canvas space, 1920x1080): the v1 panel, now with content in it.
const PANEL: Rect = Rect::new(510.0, 300.0, 900.0, 480.0);
const ROW_X: f32 = 560.0;
const ROW_Y0: f32 = 430.0;
const ROW_W: f32 = 800.0;
const ROW_H: f32 = 88.0;
const ROW_PITCH: f32 = 110.0;

fn row_rect(i: u32) -> Rect {
    Rect::new(ROW_X, ROW_Y0 + i as f32 * ROW_PITCH, ROW_W, ROW_H)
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

/// No effects yet: v2's screen changes its own state and asks the adapters for nothing.
#[derive(Clone, Copy, Debug)]
pub enum NuvioFx {}

impl AppEffect for NuvioFx {
    type Inline = Self;
    type ExternalFx = Self;
    fn route(self) -> EffectDisposition<Self, Self> {
        match self {}
    }
}

/// No messages yet.
#[derive(Clone, Copy, Debug)]
pub enum NuvioMsg {}

/// The published read side — the v2 stand-in for a store's view: what the screen selected.
/// Nothing reads it yet (the screen's own state carries the selection until the store lands);
/// the shape mirrors the fixture's so v3's store drops in without a rewiring.
#[allow(dead_code)]
pub struct NuvioView {
    pub selected: Option<u32>,
    pub gen: u32,
}

#[derive(Clone, Copy)]
pub struct NuvioViews<'a> {
    #[allow(dead_code)]
    pub view: &'a NuvioView,
}

impl LogicalState for NuvioArg {
    fn write(&self, w: &mut Canon) {
        w.u32(0);
    }
    fn probe(&self, out: &mut String) {
        out.push_str("nuvio_arg");
    }
}

#[derive(Default)]
pub struct NuvioInit;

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
    type Views<'a> = NuvioViews<'a>;
    type Init = NuvioInit;
    type Memory = ();
}

// ---------------------------------------------------------------------------------------------
// the screen
// ---------------------------------------------------------------------------------------------

/// The screen's logical state: what it heard, and what it selected.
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
}

impl NuvioScreen {
    pub fn new(entry: EntryId) -> Self {
        Self {
            entry,
            state: NuvioState::default(),
        }
    }
}

impl Machine<NuvioHost> for NuvioScreen {
    type Ev = ScreenEvent<NuvioHost>;

    fn step(
        &mut self,
        ev: &Self::Ev,
        cx: &Cx<'_, NuvioHost>,
        _fx: &mut Effects<'_, NuvioHost>,
    ) -> Handled {
        match ev {
            // The press machine delivers the activation; the raw Ok edge lands here too when the
            // press did not take it. Both select the focused row.
            ScreenEvent::Activate(elem) => {
                self.state.keys += 1;
                self.state.selected = Some(*elem);
                Handled::Yes
            }
            ScreenEvent::Input(InputEvent {
                kind: InputKind::Key { key: Key::Ok, .. },
                ..
            }) => {
                if let Some(focus) = cx.focus.current {
                    self.state.keys += 1;
                    self.state.selected = Some(focus.elem);
                    return Handled::Yes;
                }
                Handled::No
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
            len: ROWS.len(),
            elem: ElemKind::Card,
        });
    }

    fn group_of(&self, key: &u32, _cx: &Cx<'_, NuvioHost>) -> Option<GroupId> {
        ((*key as usize) < ROWS.len()).then_some(GROUP)
    }

    fn neighbour(&self, key: FocusKey<u32>, dir: Dir, _cx: &Cx<'_, NuvioHost>) -> Step<u32> {
        let i = key.elem as usize;
        match dir {
            Dir::Up if i > 0 => Step::Move(FocusKey {
                entry: key.entry,
                elem: key.elem - 1,
            }),
            Dir::Down if i + 1 < ROWS.len() => Step::Move(FocusKey {
                entry: key.entry,
                elem: key.elem + 1,
            }),
            _ => Step::Edge,
        }
    }

    fn place(&self, key: &u32, _cx: &Cx<'_, NuvioHost>, _at: At) -> Option<Placed> {
        if (*key as usize) < ROWS.len() {
            let r = row_rect(*key);
            Some(Placed {
                rect: r,
                rest_rect: r,
                clip: Rect::FULL,
                index: Some(*key),
            })
        } else {
            None
        }
    }

    fn reconcile(&self, want: FocusKey<u32>, _cx: &Cx<'_, NuvioHost>) -> FocusKey<u32> {
        FocusKey {
            entry: want.entry,
            elem: want.elem.min((ROWS.len() - 1) as u32),
        }
    }

    fn seat(&self, _g: GroupId, from: Placed, _cx: &Cx<'_, NuvioHost>) -> FocusKey<u32> {
        let i = ((from.rect.y - ROW_Y0) / ROW_PITCH).floor().max(0.0) as u32;
        FocusKey {
            entry: self.entry,
            elem: i.min((ROWS.len() - 1) as u32),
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
        let focus = f.cx.focus.current.map(|k| k.elem);

        // The panel, in the theme's own panel inks.
        p.rect(PANEL, 24.0, theme::PANEL_TOP, theme::PANEL_BOT, 0.0);

        // The heading.
        if let Ok(heading) = CString::new("Nuvio") {
            p.text(
                heading.as_ptr(),
                PANEL.x + PANEL.w * 0.5,
                PANEL.y + 36.0,
                56,
                theme::TEXT_PRIMARY,
                1,
                1,
            );
        }

        // The rows: a lift under the focused one, the focus ring over it, the label in the
        // theme's primary/secondary ink.
        for (i, label) in ROWS.iter().enumerate() {
            let r = row_rect(i as u32);
            let focused = focus == Some(i as u32);
            let bg = if focused {
                [0.145, 0.176, 0.243, 1.0]
            } else {
                [0.086, 0.106, 0.153, 1.0]
            };
            p.rect(r, 14.0, bg, bg, if focused { 1.0 } else { 0.0 });
            if let Ok(s) = CString::new(*label) {
                p.text(
                    s.as_ptr(),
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
            }
            if focused {
                p.rring(r, 14.0, 3.0, theme::ACCENT);
            }
        }

        // What the last activation selected.
        if let Some(sel) = self.state.selected.filter(|i| (*i as usize) < ROWS.len()) {
            if let Ok(s) = CString::new(format!("selected: {}", ROWS[sel as usize])) {
                p.text(
                    s.as_ptr(),
                    PANEL.x + PANEL.w * 0.5,
                    PANEL.y + PANEL.h - 56.0,
                    24,
                    theme::TEXT_TERTIARY,
                    1,
                    0,
                );
            }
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

// ---------------------------------------------------------------------------------------------
// the rig
// ---------------------------------------------------------------------------------------------

/// The mounter: every argument mounts the one screen.
pub struct NuvioMounter;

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
            InputOwner::Entry(e) => e,
            _ => EntryId(0),
        };
        Box::new(NuvioScreen::new(entry))
    }
}

/// The dispatcher's host-side bundle: the real font measure, the published view, and the no-op
/// platform legs a desktop has (no LS2 bus, no opaque region, no storage helper).
pub struct NuvioRig {
    mounter: NuvioMounter,
    view: NuvioView,
    measure: TtfMeasure,
    start: std::time::Instant,
}

impl NuvioRig {
    pub fn new() -> Self {
        Self {
            mounter: NuvioMounter,
            view: NuvioView {
                selected: None,
                gen: 0,
            },
            measure: TtfMeasure,
            start: std::time::Instant::now(),
        }
    }
}

impl Rig<NuvioHost> for NuvioRig {
    fn split(&mut self) -> Split<'_, NuvioHost> {
        Split {
            mounter: &mut self.mounter,
            views: NuvioViews { view: &self.view },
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

    /// The presentation the draw walk folds into the painter's alpha. The default reads the nav
    /// stack's transition state — which starts the appear ramp at ZERO, so a first frame draws
    /// invisible and a static screen never repaints. v2's screen has no entrance of its own: it
    /// stands at full alpha, exactly as the fixture rig does. v3's transitions will drive this.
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
