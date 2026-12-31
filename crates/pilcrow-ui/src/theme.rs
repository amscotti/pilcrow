//! Color tokens and the contrast checks that keep the page readable.
//!
//! The values are the measured light and dark palettes from the rebuild plan.
//! Colors are stored as [`Hsla`] because that is what GPUI paints; the
//! contrast helper converts back to sRGB for the WCAG calculation.

use gpui::{Hsla, rgb};

/// The colors shared by the page and its chrome.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    /// The page background.
    pub paper: Hsla,
    /// Body text and the caret.
    pub ink: Hsla,
    /// Secondary text and focus-dimmed body.
    pub mid: Hsla,
    /// Markers, counts and other quiet furniture.
    pub dim: Hsla,
    /// Hairlines and code edges.
    pub rule: Hsla,
    /// Links and the focus ring.
    pub accent: Hsla,
    /// The flat selection wash.
    pub selection: Hsla,
    /// The tint behind code.
    pub code_bg: Hsla,
    /// The wavy spell underline.
    pub spell: Hsla,
}

/// The light page, measured from the current app.
pub fn light() -> Tokens {
    Tokens {
        paper: hex(0xFBFBFA),
        ink: hex(0x1A1A1A),
        mid: hex(0x6D6D6D),
        dim: hex(0x6D6D6D),
        rule: hex(0xC4C4C0),
        accent: hex(0x1A5CCC),
        selection: hex(0xD6E4FA),
        code_bg: hex(0xEAEAE6),
        spell: hex(0xC0392B),
    }
}

/// The dark page. Used once system theme selection lands.
pub fn dark() -> Tokens {
    Tokens {
        paper: hex(0x101011),
        ink: hex(0xE6E6E3),
        mid: hex(0x838383),
        dim: hex(0x8A8A8A),
        rule: hex(0x3C3C3F),
        accent: hex(0x529EFF),
        selection: hex(0x20344F),
        code_bg: hex(0x1E1E21),
        spell: hex(0xE0655B),
    }
}

/// The named color themes Pilcrow ships with. Each theme pairs a light and a
/// dark palette so switching appearance preserves the theme, and switching
/// theme preserves the appearance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    /// The original Pilcrow palette.
    #[default]
    Pilcrow,
    /// Warm cream page with brown-black text; warm charcoal with cream in dark.
    Paper,
    /// Cool gray page with near-black text; cool blue-black with soft white in dark.
    Ink,
    /// Tan page with brown text; dim brown with warm tan in dark.
    Sepia,
    /// Pale green-gray page with deep green accent; dark green-black with soft green in dark.
    Forest,
    /// Cool mist page with slate accent; deep slate with pale blue in dark.
    Dusk,
}

impl Theme {
    pub const ALL: [Self; 6] = [
        Self::Pilcrow,
        Self::Paper,
        Self::Ink,
        Self::Sepia,
        Self::Forest,
        Self::Dusk,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Pilcrow => "Pilcrow",
            Self::Paper => "Paper",
            Self::Ink => "Ink",
            Self::Sepia => "Sepia",
            Self::Forest => "Forest",
            Self::Dusk => "Dusk",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "pilcrow" => Some(Self::Pilcrow),
            "paper" => Some(Self::Paper),
            "ink" => Some(Self::Ink),
            "sepia" => Some(Self::Sepia),
            "forest" => Some(Self::Forest),
            "dusk" => Some(Self::Dusk),
            _ => None,
        }
    }

    pub fn light(self) -> Tokens {
        match self {
            Self::Pilcrow => light(),
            Self::Paper => paper_light(),
            Self::Ink => ink_light(),
            Self::Sepia => sepia_light(),
            Self::Forest => forest_light(),
            Self::Dusk => dusk_light(),
        }
    }

    pub fn dark(self) -> Tokens {
        match self {
            Self::Pilcrow => dark(),
            Self::Paper => paper_dark(),
            Self::Ink => ink_dark(),
            Self::Sepia => sepia_dark(),
            Self::Forest => forest_dark(),
            Self::Dusk => dusk_dark(),
        }
    }

    pub fn tokens(self, dark: bool) -> Tokens {
        if dark { self.dark() } else { self.light() }
    }
}

