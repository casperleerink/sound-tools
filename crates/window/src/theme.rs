//! The design tokens of a project: its `extensions/theme.json`, over the template's. Views name
//! tokens; this turns a name into what Rune draws.

use std::collections::HashMap;
use std::path::Path;

use rune::{Color, El, Shadow, TextStyle, col};
use rune_kit::{
    ButtonMetrics, BySize, FieldMetrics, FocusRingMetrics, IconButtonMetrics, Kit, PaletteFocus,
    PaletteSeed, Radius, SegmentedMetrics, StateColors, SwitchLook, SwitchMetrics, Type,
};
use serde::Deserialize;

/// The template's theme, for a project without one of its own, and for the tokens an older one
/// does not name.
const TEMPLATE_THEME: &str = include_str!("../../../templates/daw/extensions/theme.json");

pub(crate) const PRESSED_SCALE: f32 = 0.97;

/// Distances between things the window lays out itself, in points.
pub(crate) mod gap {
    /// Between the parts of one thing, like an icon and its name.
    pub(crate) const XS: f32 = 4.0;
    /// Between things that act together, like the buttons of a row.
    pub(crate) const SM: f32 = 8.0;
    /// Between the parts of a card or a popover.
    pub(crate) const PANEL: f32 = 12.0;
    /// Between things that stand on their own, like fields or knobs.
    pub(crate) const MD: f32 = 16.0;
    /// Between groups of them.
    pub(crate) const LG: f32 = 24.0;
}

/// How far a panel keeps what it holds from its edge, in points.
pub(crate) mod pad {
    pub(crate) const POPOVER: f32 = 12.0;
    pub(crate) const CARD: f32 = 16.0;
    pub(crate) const DIALOG: f32 = 24.0;
}

#[derive(Deserialize)]
#[serde(default)]
pub(crate) struct Theme {
    color: HashMap<String, String>,
    /// The colours of tracks: marks only, never a control.
    track: HashMap<String, String>,
    text: HashMap<String, TextToken>,
    space: HashMap<String, f32>,
    radius: HashMap<String, f32>,
    #[serde(deserialize_with = "layers")]
    shadow: HashMap<String, Vec<ShadowToken>>,
    /// Percents of a control's own colour laid over it under the pointer and while held.
    state: HashMap<String, f32>,
    /// Percents of ink for the line around a control, at rest and under keyboard focus.
    edge: HashMap<String, f32>,
    /// The heights of controls, and the measures of a card's cells.
    size: HashMap<String, f32>,
    /// The tokens as rune-kit reads them, for the app's own chrome: made once they are read.
    #[serde(skip, default = "no_kit")]
    pub(crate) kit: Kit,
}

fn no_kit() -> Kit {
    Kit::neutral(true)
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            color: HashMap::new(),
            track: HashMap::new(),
            text: HashMap::new(),
            space: HashMap::new(),
            radius: HashMap::new(),
            shadow: HashMap::new(),
            state: HashMap::new(),
            edge: HashMap::new(),
            size: HashMap::new(),
            kit: no_kit(),
        }
    }
}

/// rune-kit's five sizes on Simple Time's three: small, medium and large.
fn sized<T: Copy>(small: T, medium: T, large: T) -> BySize<T> {
    BySize {
        mini: small,
        small,
        regular: medium,
        large,
        extra_large: large,
    }
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct TextToken {
    size: f32,
    line_height: f32,
    tracking: f32,
    weight: f32,
    /// The colour the style is written in unless a view names another.
    color: Option<String>,
}

#[derive(Deserialize, Clone)]
pub(crate) struct ShadowToken {
    pub(crate) y: f32,
    pub(crate) blur: f32,
    pub(crate) color: String,
}

/// A shadow's layers. A theme saved before Simple Time gave one layer alone.
fn layers<'de, D: serde::Deserializer<'de>>(
    from: D,
) -> Result<HashMap<String, Vec<ShadowToken>>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Layers {
        One(ShadowToken),
        Many(Vec<ShadowToken>),
    }
    let shadows = HashMap::<String, Layers>::deserialize(from)?;
    Ok((shadows.into_iter())
        .map(|(name, layers)| match layers {
            Layers::One(one) => (name, vec![one]),
            Layers::Many(many) => (name, many),
        })
        .collect())
}

/// What a name no token has draws as: loud, so a wrong name shows.
const MISSING: Color = Color {
    r: 1.0,
    g: 0.0,
    b: 1.0,
    a: 1.0,
};

