//! Frontend state. The backend owns every fact that outlives the window; the stores here
//! only mirror it (written from backend events) or hold UI-only state.

mod events;
mod session;
pub mod ui;

pub use events::use_backend_events;
pub use session::{Session, use_session, use_session_provider};

/// The UI-only state, shared by every page
pub type Ui = dioxus::prelude::Store<ui::UiSessionState>;
