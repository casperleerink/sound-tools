//! What the composer prefers of a tool on this machine, such as how its view shows a part: its
//! `preferences`, kept in a file outside every project. No record holds them, so a piece sounds
//! and opens the same everywhere, and nothing undoes them.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::tools::{Choice, Field, Named, Unit};

/// A preference as its tool declares it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Preference {
    Choice {
        options: Vec<Choice>,
        default: Choice,
        label: Option<String>,
    },
    Boolean {
        default: bool,
        label: Option<String>,
    },
    Number {
        min: f64,
        max: f64,
        #[serde(default)]
        integer: bool,
        /// `min` when left out.
        default: Option<f64>,
        unit: Option<Unit>,
        label: Option<String>,
    },
    Text {
        default: Option<String>,
        label: Option<String>,
    },
}

impl Preference {
    /// The field it is, whose check and default a record's field of its kind has.
    fn field(&self) -> Field {
        match self.clone() {
            Self::Choice {
                options,
                default,
                label,
            } => Field::Choice {
                options,
                default,
                label,
            },
            Self::Boolean { default, label } => Field::Boolean { default, label },
            Self::Number {
                min,
                max,
                integer,
                default,
                unit,
                label,
            } => Field::Number {
                min,
                max,
                integer,
                default,
                unit,
                label,
            },
            Self::Text { default, label } => Field::Text { default, label },
        }
    }

    /// What Settings calls it: its label, else its name in words.
    pub fn label(&self, name: &str) -> String {
        let (Self::Choice { label, .. }
        | Self::Boolean { label, .. }
        | Self::Number { label, .. }
        | Self::Text { label, .. }) = self;
        label
            .clone()
            .unwrap_or_else(|| sound_core::facts::words(name))
    }

    pub fn default_value(&self) -> Value {
        self.field().default_value()
    }

    /// Whether it takes `value`, else why not.
    pub fn check(&self, value: &Value) -> Result<(), String> {
        self.field().check(value, "the value")
    }
}

impl Choice {
    /// How Settings shows the option.
    pub fn shown(&self) -> String {
        match self {
            Self::Number(_) => self.to_string(),
            Self::Word(word) => word.clone(),
        }
    }

    pub fn value(&self) -> Value {
        self.to_value()
    }
}

/// Each default is a value of its preference. `preferences.` starts the path of each.
pub(crate) fn check_defaults(declared: &Named<Preference>) -> Result<(), String> {
    for (name, preference) in &declared.0 {
        let at = format!("preferences.{name}.default");
        preference.field().check(&preference.default_value(), &at)?;
    }
    Ok(())
}

/// The preferences of one tool, in the order its code gives them.
#[derive(Debug, Clone, PartialEq)]
pub struct Declared {
    pub tool: String,
    pub title: String,
    pub preferences: Vec<(String, Preference)>,
}

/// What the composer chose, by tool and by preference. A choice left out is at its default.
type Chosen = BTreeMap<String, Map<String, Value>>;

#[derive(Debug)]
pub enum PreferencesError {
    /// No preference of the tool has that name, or it takes no such value.
    Refused(String),
    Read {
        path: PathBuf,
        error: String,
    },
    Write {
        path: PathBuf,
        error: std::io::Error,
    },
}

impl fmt::Display for PreferencesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(why) => formatter.write_str(why),
            Self::Read { path, error } => write!(
                formatter,
                "the preferences in {} could not be read: {error}",
                path.display()
            ),
            Self::Write { path, error } => write!(
                formatter,
                "the preferences could not be kept in {}: {error}",
                path.display()
            ),
        }
    }
}

impl std::error::Error for PreferencesError {}

/// The composer's preferences of every tool on this machine.
#[derive(Debug, Default)]
pub struct Preferences {
    chosen: Chosen,
    /// Where they are kept. Without one they last as long as the window.
    file: Option<PathBuf>,
}

impl Preferences {
    /// The preferences kept in `file`, where each change is kept. A file that does not read
    /// comes with why: every preference is then at its default, and no change is kept until it
    /// reads, so it is never written over.
    pub fn open(file: PathBuf) -> (Self, Option<PreferencesError>) {
        let (chosen, error) = match read(&file) {
            Ok(chosen) => (chosen, None),
            Err(error) => (Chosen::new(), Some(error)),
        };
        let file = Some(file);
        (Self { chosen, file }, error)
    }

    /// Every preference of `declared` as the composer chose it, else at its default: also one
    /// the file holds that its preference no longer takes, such as an option that is gone.
    pub fn values(&self, declared: &Declared) -> Map<String, Value> {
        let chosen = self.chosen.get(&declared.tool);
        let value = |name: &str, preference: &Preference| {
            let chosen = chosen.and_then(|chosen| chosen.get(name));
            let chosen = chosen.filter(|value| preference.check(value).is_ok());
            chosen
                .cloned()
                .unwrap_or_else(|| preference.default_value())
        };
        (declared.preferences.iter())
            .map(|(name, preference)| (name.clone(), value(name, preference)))
            .collect()
    }

