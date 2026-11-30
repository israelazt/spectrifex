//! What the application has to tell, with no type of any interface.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppEvent {
    /// A file cannot be played: its name and why, said for the user.
    OpenFailed { name: String, reason: String },
}
