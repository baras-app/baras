//! Tooltips for lists that are scanned with the mouse: an element with `data-hint` shows that text beside the
//! enclosing `data-hints` container, so it never covers the next rows. The first one waits like a browser's own
//! tooltip; while one is open, and shortly after, the next opens at once.

use std::{cell::RefCell, rc::Rc};

use dioxus::core::{Runtime, current_scope_id};
use dioxus::prelude::*;
use gloo_timers::callback::Timeout;
use wasm_bindgen::{JsCast, prelude::*};
use web_sys::{Element as DomElement, Event, MouseEvent};

const DELAY_MS: u32 = 500;
/// Bridges the gaps between two elements
const WARM_MS: f64 = 300.0;

#[derive(Clone, PartialEq)]
struct Hint {
    text: String,
    /// Hung from its top, or stood on its bottom in the lower half of the window, so it stays inside
    style: String,
}

impl Hint {
    fn of(el: &DomElement) -> Option<Self> {
        let text = el.get_attribute("data-hint").filter(|t| !t.is_empty())?;
        let list = el.closest("[data-hints]").ok()??.get_bounding_client_rect();
        let rect = el.get_bounding_client_rect();
        let height = web_sys::window()?.inner_height().ok()?.as_f64()?;
        // Both edges every time: Dioxus keeps an old style property the new value leaves out
        let edge = if rect.top() < height / 2.0 {
            format!("top: {}px; bottom: auto", rect.top())
        } else {
            format!("top: auto; bottom: {}px", height - rect.bottom())
        };
        Some(Self {
            text,
            style: format!("left: {}px; {edge};", list.right()),
        })
    }
}

#[derive(Default)]
struct Pointer {
    over: Option<DomElement>,
    opening: Option<Timeout>,
    closed_at: f64,
}

impl Pointer {
    fn close(&mut self, mut shown: Signal<Option<Hint>>) {
        self.opening = None;
        if shown.peek().is_some() {
            shown.set(None);
            self.closed_at = js_sys::Date::now();
        }
    }

    fn enter(&mut self, el: Option<DomElement>, mut shown: Signal<Option<Hint>>) {
        if el == self.over {
            return;
        }
        self.opening = None;
        self.over = el;
        let Some((el, hint)) = self.over.clone().and_then(|el| Hint::of(&el).map(|hint| (el, hint))) else {
            self.close(shown);
            return;
        };
        if shown.peek().is_some() || js_sys::Date::now() - self.closed_at < WARM_MS {
            shown.set(Some(hint));
            return;
        }
        let (runtime, scope) = (Runtime::current(), current_scope_id());
        self.opening = Some(Timeout::new(DELAY_MS, move || {
            runtime.in_scope(scope, || shown.set(Hint::of(&el)));
        }));
    }

    fn follow(&self, mut shown: Signal<Option<Hint>>) {
        if shown.peek().is_some() {
            let moved = self.over.as_ref().and_then(Hint::of);
            if *shown.peek() != moved {
                shown.set(moved);
            }
        }
    }
}

/// Mounted once, at the root: a fixed box inside a container can be clipped by it
#[component]
pub fn HoverHintHost() -> Element {
    let shown = use_signal(|| None::<Hint>);
    use_hook(move || {
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let (runtime, scope) = (Runtime::current(), current_scope_id());
        let pointer = Rc::new(RefCell::new(Pointer::default()));
        let listen = |event: &str, capture: bool, run: Box<dyn Fn(&mut Pointer, Event)>| {
            let (runtime, pointer) = (runtime.clone(), pointer.clone());
            let closure = Closure::<dyn Fn(Event)>::new(move |e: Event| {
                runtime.in_scope(scope, || run(&mut pointer.borrow_mut(), e));
            });
            let f = closure.as_ref().unchecked_ref();
            let _ = document.add_event_listener_with_callback_and_bool(event, f, capture);
            closure.forget();
        };
        listen(
            "mouseover",
            false,
            Box::new(move |p, e| {
                let target = e.target().and_then(|t| t.dyn_into::<DomElement>().ok());
                p.enter(
                    target.and_then(|t| t.closest("[data-hints] [data-hint]").ok().flatten()),
                    shown,
                );
            }),
        );
        // Left the window
        listen(
            "mouseout",
            false,
            Box::new(move |p, e| {
                if e.dyn_ref::<MouseEvent>().is_some_and(|e| e.related_target().is_none()) {
                    p.enter(None, shown);
                }
            }),
        );
        // Out of the way of what was clicked, until the mouse reaches another element
        listen("mousedown", true, Box::new(move |p, _| p.close(shown)));
        listen("keydown", true, Box::new(move |p, _| p.close(shown)));
        // Scroll events don't bubble. The hint follows its element until the mouse is over the next one
        listen("scroll", true, Box::new(move |p, _| p.follow(shown)));
    });

    let Some(hint) = shown() else { return rsx! {} };
    rsx! {
        div { class: "hover-hint", role: "tooltip", style: "{hint.style}", "{hint.text}" }
    }
}