impl Theme {
    /// The theme of the project in `folder`, and what is wrong with its file. A token the
    /// project's file does not name is the template's, so a project made before a token was
    /// added still draws it.
    pub(crate) fn of(folder: &Path) -> (Theme, Option<String>) {
        let path = folder
            .join(sound_typescript::FOLDER)
            .join(sound_typescript::window::THEME);
        let own = std::fs::read_to_string(&path)
            .ok()
            .map(|json| serde_json::from_str::<Theme>(&json));
        let mut theme: Theme = serde_json::from_str(TEMPLATE_THEME).unwrap_or_default();
        let problem = match own {
            Some(Ok(own)) => {
                theme.take(own);
                None
            }
            Some(Err(error)) => Some(format!("its design tokens do not read: {error}")),
            None => None,
        };
        theme.kit = theme.make_kit();
        (theme, problem)
    }

    /// The tokens `own` names, in place of these.
    fn take(&mut self, own: Theme) {
        self.color.extend(own.color);
        self.track.extend(own.track);
        self.text.extend(own.text);
        self.space.extend(own.space);
        self.radius.extend(own.radius);
        self.shadow.extend(own.shadow);
        self.state.extend(own.state);
        self.edge.extend(own.edge);
        self.size.extend(own.size);
    }

    /// rune-kit's tokens from these, so the chrome and the project's views look like one app.
    fn make_kit(&self) -> Kit {
        let c = |name| self.color(name);
        let seed = PaletteSeed {
            bg: c("frame"),
            fg: c("text"),
            accent: c("ink"),
        };
        let mut kit = Kit::from_palette_focus(seed, PaletteFocus::Custom(self.focus_line()));
        let (hover, pressed) = (self.state_of("hover"), self.state_of("pressed"));
        let palette = &mut kit.c;
        (palette.page, palette.bg_base) = (c("frame"), c("frame"));
        (palette.layer_01, palette.layer_02, palette.bg_deep) =
            (c("surface"), c("raised"), c("well"));
        (palette.bg_button_neutral, palette.surface_raised) = (c("raised"), c("surface"));
        (
            palette.bg_contrast,
            palette.bg_icon_button_contrast,
            palette.bg_accent,
        ) = (c("ink"), c("ink"), c("ink"));
        (
            palette.text_contrast,
            palette.submit_fg,
            palette.submit_icon,
        ) = (c("on-ink"), c("on-ink"), c("on-ink"));
        (palette.text_inverse, palette.icon_inverse) = (c("on-ink"), c("on-ink"));
        (palette.text_base, palette.icon_base) = (c("text"), c("text"));
        (palette.text_muted, palette.text_faint) = (c("text-secondary"), c("text-muted"));
        (palette.icon_muted, palette.icon_faint) = (c("text-secondary"), c("text-muted"));
        (palette.border_muted, palette.border_base) = (c("border"), c("border"));
        palette.border_strong = self.edge();
        palette.border_focus = self.focus_line();
        (palette.hover, palette.pressed) = (c("text").alpha(hover), c("text").alpha(pressed));
        (palette.contrast_hover, palette.contrast_pressed) =
            (c("on-ink").alpha(hover), c("on-ink").alpha(pressed));
        (palette.submit_highlight, palette.submit_hover) =
            (Color::TRANSPARENT, c("on-ink").alpha(hover));
        (palette.knob, palette.knob_on) = (c("text-secondary"), c("on-ink"));
        for (role, hue) in [
            (&mut palette.success, "sound"),
            (&mut palette.warning, "hot"),
            (&mut palette.danger, "danger"),
            (&mut palette.info, "text-secondary"),
        ] {
            *role = StateColors {
                fg: c(hue),
                icon: c(hue),
                ..*role
            };
        }
        // Simple Time draws no shadow but under a float.
        let elevation = &mut kit.elevation;
        (elevation.button_neutral, elevation.button_contrast) = (Vec::new(), Vec::new());
        (elevation.switch_off, elevation.switch_on, elevation.knob) =
            (Vec::new(), Vec::new(), Vec::new());
        elevation.floating = self.shadow("float").to_vec();
        elevation.overlay = self.shadow("float").to_vec();
        let edge = Shadow {
            spread: 1.0,
            inset: true,
            color: self.edge(),
            ..Shadow::default()
        };
        kit.elevation = kit.elevation.with_input([edge]);
        let t = |name| self.text(name);
        kit.ty = Type {
            ui: t("body"),
            ui_medium: t("heading"),
            ui_compact: t("body").lh(16.0),
            small: t("note"),
            small_medium: t("caption"),
            body: t("body"),
            body_medium: t("heading"),
            text_small: t("note"),
            text_small_medium: t("caption"),
            text_xsmall: t("note"),
            text_xsmall_medium: t("caption"),
            mono: t("note").mono(),
        };
        let r = |name| self.radius(name).unwrap_or(0.0);
        let full = r("full");
        kit.radius = Radius {
            xs: r("sm"),
            sm: r("sm"),
            md: r("md"),
            lg: r("lg"),
            xl: r("lg"),
        };
        let size = |name| self.size(name);
        let [small, medium, large] = [size("sm"), size("md"), size("lg")];
        let button = |height: f32| ButtonMetrics {
            height,
            padding_x: match height {
                h if h <= small => 8.0,
                h if h <= medium => 12.0,
                _ => 16.0,
            },
            radius: full,
            icon: if height <= small { 14.0 } else { 16.0 },
        };
        let icon_button = |height: f32| IconButtonMetrics {
            size: height,
            radius: full,
            icon: if height <= small { 14.0 } else { 16.0 },
        };
        let flat_switch = SwitchLook::flat(&kit);
        let metrics = &mut kit.metrics;
        metrics.button = Some(sized(button(small), button(medium), button(large)));
        metrics.icon_button = Some(sized(
            icon_button(small),
            icon_button(medium),
            icon_button(large),
        ));
        metrics.segmented = Some(SegmentedMetrics {
            height: medium,
            padding_x: 10.0,
            radius: full,
            inset: 2.0,
            gap: 2.0,
        });
        metrics.field = Some(FieldMetrics {
            height: medium,
            large_height: large,
            padding_x: 10.0,
            radius: r("md"),
            focus_width: 1.0,
            focus_offset: -1.0,
        });
        metrics.focus_ring = Some(FocusRingMetrics {
            width: 1.0,
            offset: 0.0,
        });
        let switch = SwitchMetrics {
            track_width: 28.0,
            track_height: 16.0,
            knob_width: 12.0,
            knob_height: 12.0,
            inset: 2.0,
        };
        metrics.switch = Some(sized(switch, switch, switch));
        metrics.switch_look = Some(SwitchLook {
            track_border: 1.0,
            track_border_off: self.edge(),
            track_border_on: Color::TRANSPARENT,
            ..flat_switch
        });
        kit
    }

