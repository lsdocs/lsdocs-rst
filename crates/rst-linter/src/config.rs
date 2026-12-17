//! `rst-linter.toml`.

use std::collections::BTreeMap;

use globset::{Glob, GlobSetBuilder};

use crate::Severity;
use crate::rules::KNOWN;

/// One rule's settings.
#[derive(Debug, Clone, PartialEq)]
struct RuleConfig {
    enabled: bool,
    severity: Option<Severity>,
    options: toml::Table,
}

/// Linter settings, as read from `rst-linter.toml` files.
///
/// The default turns every rule on at its own severity.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Config {
    rules: BTreeMap<String, RuleConfig>,
    exclude: Option<Vec<String>>,
}

/// Options of a rule the config says nothing about.
static NO_OPTIONS: std::sync::LazyLock<toml::Table> = std::sync::LazyLock::new(toml::Table::new);

impl Config {
    /// Reads a config file's text. Returns the config and the problems
    /// found in it (unknown keys and rules, values of the wrong type),
    /// which are skipped; fails only on text that isn't TOML.
    pub fn from_toml(text: &str) -> Result<(Config, Vec<String>), String> {
        let table: toml::Table = text.parse().map_err(|e| format!("{e}"))?;
        let mut config = Config::default();
        let mut problems = Vec::new();
        for (key, value) in table {
            match (key.as_str(), value) {
                ("rules", toml::Value::Table(rules)) => {
                    for (name, value) in rules {
                        if !KNOWN.contains(&name.as_str()) {
                            problems.push(format!("unknown rule `{name}`"));
                            continue;
                        }
                        match rule_config(&name, value) {
                            Ok(rule) => {
                                config.rules.insert(name, rule);
                            }
                            Err(problem) => problems.push(problem),
                        }
                    }
                }
                ("exclude", toml::Value::Array(globs)) => {
                    let mut list = Vec::new();
                    for glob in globs {
                        match glob {
                            toml::Value::String(g) if Glob::new(&g).is_ok() => list.push(g),
                            other => problems.push(format!("`exclude`: `{other}` is not a glob")),
                        }
                    }
                    config.exclude = Some(list);
                }
                ("rules" | "exclude", _) => {
                    problems.push(format!("`{key}` has the wrong type"));
                }
                _ => problems.push(format!("unknown key `{key}`")),
            }
        }
        Ok((config, problems))
    }

    /// This config with `nearer`'s settings on top: each rule `nearer`
    /// names, and its `exclude` if it has one, replace this one's.
    pub fn overlay(&self, nearer: &Config) -> Config {
        let mut out = self.clone();
        for (name, rule) in &nearer.rules {
            out.rules.insert(name.clone(), rule.clone());
        }
        if nearer.exclude.is_some() {
            out.exclude.clone_from(&nearer.exclude);
        }
        out
    }

    /// Whether `relative_path` (relative to the config's directory, `/`
    /// separators) matches an `exclude` glob.
    pub fn excluded(&self, relative_path: &str) -> bool {
        let mut set = GlobSetBuilder::new();
        for glob in self.exclude.iter().flatten() {
            if let Ok(glob) = Glob::new(glob) {
                set.add(glob);
            }
        }
        set.build().is_ok_and(|set| set.is_match(relative_path))
    }

    /// Whether rule `name` runs.
    pub fn enabled(&self, name: &str) -> bool {
        self.rules.get(name).is_none_or(|r| r.enabled)
    }

    /// The severity the config gives rule `name`, if any.
    pub fn severity(&self, name: &str) -> Option<Severity> {
        self.rules.get(name).and_then(|r| r.severity)
    }

    /// Rule `name`'s own options (e.g. `max` for `line-length`).
    pub fn options(&self, name: &str) -> &toml::Table {
        self.rules.get(name).map_or(&NO_OPTIONS, |r| &r.options)
    }
}