/// Paper light: warm cream page with brown-black text.
pub fn paper_light() -> Tokens {
    Tokens {
        paper: hex(0xF7F1E3),
        ink: hex(0x231C14),
        mid: hex(0x685B4C),
        dim: hex(0x6E6152),
        rule: hex(0xD4C9B5),
        accent: hex(0x9A4319),
        selection: hex(0xEBDAC0),
        code_bg: hex(0xECE4D3),
        spell: hex(0xA62C2B),
    }
}

/// Paper dark: warm charcoal page with cream text.
pub fn paper_dark() -> Tokens {
    Tokens {
        paper: hex(0x1C1915),
        ink: hex(0xEFE6D5),
        mid: hex(0xA89C89),
        dim: hex(0x9E917E),
        rule: hex(0x40382E),
        accent: hex(0xE8A464),
        selection: hex(0x3D3224),
        code_bg: hex(0x26221C),
        spell: hex(0xEF7A72),
    }
}

/// Ink light: cool gray page with near-black text.
pub fn ink_light() -> Tokens {
    Tokens {
        paper: hex(0xF1F3F6),
        ink: hex(0x111418),
        mid: hex(0x565E69),
        dim: hex(0x5D6672),
        rule: hex(0xC5CCD6),
        accent: hex(0x1E4D8C),
        selection: hex(0xD2DFEF),
        code_bg: hex(0xE3E7ED),
        spell: hex(0xB52F37),
    }
}

/// Ink dark: cool blue-black page with soft white text.
pub fn ink_dark() -> Tokens {
    Tokens {
        paper: hex(0x0E131B),
        ink: hex(0xE7ECF2),
        mid: hex(0x94A0B0),
        dim: hex(0x8E9AA9),
        rule: hex(0x2C3748),
        accent: hex(0x76AEF5),
        selection: hex(0x1F3149),
        code_bg: hex(0x171E2A),
        spell: hex(0xEE7378),
    }
}

/// Sepia light: tan page with brown text.
pub fn sepia_light() -> Tokens {
    Tokens {
        paper: hex(0xEFE1C6),
        ink: hex(0x2A1B0E),
        mid: hex(0x634A31),
        dim: hex(0x694F35),
        rule: hex(0xC9B28E),
        accent: hex(0x7A3E12),
        selection: hex(0xDFC79F),
        code_bg: hex(0xE4D3B3),
        spell: hex(0x9E2A22),
    }
}

/// Sepia dark: dim brown page with warm tan text.
pub fn sepia_dark() -> Tokens {
    Tokens {
        paper: hex(0x1E1711),
        ink: hex(0xEADBC4),
        mid: hex(0xAA957B),
        dim: hex(0xA38D73),
        rule: hex(0x473A2D),
        accent: hex(0xDFA166),
        selection: hex(0x3D2F22),
        code_bg: hex(0x292018),
        spell: hex(0xEB796E),
    }
}

/// Forest light: pale green-gray page with deep green accent.
pub fn forest_light() -> Tokens {
    Tokens {
        paper: hex(0xEDF2EE),
        ink: hex(0x17221B),
        mid: hex(0x4E5E53),
        dim: hex(0x546459),
        rule: hex(0xBAC7BC),
        accent: hex(0x1D6340),
        selection: hex(0xCEE1D3),
        code_bg: hex(0xDFE7E0),
        spell: hex(0xA83232),
    }
}

/// Forest dark: dark green-black page with soft green accent.
pub fn forest_dark() -> Tokens {
    Tokens {
        paper: hex(0x0F1712),
        ink: hex(0xE0EAE2),
        mid: hex(0x8FA394),
        dim: hex(0x889C8D),
        rule: hex(0x2E3E33),
        accent: hex(0x6DC28B),
        selection: hex(0x1F3728),
        code_bg: hex(0x18231C),
        spell: hex(0xEA7676),
    }
}