    /// A colour of the theme or of the tracks, `token/percent`, or `#rrggbb[aa]`.
    pub(crate) fn color(&self, name: &str) -> Color {
        let (token, percent) = match name.split_once('/') {
            Some((token, percent)) => (token, percent.parse::<f32>().ok()),
            None => (name, None),
        };
        // A colour may name another, as a theme saved before Simple Time does: `sound` is `green`.
        let mut hex = Some(token);
        for _ in 0..4 {
            match hex {
                Some(name) if !name.starts_with('#') => {
                    hex = (self.color.get(name))
                        .or_else(|| self.track.get(name))
                        .map(String::as_str)
                }
                _ => break,
            }
        }
        let colour = hex.and_then(rune::color::hex).unwrap_or(MISSING);
        percent.map_or(colour, |percent| colour.alpha(colour.a * percent / 100.0))
    }

    /// The text style `name`. Figures take one width in every style, so a value does not shake.
    pub(crate) fn text(&self, name: &str) -> TextStyle {
        let Some(token) = self.text.get(name) else {
            return TextStyle::new(12.0, 400.0);
        };
        TextStyle::new(token.size, token.weight)
            .lh(token.line_height)
            .tracking(token.tracking)
            .features("'tnum' 1")
    }

    /// The colour the text style `name` is written in unless a view names another.
    pub(crate) fn text_color(&self, name: &str) -> Color {
        let token = self.text.get(name).and_then(|token| token.color.as_deref());
        self.color(token.unwrap_or("text"))
    }

    /// The text style `name` in its own colour.
    pub(crate) fn words(&self, words: El, name: &str) -> El {
        words.font(self.text(name)).color(self.text_color(name))
    }

    pub(crate) fn space(&self, points: u32) -> f32 {
        self.space.get(&points.to_string()).copied().unwrap_or(0.0)
    }

    pub(crate) fn radius(&self, name: &str) -> Option<f32> {
        self.radius.get(name).copied()
    }

    /// The height of a control of the size `name`, or of a cell of a card.
    pub(crate) fn size(&self, name: &str) -> f32 {
        self.size.get(name).copied().unwrap_or(0.0)
    }

    /// `state.hover` or `state.pressed`, 0 to 1.
    pub(crate) fn state_of(&self, name: &str) -> f32 {
        self.state.get(name).copied().unwrap_or(0.0) / 100.0
    }

    /// `edge.rest`, `edge.hover` or `edge.focus`, 0 to 1.
    pub(crate) fn edge_of(&self, name: &str) -> f32 {
        self.edge.get(name).copied().unwrap_or(0.0) / 100.0
    }

