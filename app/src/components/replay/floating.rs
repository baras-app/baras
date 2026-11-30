//! Boxes that float over the map and can be dragged around it

use dioxus::prelude::*;

pub(super) const WRAP_ID: &str = "replay-canvas-wrap";

#[derive(Clone, Copy, PartialEq)]
pub(super) enum FloatBox {
    /// The focus box of an entity from the left column of cards
    FocusLeft,
    /// The same for the right column: each side keeps its own place
    FocusRight,
    MeterDps,
    MeterHps,
    MeterDtps,
    MeterHtps,
    Timers,
}

type Spot = Option<(f64, f64)>;

/// Where each box was dragged to, in pixels from the map's top left; None is
/// its default corner. Kept for the session, across encounters.
static FOCUS_LEFT_AT: GlobalSignal<Spot> = Signal::global(|| None);
static FOCUS_RIGHT_AT: GlobalSignal<Spot> = Signal::global(|| None);
static DPS_AT: GlobalSignal<Spot> = Signal::global(|| None);
static HPS_AT: GlobalSignal<Spot> = Signal::global(|| None);
static DTPS_AT: GlobalSignal<Spot> = Signal::global(|| None);
static HTPS_AT: GlobalSignal<Spot> = Signal::global(|| None);
static TIMERS_AT: GlobalSignal<Spot> = Signal::global(|| None);
/// The box being dragged and where in it the pointer holds it
static DRAG: GlobalSignal<Option<(FloatBox, f64, f64)>> = Signal::global(|| None);

impl FloatBox {
    fn id(self) -> &'static str {
        match self {
            Self::FocusLeft => "replay-float-focus-left",
            Self::FocusRight => "replay-float-focus-right",
            Self::MeterDps => "replay-float-dps",
            Self::MeterHps => "replay-float-hps",
            Self::MeterDtps => "replay-float-dtps",
            Self::MeterHtps => "replay-float-htps",
            Self::Timers => "replay-float-timers",
        }
    }

    fn at(self) -> &'static GlobalSignal<Spot> {
        match self {
            Self::FocusLeft => &FOCUS_LEFT_AT,
            Self::FocusRight => &FOCUS_RIGHT_AT,
            Self::MeterDps => &DPS_AT,
            Self::MeterHps => &HPS_AT,
            Self::MeterDtps => &DTPS_AT,
            Self::MeterHtps => &HTPS_AT,
            Self::Timers => &TIMERS_AT,
        }
    }
}

fn rect_of(id: &str) -> Option<web_sys::DomRect> {
    let element = web_sys::window()?.document()?.get_element_by_id(id)?;
    Some(element.get_bounding_client_rect())
}

/// Moves the box being dragged under the pointer, kept inside the map
pub(super) fn drag_to(client_x: f64, client_y: f64) {
    let Some((which, grab_x, grab_y)) = *DRAG.peek() else {
        return;
    };
    let (Some(wrap), Some(rect)) = (rect_of(WRAP_ID), rect_of(which.id())) else {
        return;
    };
    let x = (client_x - grab_x - wrap.left()).clamp(0.0, (wrap.width() - rect.width()).max(0.0));
    let y = (client_y - grab_y - wrap.top()).clamp(0.0, (wrap.height() - rect.height()).max(0.0));
    *which.at().write() = Some((x, y));
}

pub(super) fn end_drag() {
    if DRAG.peek().is_some() {
        *DRAG.write() = None;
    }
}

/// A box over the map, dragged by any part of it that is not a control
#[component]
pub(super) fn Floating(which: FloatBox, class: String, children: Element) -> Element {
    let at = which.at();
    // Kept inside the map when it got smaller than where the box was left:
    // fully across (its width is known to the stylesheet), and by its top edge
    // down (the map clips what hangs below)
    let style = at()
        .map(|(x, y)| {
            format!(
                "left: clamp(0px, {x:.0}px, calc(100% - var(--float-w) * var(--replay-ui))); \
                 top: clamp(0px, {y:.0}px, calc(100% - 60px)); right: auto; bottom: auto;"
            )
        })
        .unwrap_or_default();

    rsx! {
        div {
            id: which.id(),
            class: "replay-float {class}",
            class: if DRAG().is_some_and(|(dragged, ..)| dragged == which) { "dragging" },
            style,
            onmousedown: move |e| {
                // No text selection while dragging
                e.prevent_default();
                let at = e.client_coordinates();
                if let Some(rect) = rect_of(which.id()) {
                    *DRAG.write() = Some((which, at.x - rect.left(), at.y - rect.top()));
                }
            },
            // Scaled as a whole with the size chosen for the map
            div { class: "replay-float-body", {children} }
        }
    }
}
