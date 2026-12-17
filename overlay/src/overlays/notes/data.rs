//! What the service sends to the notes overlay

/// Data sent from service to notes overlay
#[derive(Debug, Clone, Default)]
pub struct NotesData {
    /// The notes text (Markdown format)
    pub text: String,
    /// Boss/encounter name for the header
    pub boss_name: String,
}
