//! Finding the `rst-linter.toml` files that apply to a document.

use std::path::{Path, PathBuf};

use crate::Config;

/// The config file name.
pub const CONFIG_FILE: &str = "rst-linter.toml";

/// The config that applies to a document, and where it came from.
#[derive(Debug, Clone, Default)]
pub struct Discovered {
    /// The files' settings, the nearest on top.
    pub config: Config,
    /// The config files read, outermost first.
    pub files: Vec<PathBuf>,
    /// Problems in them, each prefixed with its file.
    pub problems: Vec<String>,
    /// Where the lookup stopped: `exclude` globs match paths relative to
    /// this directory.
    pub root: PathBuf,
}

/// Finds the config for `file`: every `rst-linter.toml` from `file`'s
/// directory up to `root` (when given), else up to the nearest
/// directory holding `.git` (when `stop_at_git`), else up to the
/// filesystem root, overlaid outermost first. Fails on a file that can't
/// be read or isn't TOML.
pub fn config_for(
    file: &Path,
    stop_at_git: bool,
    root: Option<&Path>,
) -> Result<Discovered, String> {
    let mut dirs = Vec::new();
    let mut dir = file.parent();
    while let Some(d) = dir {
        dirs.push(d.to_path_buf());
        let at_root = root.is_some_and(|r| d == r);
        if at_root || (root.is_none() && stop_at_git && d.join(".git").exists()) {
            break;
        }
        dir = d.parent();
    }
    let mut out = Discovered {
        root: dirs.last().cloned().unwrap_or_default(),
        ..Discovered::default()
    };
    for d in dirs.iter().rev() {
        let path = d.join(CONFIG_FILE);
        if !path.is_file() {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (config, problems) =
            Config::from_toml(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        out.config = out.config.overlay(&config);
        out.problems.extend(
            problems
                .into_iter()
                .map(|p| format!("{}: {p}", path.display())),
        );
        out.files.push(path);
    }
    Ok(out)
}
