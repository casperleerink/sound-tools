//! A section for each tool of the project that has preferences, built from them: a choice is a
//! row of options, a boolean a switch, a number and text a field. A change is kept at once.

use rune::{El, TextEdit, col, row, text};
use rune_kit::{SegmentedControl, Switch, TextInput};
use serde_json::Value;
use sound_typescript::preferences::{Declared, Preference, PreferencesError};

use super::{Act as PageAct, Page, control};
use crate::app::State;
use crate::controls::Control;

/// What a control of a tool's section does, by the place of the tool and of its preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Pick {
        tool: usize,
        preference: usize,
        option: usize,
    },
    Toggle {
        tool: usize,
        preference: usize,
    },
    Type {
        tool: usize,
        preference: usize,
    },
}

/// The key of a preference's control, and of its field's words in [`super::Settings`].
fn key(declared: &Declared, name: &str) -> String {
    format!("preference-{}-{name}", declared.tool)
}

impl State {
    /// The tools of the project that have preferences, in their order.
    pub(super) fn preferring(&self) -> Vec<Declared> {
        (self.tools.as_ref()).map_or_else(Vec::new, |tools| tools.preferring())
    }

    /// The words of each number and text of the tool at `tool`, as they are now.
    pub(super) fn type_preferences(&mut self, tool: usize) {
        let Some(declared) = self.preferring().into_iter().nth(tool) else {
            return;
        };
        let values = (self.tools.as_ref()).map(|tools| tools.preferred(&declared));
        let values = values.unwrap_or_default();
        self.settings.typed.clear();
        for (name, preference) in &declared.preferences {
            let words = match (preference, values.get(name)) {
                (Preference::Text { .. }, Some(Value::String(words))) => words.clone(),
                (Preference::Number { .. }, Some(number)) => number.to_string(),
                _ => continue,
            };
            (self.settings.typed).insert(key(&declared, name), TextEdit::new(words));
        }
    }

    /// The composer prefers `value` for the preference at `preference` of the tool at `tool`.
    /// The page says when it is not kept.
    fn prefer(&mut self, tool: usize, preference: usize, value: Value) {
        let Some(declared) = self.preferring().into_iter().nth(tool) else {
            return;
        };
        let Some((name, _)) = declared.preferences.get(preference) else {
            return;
        };
        let Some(tools) = &mut self.tools else {
            return;
        };
        let preferred = tools.prefer(&declared.tool, name, value);
        if let Err(error) = &preferred {
            eprintln!("error: {error}");
        }
        if let Some(page) = &mut self.settings.page {
            page.error = preferred.err().map(|error| match error {
                PreferencesError::Refused(why) => why,
                error => format!("The change could not be kept: {error}"),
            });
        }
        self.handled();
    }

    /// The words of a number or a text changed: a text is kept as it is, a number once it is
    /// one its preference takes.
    fn typed_preference(&mut self, tool: usize, preference: usize) {
        let Some(declared) = self.preferring().into_iter().nth(tool) else {
            return;
        };
        let Some((name, kind)) = declared.preferences.get(preference) else {
            return;
        };
        let Some(edit) = self.settings.typed.get(&key(&declared, name)) else {
            return;
        };
        if let Some(value) = typed_value(kind, &edit.text) {
            self.prefer(tool, preference, value);
        }
    }
}

/// What the words of a field are as a value of `preference`, when it takes them.
fn typed_value(preference: &Preference, words: &str) -> Option<Value> {
    let value = match preference {
        Preference::Text { .. } => Value::from(words),
        Preference::Number { .. } => {
            let number: f64 = words.trim().parse().ok()?;
            // As a record writes it: `4`, not `4.0`.
            match number.fract() == 0.0 && number.abs() < 1e15 {
                true => Value::from(number as i64),
                false => Value::from(number),
            }
        }
        Preference::Choice { .. } | Preference::Boolean { .. } => return None,
    };
    preference.check(&value).is_ok().then_some(value)
}

/// What a number takes, for beside its field.
fn range(preference: &Preference) -> Option<String> {
    let Preference::Number {
        min, max, integer, ..
    } = preference
    else {
        return None;
    };
    let whole = if *integer {
        "A whole number"
    } else {
        "A number"
    };
    Some(format!("{whole} from {min} to {max}"))
}

