//! The look of the whole app. Components only refer to class names, and the
//! colours, spacing and so on are defined once in `theme.css`.

const CSS: &str = include_str!("theme.css");

/// Goes in the page's head, so that the first frame is already styled.
pub fn head() -> String {
    format!("<style>{CSS}</style>")
}