    /// The line around a control at rest.
    pub(crate) fn edge(&self) -> Color {
        self.color("ink").alpha(self.edge_of("rest"))
    }

    /// `e` lit in `tone` under the pointer, and more while held.
    pub(crate) fn lit(&self, e: El, tone: &str) -> El {
        let tone = self.color(tone);
        let lit = |state: &str| tone.alpha(tone.a * self.state_of(state));
        self.kit.interactive_with(e, lit("hover"), lit("pressed"))
    }

    /// A button: [`Theme::lit`], and giving way a little while held.
    pub(crate) fn pressable(&self, e: El, tone: &str) -> El {
        self.lit(e, tone).press_scale(PRESSED_SCALE)
    }

    /// The line on the edge of a control under keyboard focus.
    pub(crate) fn focus_line(&self) -> Color {
        self.color("ink").alpha(self.edge_of("focus"))
    }

    /// `rows` with a quiet line between each two. The line takes a point of its own under its
    /// row, so the row's hover or chosen fill never covers it.
    pub(crate) fn lined(&self, rows: impl IntoIterator<Item = El>) -> Vec<El> {
        let mut rows = rows.into_iter().peekable();
        let mut lined = Vec::new();
        while let Some(row) = rows.next() {
            lined.push(match rows.peek() {
                Some(_) => col()
                    .w_full()
                    .border_sides([0.0, 0.0, 1.0, 0.0], self.color("border"))
                    .border_layout()
                    .child(row),
                None => row,
            });
        }
        lined
    }

    /// `e` as a card: a part of the page with a name of its own, on the frame.
    pub(crate) fn card(&self, e: El) -> El {
        e.radius(self.kit.radius.lg).fill(self.color("surface"))
    }

    /// `e` as a float over the page: a surface with a line around it and a shadow under it.
    pub(crate) fn float(&self, e: El) -> El {
        let e = (e.radius(self.kit.radius.lg))
            .fill(self.color("surface"))
            .border(1.0, self.edge());
        (self.shadow("float").into_iter()).fold(e, El::box_shadow)
    }

    /// The layers of the shadow `name`, as Rune draws them.
    pub(crate) fn shadow(&self, name: &str) -> Vec<Shadow> {
        (self.shadow.get(name).into_iter().flatten())
            .map(|layer| Shadow {
                y: layer.y,
                blur: layer.blur,
                color: self.color(&layer.color),
                ..Shadow::default()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2 relative luminance of an opaque colour. Rune's colours are linear already.
    fn luminance(color: Color) -> f32 {
        0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
    }

    fn contrast(text: Color, background: Color) -> f32 {
        let (text, background) = (luminance(text), luminance(background));
        (text.max(background) + 0.05) / (text.min(background) + 0.05)
    }

    /// 4.5 : 1 is the WCAG AA minimum for text under 18 pt, and every label here is 12 or 14 pt.
    #[test]
    fn text_roles_have_at_least_the_contrast_of_wcag_aa_on_their_surface() {
        let theme: Theme = serde_json::from_str(TEMPLATE_THEME).unwrap();
        let c = |name| theme.color(name);
        let (window, card, well, raised) = (c("frame"), c("surface"), c("well"), c("raised"));
        let cases = [
            ("a caption on a card", c("text-secondary"), card),
            ("a value on a card", c("text"), card),
            ("a hint under a field on a card", c("text-muted"), card),
            ("a hint on the window", c("text-muted"), window),
            ("a choice not taken in its well", c("text-secondary"), well),
            ("a secondary button", c("text"), raised),
            ("a primary button", c("on-ink"), c("ink")),
        ];
        for (what, text, background) in cases {
            let ratio = contrast(text, background);
            assert!(ratio >= 4.5, "{what}: {ratio:.2} : 1");
        }
        // An icon needs 3 : 1 (WCAG 1.4.11).
        let muted_on_card = contrast(c("text-muted"), card);
        assert!(muted_on_card >= 3., "{muted_on_card:.2} : 1");
    }

    /// A template saved before Simple Time keeps its own theme: it still reads, so its views
    /// keep the tokens they name.
    #[test]
    fn a_theme_from_before_simple_time_still_reads() {
        let folder = tempfile::tempdir().unwrap();
        let extensions = folder.path().join(sound_typescript::FOLDER);
        std::fs::create_dir_all(&extensions).unwrap();
        std::fs::write(
            extensions.join(sound_typescript::window::THEME),
            include_str!("theme-before-simple-time.json"),
        )
        .unwrap();
        let (theme, problem) = Theme::of(folder.path());
        assert_eq!(problem, None);
        assert_eq!(theme.color("sound"), rune::color::hex("#7ee0a0").unwrap());
        assert_eq!(theme.shadow("md").len(), 1);
    }
}