/// The rules' options: rule, option, and whether a value is valid.
#[allow(clippy::type_complexity)]
static OPTIONS: &[(&str, &str, fn(&toml::Value) -> bool)] = &[("line-length", "max", |v| {
    v.as_integer().is_some_and(|n| n > 0)
})];

/// A rule's entry: `true`, `false`, or a table with an optional
/// `severity` and the rule's options.
fn rule_config(name: &str, value: toml::Value) -> Result<RuleConfig, String> {
    match value {
        toml::Value::Boolean(enabled) => Ok(RuleConfig {
            enabled,
            severity: None,
            options: toml::Table::new(),
        }),
        toml::Value::Table(mut options) => {
            let severity = match options.remove("severity") {
                None => None,
                Some(v) => Some(
                    v.try_into::<Severity>()
                        .map_err(|_| format!("rule `{name}`: unknown severity"))?,
                ),
            };
            for (key, value) in &options {
                match OPTIONS.iter().find(|(r, k, _)| *r == name && k == key) {
                    None => return Err(format!("rule `{name}`: unknown option `{key}`")),
                    Some((_, _, valid)) if !valid(value) => {
                        return Err(format!(
                            "rule `{name}`: option `{key}` has the wrong type or value"
                        ));
                    }
                    Some(_) => {}
                }
            }
            Ok(RuleConfig {
                enabled: true,
                severity,
                options,
            })
        }
        _ => Err(format!("rule `{name}` must be true, false or a table")),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn defaults_enable_every_rule() {
        let config = Config::default();
        for rule in crate::rules::RULES {
            assert!(config.enabled(rule.name()), "{}", rule.name());
        }
        assert!(config.enabled("line-length"));
    }

    #[test]
    fn unknown_rule_is_reported() {
        let (_, problems) = Config::from_toml("[rules]\nline-lenght = false\n").unwrap();
        assert!(
            problems.iter().any(|p| p.contains("line-lenght")),
            "{problems:?}"
        );
        let (_, problems) = Config::from_toml("[rules]\nline-length = 3\n").unwrap();
        assert!(
            problems.iter().any(|p| p.contains("line-length")),
            "{problems:?}"
        );
        let (_, problems) = Config::from_toml("rulez = 1\n").unwrap();
        assert!(problems.iter().any(|p| p.contains("rulez")), "{problems:?}");
        assert!(Config::from_toml("[rules\n").is_err());
    }

    #[test]
    fn unknown_rule_options_are_reported() {
        let (_, problems) = Config::from_toml("[rules.crlf]\nsevrity = \"hint\"\n").unwrap();
        assert!(
            problems.iter().any(|p| p.contains("sevrity")),
            "{problems:?}"
        );
        let (_, problems) = Config::from_toml("[rules.line-length]\nmax = \"20\"\n").unwrap();
        assert!(problems.iter().any(|p| p.contains("max")), "{problems:?}");
        let (_, problems) = Config::from_toml("[rules.line-length]\nmax = 100\n").unwrap();
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn nearer_config_overrides_per_key() {
        let (root, _) = Config::from_toml(
            "exclude = [\"a/**\"]\n[rules]\nline-length = { max = 100 }\ndefault-role = false\n",
        )
        .unwrap();
        let (near, _) =
            Config::from_toml("exclude = [\"b/**\"]\n[rules]\nline-length = { max = 120 }\n")
                .unwrap();
        let both = root.overlay(&near);
        assert_eq!(
            both.options("line-length").get("max"),
            Some(&toml::Value::Integer(120))
        );
        assert!(!both.enabled("default-role"));
        assert!(both.excluded("b/x.rst"));
        assert!(!both.excluded("a/x.rst"));
    }

    #[test]
    fn severity_override() {
        let (config, problems) =
            Config::from_toml("[rules]\ncrlf = { severity = \"hint\" }\n").unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(config.severity("crlf"), Some(crate::Severity::Hint));
    }
}
