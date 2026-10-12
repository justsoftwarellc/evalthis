//! The generated evals are TypeScript that Node runs directly (it strips the types
//! itself; there is no build step). That needs a recent Node, so check for it and
//! say so plainly instead of letting Node fail on a `.ts` file.

use std::process::Command;

/// First Node release that runs `.ts` files without a flag.
pub const MIN: &str = "22.18";

pub type Version = (u32, u32, u32);

/// The `node` on PATH, if there is one.
pub fn version() -> Option<Version> {
    let out = Command::new("node").arg("--version").output().ok()?;
    parse(&String::from_utf8_lossy(&out.stdout))
}

fn parse(text: &str) -> Option<Version> {
    let mut parts = text.trim().trim_start_matches('v').split('.').map(|part| part.parse::<u32>());
    Some((parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?))
}

pub fn runs_typescript((major, minor, _): Version) -> bool {
    match major {
        22 => minor >= 18,
        23 => minor >= 6,
        _ => major >= 24,
    }
}

/// Why the evals cannot run with what `version()` found.
pub fn problem(found: Option<Version>) -> String {
    match found {
        Some((major, minor, patch)) => format!("found Node {major}.{minor}.{patch}; the evals are TypeScript, which Node {MIN}+ runs directly"),
        None => format!("node is not on your PATH; get Node {MIN}+ from https://nodejs.org"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse("v22.18.0\n"), Some((22, 18, 0)));
        assert_eq!(parse("nonsense"), None);
        for (v, ok) in [((20, 19, 0), false), ((22, 17, 1), false), ((22, 18, 0), true), ((23, 5, 0), false), ((23, 6, 0), true), ((24, 0, 0), true), ((26, 11, 1), true)] {
            assert_eq!(runs_typescript(v), ok, "{v:?}");
        }
    }
}
