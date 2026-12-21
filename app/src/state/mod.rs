//! Frontend state. The backend owns every fact that outlives the window; the stores here
//! only mirror it (written from backend events) or hold UI-only state.

mod events;
mod session;

pub use events::use_backend_events;
pub use session::{Session, use_session, use_session_provider};