pub(super) fn view(state: &State, page: &Page, tool: usize) -> El {
    let theme = &state.theme;
    let kit = &theme.kit;
    let muted = theme.color("text-muted");
    let intro = text("These apply to every project on this computer.")
        .font(theme.text("body"))
        .color(muted)
        .wrap();
    let Some(declared) = state.preferring().into_iter().nth(tool) else {
        return col().child(intro);
    };
    let values = (state.tools.as_ref()).map(|tools| tools.preferred(&declared));
    let values = values.unwrap_or_default();
    let rows = (declared.preferences.iter().enumerate()).map(|(at, (name, preference))| {
        let label = preference.label(name);
        let value = values.get(name).cloned().unwrap_or(Value::Null);
        let key = key(&declared, name);
        let control = match preference {
            Preference::Choice { options, .. } => {
                let shown: Vec<String> = options.iter().map(|option| option.shown()).collect();
                let chosen = options.iter().position(|option| option.value() == value);
                SegmentedControl::new(&shown, chosen)
                    .label(label.clone())
                    .fit()
                    .on_pick(move |s: &mut State, option, _| {
                        s.preference_act(Act::Pick {
                            tool,
                            preference: at,
                            option,
                        })
                    })
                    .build(kit)
            }
            Preference::Boolean { .. } => Switch::new(value == Value::Bool(true))
                .label(label.clone())
                .hide_label()
                .on_toggle(move |s: &mut State| {
                    s.preference_act(Act::Toggle {
                        tool,
                        preference: at,
                    })
                })
                .build(kit),
            Preference::Number { .. } | Preference::Text { .. } => {
                let edit =
                    (state.settings.typed.get(&key).cloned()).unwrap_or_else(|| TextEdit::new(""));
                let invalid = typed_value(preference, &edit.text).is_none();
                let typed = key.clone();
                let mut input = TextInput::new(&edit)
                    .label(label.clone())
                    .invalid(invalid)
                    .width(Some(200.0))
                    .on_edit(move |s: &mut State| {
                        (s.settings.typed.entry(typed.clone())).or_insert_with(|| TextEdit::new(""))
                    })
                    .on_change(move |s: &mut State, _| s.typed_preference(tool, at));
                if let Some(range) = range(preference) {
                    input = input.description(range);
                }
                input.build(kit)
            }
        };
        row()
            .w_full()
            .min_h(48.0)
            .gap(theme.space(4))
            .items_center()
            .justify_between()
            .child(
                text(label)
                    .font(theme.text("body"))
                    .color(theme.color("text-secondary"))
                    .a11y_hidden(),
            )
            .child(control.key(key))
    });
    let error = page.error.clone().map(|error| {
        text(error)
            .key("preferences-error")
            .font(theme.text("label"))
            .color(theme.color("warning"))
            .wrap()
    });
    col()
        .gap(theme.space(4))
        .child(intro)
        .children(error)
        .child(
            col()
                .w_full()
                .px(20.0)
                .py(8.0)
                .radius(theme.radius("lg").unwrap_or(8.0))
                .border(1.0, theme.color("border-strong"))
                .children(theme.lined(rows)),
        )
}

pub(super) fn controls(state: &State, tool: usize) -> Vec<Control> {
    let Some(declared) = state.preferring().into_iter().nth(tool) else {
        return Vec::new();
    };
    let values = (state.tools.as_ref()).map(|tools| tools.preferred(&declared));
    let values = values.unwrap_or_default();
    let act = |act| PageAct::Preference(act);
    let mut controls = Vec::new();
    for (at, (name, preference)) in declared.preferences.iter().enumerate() {
        let label = preference.label(name);
        let value = values.get(name).cloned().unwrap_or(Value::Null);
        let key = key(&declared, name);
        match preference {
            Preference::Choice { options, .. } => {
                for (option, choice) in options.iter().enumerate() {
                    let pick = Act::Pick {
                        tool,
                        preference: at,
                        option,
                    };
                    let label = format!("{label}: {}", choice.shown());
                    controls.push(Control {
                        checked: Some(choice.value() == value),
                        ..control(format!("{key}-{option}"), &label, "radio", act(pick))
                    });
                }
            }
            Preference::Boolean { .. } => {
                let toggle = Act::Toggle {
                    tool,
                    preference: at,
                };
                controls.push(Control {
                    checked: Some(value == Value::Bool(true)),
                    ..control(key, &label, "switch", act(toggle))
                });
            }
            Preference::Number { .. } | Preference::Text { .. } => {
                let typed = Act::Type {
                    tool,
                    preference: at,
                };
                let words = (state.settings.typed.get(&key)).map(|edit| edit.text.clone());
                controls.push(Control {
                    value: words.map(Value::String),
                    actions: vec!["commit".into()],
                    ..control(key, &label, "textbox", act(typed))
                });
            }
        }
    }
    controls
}

impl State {
    fn preference_act(&mut self, act: Act) {
        if let Err(error) = run(self, act, None) {
            eprintln!("error: {error:#}");
        }
    }
}

/// Runs `act`, for a press or for `--act`, where `commit` gives a number or a text its words.
pub(super) fn run(state: &mut State, act: Act, value: Option<Value>) -> anyhow::Result<()> {
    let declared = state.preferring();
    let preference_at = |tool: usize, at: usize| {
        let declared = declared.get(tool)?;
        let (name, preference) = declared.preferences.get(at)?;
        Some((key(declared, name), preference.clone()))
    };
    match act {
        Act::Pick {
            tool,
            preference,
            option,
        } => {
            let picked = preference_at(tool, preference).and_then(|(_, kind)| match kind {
                Preference::Choice { options, .. } => options.get(option).map(|o| o.value()),
                _ => None,
            });
            if let Some(value) = picked {
                state.prefer(tool, preference, value);
            }
        }
        Act::Toggle { tool, preference } => {
            let Some(declared) = declared.get(tool) else {
                return Ok(());
            };
            let Some((name, _)) = declared.preferences.get(preference) else {
                return Ok(());
            };
            let values = (state.tools.as_ref()).map(|tools| tools.preferred(declared));
            let on = values.is_some_and(|values| values.get(name) == Some(&Value::Bool(true)));
            state.prefer(tool, preference, Value::Bool(!on));
        }
        Act::Type { tool, preference } => {
            let Some((key, kind)) = preference_at(tool, preference) else {
                return Ok(());
            };
            let Some(Value::String(words)) = value else {
                anyhow::bail!("a field takes its words as the value");
            };
            if typed_value(&kind, &words).is_none() {
                anyhow::bail!("{words:?} is not a value it takes");
            }
            state.settings.typed.insert(key, TextEdit::new(words));
            state.typed_preference(tool, preference);
        }
    }
    Ok(())
}