    /// What the composer chose, by tool: only what is not at its default, or no longer declared.
    pub fn chosen(&self) -> &BTreeMap<String, Map<String, Value>> {
        &self.chosen
    }

    /// The composer prefers `value` for the preference `name` of `declared`. On the file as it
    /// is now: another window may have changed another one since this one read it.
    pub fn set(
        &mut self,
        declared: &Declared,
        name: &str,
        value: Value,
    ) -> Result<(), PreferencesError> {
        let refused = |why: String| PreferencesError::Refused(why);
        let Some((_, preference)) = (declared.preferences.iter()).find(|(each, _)| each == name)
        else {
            let names: Vec<&str> = (declared.preferences.iter())
                .map(|(name, _)| name.as_str())
                .collect();
            return Err(refused(format!(
                "{} has no preference {name}; its preferences are {}",
                declared.tool,
                names.join(", ")
            )));
        };
        preference
            .check(&value)
            .map_err(|why| refused(format!("preferences.{name}: {why}")))?;
        let mut chosen = match &self.file {
            Some(file) => read(file)?,
            None => self.chosen.clone(),
        };
        let of_tool = chosen.entry(declared.tool.clone()).or_default();
        match same(&value, &preference.default_value()) {
            true => of_tool.remove(name),
            false => of_tool.insert(name.to_string(), value),
        };
        chosen.retain(|_, of_tool| !of_tool.is_empty());
        if let Some(file) = &self.file {
            crate::kept::write(file, &chosen).map_err(|error| PreferencesError::Write {
                path: file.clone(),
                error,
            })?;
        }
        self.chosen = chosen;
        Ok(())
    }
}

/// Whether two values are one: `1` and `1.0` are.
fn same(one: &Value, other: &Value) -> bool {
    match (one.as_f64(), other.as_f64()) {
        (Some(one), Some(other)) => one == other,
        _ => one == other,
    }
}

fn read(file: &std::path::Path) -> Result<Chosen, PreferencesError> {
    crate::kept::read(file).map_err(|error| PreferencesError::Read {
        path: file.to_path_buf(),
        error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn composer() -> Declared {
        let view = serde_json::from_value(json!({
            "kind": "choice", "options": ["staff", "piano roll"], "default": "staff"
        }));
        let zoom = serde_json::from_value(json!({ "kind": "number", "min": 1, "max": 8 }));
        Declared {
            tool: "composer".to_string(),
            title: "Composer".to_string(),
            preferences: vec![
                ("view".to_string(), view.unwrap()),
                ("zoom".to_string(), zoom.unwrap()),
            ],
        }
    }

    #[test]
    fn a_file_is_never_written_over_while_it_does_not_read() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("preferences.json");
        let broken = "{ \"composer\": { \"view\": ";
        std::fs::write(&file, broken).unwrap();
        let (mut preferences, error) = Preferences::open(file.clone());
        assert!(error.is_some());
        assert_eq!(preferences.values(&composer())["view"], "staff");
        let set = preferences.set(&composer(), "view", json!("piano roll"));
        assert!(matches!(set, Err(PreferencesError::Read { .. })));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), broken);
    }

    #[test]
    fn a_change_keeps_what_another_window_chose_and_a_default_leaves_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("support/preferences.json");
        let (mut first, _) = Preferences::open(file.clone());
        let (mut second, _) = Preferences::open(file.clone());
        first.set(&composer(), "view", json!("piano roll")).unwrap();
        second.set(&composer(), "zoom", json!(4)).unwrap();
        let (reopened, _) = Preferences::open(file.clone());
        let values = reopened.values(&composer());
        assert_eq!(
            (&values["view"], &values["zoom"]),
            (&json!("piano roll"), &json!(4))
        );

        second.set(&composer(), "view", json!("staff")).unwrap();
        second.set(&composer(), "zoom", json!(1)).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{}");
    }

    #[test]
    fn what_a_preference_does_not_take_is_refused_and_an_old_choice_reads_as_the_default() {
        let mut preferences = Preferences::default();
        for (name, value) in [
            ("view", json!("tab")),
            ("zoom", json!(9)),
            ("size", json!(1)),
        ] {
            let set = preferences.set(&composer(), name, value);
            assert!(matches!(set, Err(PreferencesError::Refused(_))), "{name}");
        }
        preferences
            .set(&composer(), "view", json!("piano roll"))
            .unwrap();
        let mut renamed = composer();
        renamed.preferences[0].1 = serde_json::from_value(json!({
            "kind": "choice", "options": ["staff", "roll"], "default": "staff"
        }))
        .unwrap();
        assert_eq!(preferences.values(&renamed)["view"], "staff");
    }
}
