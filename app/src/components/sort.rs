use std::cmp::Ordering;

use dioxus::prelude::*;

/// Sorted column and direction of one table: a local signal or a Ui store lens
pub struct SortState<K: 'static>(WriteSignal<(K, bool)>);

impl<K> Clone for SortState<K> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<K> Copy for SortState<K> {}
impl<K> PartialEq for SortState<K> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

pub fn use_sort<K: Copy + PartialEq + 'static>(key: K, desc: bool) -> SortState<K> {
    SortState::new(use_signal(|| (key, desc)))
}

impl<K: Copy + PartialEq + 'static> SortState<K> {
    pub fn new(state: impl Into<WriteSignal<(K, bool)>>) -> Self {
        Self(state.into())
    }

    pub fn key(&self) -> K {
        self.0.read().0
    }

    pub fn is_desc(&self) -> bool {
        self.0.read().1
    }

    /// The same column flips direction; a new one starts largest first unless `asc_first`
    pub fn click(mut self, key: K, asc_first: bool) {
        let (cur, desc) = *self.0.peek();
        self.0.set(if cur == key { (key, !desc) } else { (key, !asc_first) });
    }

    /// `ord` in ascending terms, turned to the chosen direction
    pub fn apply(&self, ord: Ordering) -> Ordering {
        if self.is_desc() { ord.reverse() } else { ord }
    }
}

/// Header cell that sorts its table by `col`
#[component]
pub fn SortTh<K: Copy + PartialEq + 'static>(
    sort: SortState<K>,
    col: K,
    #[props(default)] asc_first: bool,
    #[props(default)] class: String,
    #[props(default)] title: String,
    #[props(default)] rowspan: Option<u32>,
    children: Element,
) -> Element {
    let state = match (sort.key() == col, sort.is_desc()) {
        (false, _) => "sortable-header",
        (true, true) => "sortable-header sorted desc",
        (true, false) => "sortable-header sorted asc",
    };
    rsx! {
        th {
            class: "{class} {state}",
            title: (!title.is_empty()).then_some(title),
            rowspan,
            onclick: move |_| sort.click(col, asc_first),
            {children}
        }
    }
}
