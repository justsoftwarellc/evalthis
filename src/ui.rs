//! Terminal styling. Colors only when stdout is a terminal that wants them, so
//! piped output and logs stay plain text.

use std::io::IsTerminal;
use std::path::Path;
use std::sync::OnceLock;

pub fn styled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::io::stdout().is_terminal()
            && std::env::var_os("NO_COLOR").is_none()
            && std::env::var("TERM").map_or(true, |term| term != "dumb")
    })
}

fn paint(code: &str, text: &str) -> String {
    if styled() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

pub fn bold(text: &str) -> String {
    paint("1", text)
}
pub fn dim(text: &str) -> String {
    paint("2", text)
}
pub fn green(text: &str) -> String {
    paint("32", text)
}
pub fn yellow(text: &str) -> String {
    paint("33", text)
}
pub fn cyan(text: &str) -> String {
    paint("36", text)
}

/// A path as the user would type it: no leading `./`.
pub fn path(p: &Path) -> String {
    let text = p.display().to_string();
    text.strip_prefix("./").unwrap_or(&text).to_string()
}