/// Dusk light: cool mist page with slate accent.
pub fn dusk_light() -> Tokens {
    Tokens {
        paper: hex(0xEEF1F6),
        ink: hex(0x1A202C),
        mid: hex(0x555E6F),
        dim: hex(0x5C6577),
        rule: hex(0xC3CBD8),
        accent: hex(0x354F73),
        selection: hex(0xD1DBE8),
        code_bg: hex(0xE0E5EE),
        spell: hex(0xA6343F),
    }
}

/// Dusk dark: deep slate page with pale blue accent.
pub fn dusk_dark() -> Tokens {
    Tokens {
        paper: hex(0x141923),
        ink: hex(0xE4E9F2),
        mid: hex(0x96A0B5),
        dim: hex(0x909AAF),
        rule: hex(0x323C4F),
        accent: hex(0x99BBE8),
        selection: hex(0x26334A),
        code_bg: hex(0x1D2433),
        spell: hex(0xEE7B84),
    }
}

/// The light page at maximum contrast: true white and black, every text
/// role at WCAG AAA (7:1 or better) against the paper. The grayscale
/// ramp and blue accent keep it recognizably the same page.
pub fn light_high_contrast() -> Tokens {
    Tokens {
        paper: hex(0xFFFFFF),
        ink: hex(0x000000),
        mid: hex(0x2D2D2D),
        dim: hex(0x454545),
        rule: hex(0x767676),
        accent: hex(0x002FA3),
        selection: hex(0xB9D2FF),
        code_bg: hex(0xE8E8E8),
        spell: hex(0x8A0000),
    }
}

/// The dark page at maximum contrast: true black and white, same AAA
/// floors.
pub fn dark_high_contrast() -> Tokens {
    Tokens {
        paper: hex(0x000000),
        ink: hex(0xFFFFFF),
        mid: hex(0xD9D9D9),
        dim: hex(0xA6A6A6),
        rule: hex(0x8C8C8C),
        accent: hex(0x8AB8FF),
        selection: hex(0x24385C),
        code_bg: hex(0x1C1C1C),
        spell: hex(0xFF9E94),
    }
}

fn hex(value: u32) -> Hsla {
    rgb(value).into()
}

/// WCAG 2.x relative contrast between two opaque colors.
///
/// Returns a ratio in `1.0..=21.0`. Alpha is ignored; every token in this
/// module is opaque, and a translucent wash is measured against its paper
/// before it is made a token.
pub fn contrast_ratio(a: Hsla, b: Hsla) -> f32 {
    let a = relative_luminance(a.to_rgb());
    let b = relative_luminance(b.to_rgb());
    let (lighter, darker) = if a >= b { (a, b) } else { (b, a) };
    (lighter + 0.05) / (darker + 0.05)
}

