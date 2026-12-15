//! A player's name with their item rating after it, muted: `Krysa Zava (343)`.
//! The rating is the one logged at the start of the pull being viewed, so a
//! view provides the pull's map ([`provide_item_ratings`]) or passes `rating`.

use std::collections::HashMap;

use dioxus::prelude::*;

use crate::display::show_item_rating;

/// Player name → item rating on one pull
#[derive(Clone, PartialEq, Default)]
pub struct ItemRatings(pub HashMap<String, u16>);

/// Provide the ratings `f` builds to every `PlayerName` below; `f` reruns when
/// a signal it reads changes, so the map follows the pull being viewed
pub fn provide_item_ratings(f: impl FnMut() -> ItemRatings + 'static) -> Memo<ItemRatings> {
    let ratings = use_memo(f);
    use_context_provider(|| ratings)
}

#[component]
pub fn PlayerName(name: String, #[props(default)] rating: Option<u16>) -> Element {
    let rating = show_item_rating()
        .then(|| {
            rating.or_else(|| try_consume_context::<Memo<ItemRatings>>().and_then(|r| r.read().0.get(&name).copied()))
        })
        .flatten();
    // One inline box, so a flex parent keeps the name and rating together
    rsx! {
        span {
            "{name}"
            if let Some(r) = rating {
                span { class: "text-muted text-xs", " ({r})" }
            }
        }
    }
}
