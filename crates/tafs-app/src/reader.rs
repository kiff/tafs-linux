//! What a screen reader is told, said in one place. GTK 4.14 announces through the window's own
//! accessibility context, and only GTK's AT-SPI context can speak: where no screen-reader bus runs,
//! GTK gives a widget a context that has no announcement at all, and `announce` calls it anyway and
//! the app stops. So a line is said only where a reader can hear it, and nothing is lost elsewhere:
//! nobody is there to hear it.

use gtk::prelude::*;

/// The context GTK gives a widget when a screen-reader bus is there, and the only one that speaks.
const SPEAKS: &str = "GtkAtSpiContext";

/// Whether a widget whose accessibility context is of this type can have a line said.
fn can_say(context: &str) -> bool {
    context == SPEAKS
}

/// Says `words` to a screen reader through `to`, a widget the reader already knows, where one can
/// hear it; where none can, nothing is said.
pub fn say(
    to: &impl IsA<gtk::Accessible>,
    words: &str,
    priority: gtk::AccessibleAnnouncementPriority,
) {
    if can_say(to.at_context().type_().name()) {
        to.announce(words, priority);
    }
}

#[cfg(test)]
mod tests {
    use super::can_say;

    /// Attack: a line said where no screen-reader bus runs, which stops the app. Only GTK's AT-SPI
    /// context speaks; its fallback, and any other, says nothing.
    #[test]
    fn a_line_is_said_only_where_a_reader_can_hear_it() {
        assert!(can_say("GtkAtSpiContext"));
        for none in ["GtkTestATContext", "GtkATContext", "", "gtkatspicontext"] {
            assert!(!can_say(none), "{none}");
        }
    }

    /// Every line said to a screen reader goes through `say`, so none can stop the app.
    #[test]
    fn nothing_is_announced_but_through_say() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("reader.rs") {
                let src = std::fs::read_to_string(&path).unwrap();
                let code = src.split("#[cfg(test)]").next().unwrap_or_default();
                if code.contains(".announce(") {
                    found.push(path.file_name().unwrap().to_string_lossy().into_owned());
                }
            }
        }
        assert!(found.is_empty(), "announced around reader::say: {found:?}");
    }
}