fn relative_luminance(color: gpui::Rgba) -> f32 {
    fn linear(channel: f32) -> f32 {
        let channel = channel.clamp(0.0, 1.0);
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }

    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn themes() -> Vec<(String, Tokens)> {
        let mut all = Vec::with_capacity(Theme::ALL.len() * 2 + 2);
        for theme in Theme::ALL {
            all.push((format!("{} light", theme.label()), theme.light()));
            all.push((format!("{} dark", theme.label()), theme.dark()));
        }
        all.push(("light high contrast".to_owned(), light_high_contrast()));
        all.push(("dark high contrast".to_owned(), dark_high_contrast()));
        all
    }

    #[test]
    fn named_themes_parse_label_and_preserve_default_palettes() {
        assert_eq!(Theme::default(), Theme::Pilcrow);
        assert_eq!(Theme::Pilcrow.light(), light());
        assert_eq!(Theme::Pilcrow.dark(), dark());
        assert_eq!(Theme::ALL.len(), 6);
        for theme in Theme::ALL {
            assert_eq!(Theme::parse(theme.label()), Some(theme));
            assert_eq!(
                Theme::parse(&theme.label().to_ascii_uppercase()),
                Some(theme)
            );
            assert_eq!(theme.tokens(false), theme.light());
            assert_eq!(theme.tokens(true), theme.dark());
            assert_ne!(theme.light(), theme.dark());
        }
        assert_eq!(Theme::parse("unknown"), None);
    }

    #[test]
    fn high_contrast_themes_meet_aaa_floors() {
        for (name, tokens) in [
            ("light high contrast", light_high_contrast()),
            ("dark high contrast", dark_high_contrast()),
        ] {
            let ink = contrast_ratio(tokens.ink, tokens.paper);
            assert!(ink >= 15.0, "{name} body contrast was {ink:.2}:1");
            for (role, color) in [
                ("mid", tokens.mid),
                ("dim", tokens.dim),
                ("accent", tokens.accent),
            ] {
                let ratio = contrast_ratio(color, tokens.paper);
                assert!(ratio >= 7.0, "{name} {role} contrast was {ratio:.2}:1");
            }
            for (role, color) in [
                ("ink", tokens.ink),
                ("mid", tokens.mid),
                ("dim", tokens.dim),
                ("spell", tokens.spell),
            ] {
                let ratio = contrast_ratio(color, tokens.code_bg);
                assert!(
                    ratio >= 7.0,
                    "{name} {role} on code_bg contrast was {ratio:.2}:1"
                );
            }
        }
    }

    #[test]
    fn body_ink_clears_twelve_to_one() {
        for (name, tokens) in themes() {
            let ratio = contrast_ratio(tokens.ink, tokens.paper);
            assert!(ratio >= 12.0, "{name} body contrast was {ratio:.2}:1");
        }
    }

    #[test]
    fn secondary_and_quiet_text_clear_their_floors() {
        for (name, tokens) in themes() {
            let mid = contrast_ratio(tokens.mid, tokens.paper);
            let dim = contrast_ratio(tokens.dim, tokens.paper);
            assert!(mid >= 4.5, "{name} mid contrast was {mid:.2}:1");
            assert!(
                dim >= 4.5,
                "{name} dim text contrast was {dim:.2}:1; raise it or use mid"
            );
        }
    }

    #[test]
    fn accent_clears_normal_text() {
        for (name, tokens) in themes() {
            let on_paper = contrast_ratio(tokens.accent, tokens.paper);
            assert!(
                on_paper >= 4.5,
                "{name} accent on paper contrast was {on_paper:.2}:1"
            );
            let on_selection = contrast_ratio(tokens.accent, tokens.selection);
            assert!(
                on_selection >= 4.5,
                "{name} accent on selection contrast was {on_selection:.2}:1"
            );
        }
    }

    #[test]
    fn tokens_are_distinct_and_washes_are_visible() {
        for (name, tokens) in themes() {
            assert_ne!(tokens.paper, tokens.ink, "{name} paper equals ink");
            assert_ne!(tokens.paper, tokens.mid, "{name} paper equals mid");
            assert_ne!(
                tokens.paper, tokens.selection,
                "{name} selection is invisible"
            );
            assert_ne!(
                tokens.paper, tokens.code_bg,
                "{name} code background is invisible"
            );
            assert_ne!(tokens.ink, tokens.mid, "{name} mid equals ink");
            assert_ne!(tokens.rule, tokens.paper, "{name} rule is invisible");
        }
    }

    #[test]
    fn contrast_is_symmetric_and_bounded() {
        let tokens = light();
        let forward = contrast_ratio(tokens.ink, tokens.paper);
        let backward = contrast_ratio(tokens.paper, tokens.ink);
        assert!((forward - backward).abs() < 0.001);
        assert!(forward <= 21.0);
        assert!((contrast_ratio(tokens.paper, tokens.paper) - 1.0).abs() < 0.001);
    }
}
