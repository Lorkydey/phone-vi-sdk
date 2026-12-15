//! Bounded declarative native screens. Apps supply values, never RBF or engine paths.
use crate::ipc::{MAX_TEXTS, MAX_TEXT_LEN};
use serde_json::Value;
use std::path::Path;

pub const MAX_ACTIONS: usize = 12;
pub const MAX_LAYOUT_FIELDS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Heading,
    Text,
    Metric,
    Action,
    Button,
    Primary,
    Pair,
    Trio,
    Quad,
    Switch,
    Range,
    Toggle,
    Stepper,
    Slider,
    Meter,
}

impl Row {
    pub fn fields(self) -> usize {
        match self {
            Self::Trio => 3,
            Self::Quad => 4,
            Self::Metric
            | Self::Action
            | Self::Pair
            | Self::Switch
            | Self::Range
            | Self::Toggle
            | Self::Slider
            | Self::Meter => 2,
            _ => 1,
        }
    }
    pub fn actions(self) -> usize {
        match self {
            Self::Heading | Self::Text | Self::Metric | Self::Meter => 0,
            Self::Trio => 3,
            Self::Quad => 4,
            Self::Pair | Self::Stepper | Self::Slider | Self::Range => 2,
            _ => 1,
        }
    }
}

// Only known native color IDs reach the screen builder.
fn color(value: &Value) -> Result<&'static str, &'static str> {
    Ok(match value.as_str().ok_or("expected color name")? {
        "night" => "COLOR_BACKGROUND_XDARK",
        "charcoal" => "COLOR_GRAY_XDARK",
        "paper" => "COLOR_BACKGROUND_LIGHT",
        "silver" => "COLOR_GRAY_LIGHT",
        "white" => "COLOR_PURE_WHITE",
        "black" => "COLOR_PURE_BLACK",
        "ink" => "COLOR_TEXT_DARK_EMPHASIS_HIGH",
        "slate" => "COLOR_TEXT_DARK_EMPHASIS_MEDIUM",
        "mist" => "COLOR_TEXT_LIGHT_EMPHASIS_MEDIUM",
        "blue" => "COLOR_PHONE_OS_BLUE",
        "purple" => "COLOR_PURPLE",
        "red" => "COLOR_RED_BRIGHT",
        "green" => "COLOR_VALUE_POSITIVE",
        "amber" => "COLOR_VALUE_WARNING",
        "accent" => "COLOR_THEME_ACCENT_PRIMARY",
        "secondary" => "COLOR_THEME_ACCENT_SECONDARY",
        _ => return Err("unknown native color"),
    })
}

#[derive(Clone, Copy, Debug)]
pub struct ButtonStyle {
    pub fill: &'static str,
    pub text: &'static str,
    pub radius: f64,
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub background: &'static str,
    pub header: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub muted: &'static str,
    pub accent: &'static str,
    pub surface: &'static str,
    pub radius: f64,
    pub gap: f64,
    pub buttons: Vec<ButtonStyle>,
}

impl Theme {
    fn parse(raw: Option<&Value>, rows: &[Row]) -> Result<Self, &'static str> {
        let mut t = Self {
            background: "COLOR_BACKGROUND_XDARK",
            header: "COLOR_GRAY_XDARK",
            title: "COLOR_PURE_WHITE",
            text: "COLOR_PURE_WHITE",
            muted: "COLOR_TEXT_LIGHT_EMPHASIS_MEDIUM",
            accent: "COLOR_THEME_ACCENT_PRIMARY",
            surface: "COLOR_GRAY_XDARK",
            radius: 26.,
            gap: 14.,
            buttons: Vec::new(),
        };
        let number = |v: &Value, max: u64| {
            v.as_u64()
                .filter(|n| *n <= max)
                .map(|n| n as f64)
                .ok_or("theme dimension out of range")
        };
        let mut on_accent = "COLOR_PURE_WHITE";
        let mut overrides = None;
        if let Some(raw) = raw {
            for (key, v) in raw.as_object().ok_or("expected theme object")? {
                match key.as_str() {
                    "background" => t.background = color(v)?,
                    "header" => t.header = color(v)?,
                    "title" => t.title = color(v)?,
                    "text" => t.text = color(v)?,
                    "muted" => t.muted = color(v)?,
                    "accent" => t.accent = color(v)?,
                    "onAccent" => on_accent = color(v)?,
                    "surface" => t.surface = color(v)?,
                    "radius" => t.radius = number(v, 48)?,
                    "gap" => t.gap = number(v, 32)?,
                    "buttons" => overrides = Some(v.as_object().ok_or("expected button styles")?),
                    _ => return Err("unknown theme property"),
                }
            }
        }
        for &row in rows {
            let primary = row == Row::Primary;
            for _ in 0..row.actions() {
                t.buttons.push(ButtonStyle {
                    fill: if primary { t.accent } else { t.surface },
                    text: if primary { on_accent } else { t.text },
                    radius: if matches!(row, Row::Slider | Row::Range) {
                        48.
                    } else {
                        t.radius
                    },
                });
            }
        }
        if let Some(styles) = overrides {
            for (key, style) in styles {
                let b = key
                    .parse::<usize>()
                    .ok()
                    .filter(|i| i.to_string() == *key)
                    .and_then(|i| t.buttons.get_mut(i))
                    .ok_or("invalid button index")?;
                for (prop, v) in style.as_object().ok_or("expected button style")? {
                    match prop.as_str() {
                        "fill" => b.fill = color(v)?,
                        "text" => b.text = color(v)?,
                        "radius" => b.radius = number(v, 48)?,
                        _ => return Err("unknown button property"),
                    }
                }
            }
        }
        Ok(t)
    }
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub rows: Vec<Row>,
    pub theme: Theme,
    pub pages: Vec<Vec<String>>,
    // Enabled by the built-in app only, never by external layout JSON.
    pub(crate) emergency_panel: bool,
    pub(crate) flight: bool,
    pub(crate) studio: bool,
}

/// Only host-generated child panels can be targeted by a live indicator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indicator {
    Emergency,
    Wall(u8),
    Glider(u8),
    Power(bool),
    Segment(u8),
}

impl Indicator {
    pub fn marker(self, field: usize) -> String {
        format!("IFRUIT_VIS_{field}_{self:?}")
    }

    pub fn visible(self, value: &str) -> bool {
        match self {
            Self::Wall(x) => value.as_bytes().get(x as usize) == Some(&b'1'),
            Self::Glider(y) => value.parse::<u8>().ok() == Some(y),
            Self::Emergency => value == "Emergency Broadcast System",
            Self::Power(on) => value == if on { "On" } else { "Off" },
            Self::Segment(i) => value
                .strip_suffix('%')
                .and_then(|n| n.parse::<u8>().ok())
                .is_some_and(|n| n > i * 10),
        }
    }
}

impl Layout {
    pub fn indicators(&self) -> Vec<(usize, Indicator)> {
        let mut result = Vec::new();
        if self.studio {
            result.push((14, Indicator::Power(true)));
        }
        if self.flight {
            for y in 0..crate::flight::ROWS {
                for x in 0..crate::flight::COLS {
                    result.push((5 + y, Indicator::Wall(x as u8)));
                }
            }
            for frame in 0..crate::flight::FRAMES {
                result.push((5 + crate::flight::ROWS, Indicator::Glider(frame as u8)));
            }
            return result;
        }
        if self.emergency_panel {
            result.push((5, Indicator::Emergency));
        }
        let mut field = 0;
        for &row in &self.rows {
            field += row.fields();
            match row {
                Row::Switch => {
                    result.extend([false, true].map(|v| (field - 1, Indicator::Power(v))))
                }
                Row::Range => result.extend((0..10).map(|i| (field - 1, Indicator::Segment(i)))),
                _ => {}
            }
        }
        result
    }

    pub fn load(dir: &Path) -> Result<Option<Self>, &'static str> {
        use std::io::Read;
        let f = match std::fs::File::open(dir.join("layout.json")) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("cannot read layout.json"),
        };
        let mut raw = Vec::new();
        f.take(65537)
            .read_to_end(&mut raw)
            .map_err(|_| "cannot read layout.json")?;
        if raw.len() > 65536 {
            return Err("layout.json exceeds 64 KiB");
        }
        Self::parse(&raw).map(Some)
    }

    pub fn parse(raw: &[u8]) -> Result<Self, &'static str> {
        let v: Value = serde_json::from_slice(raw).map_err(|_| "invalid JSON")?;
        let v2 = v["version"].as_u64() == Some(2);
        if (!v2 && v["version"].as_u64() != Some(1))
            || v.as_object().map(|m| m.len()) != Some(3 + usize::from(v.get("theme").is_some()))
        {
            return Err("expected version 1 or 2, rows and pages");
        }
        let mut rows = Vec::new();
        let mut fields = 0;
        let mut buttons = 0;
        for kind in v["rows"].as_array().ok_or("missing rows")? {
            let row = match kind.as_str() {
                Some("switch") if v2 => Row::Switch,
                Some("range") if v2 => Row::Range,
                Some("quad") if v2 => Row::Quad,
                Some("heading") => Row::Heading,
                Some("text") => Row::Text,
                Some("metric") => Row::Metric,
                Some("action") => Row::Action,
                Some("button") => Row::Button,
                Some("slider") => Row::Slider,
                Some("meter") => Row::Meter,
                Some("stepper") => Row::Stepper,
                Some("pair") => Row::Pair,
                Some("trio") => Row::Trio,
                Some("toggle") => Row::Toggle,
                Some("primary") => Row::Primary,
                _ => return Err("unknown row kind"),
            };
            fields += row.fields();
            buttons += row.actions();
            rows.push(row);
        }
        if v2 {
            if fields > MAX_LAYOUT_FIELDS || !(1..=MAX_ACTIONS).contains(&buttons) {
                return Err("expected 1-12 actions and at most 16 fields");
            }
        } else if fields > MAX_TEXTS || !(1..=6).contains(&buttons) {
            return Err("expected 1-6 actions and at most 10 fields");
        }
        let pages = v["pages"].as_array().ok_or("missing pages")?;
        if !(1..=16).contains(&pages.len()) {
            return Err("expected 1-16 pages");
        }
        let pages = pages
            .iter()
            .map(|p| Self::values(p, fields))
            .collect::<Result<_, _>>()?;
        let theme = Theme::parse(v.get("theme"), &rows)?;
        let layout = Self {
            rows,
            pages,
            theme,
            emergency_panel: false,
            flight: false,
            studio: false,
        };
        for page in &layout.pages {
            layout.validate_fields(page)?;
        }
        Ok(layout)
    }

    pub fn validate_fields(&self, fields: &[String]) -> Result<(), &'static str> {
        let mut i = 0;
        for &row in &self.rows {
            i += row.fields();
            let value = &fields[i - 1];
            if matches!(row, Row::Slider | Row::Range | Row::Meter)
                && !(value.bytes().all(|b| b.is_ascii_digit())
                    && value.parse::<u8>().is_ok_and(|v| v <= 100))
            {
                return Err("invalid_percentage");
            }
            if matches!(row, Row::Toggle | Row::Switch)
                && !matches!(value.as_str(), "On" | "Off" | "Unknown")
            {
                return Err("invalid_toggle");
            }
        }
        Ok(())
    }

    pub fn display(&self, fields: &[String]) -> Vec<String> {
        let mut out = fields.to_vec();
        let mut i = 0;
        for &row in &self.rows {
            i += row.fields();
            if matches!(row, Row::Slider | Row::Range | Row::Meter) {
                let value = fields[i - 1].parse::<usize>().unwrap_or_default().min(100);
                out[i - 1] = format!("{value}%");
            }
        }
        out
    }

    pub fn values(raw: &Value, count: usize) -> Result<Vec<String>, &'static str> {
        let array = raw
            .as_array()
            .filter(|v| v.len() == count)
            .ok_or("invalid_field_count")?;
        array
            .iter()
            .map(|field| {
                let text = field.as_str().ok_or("invalid_text")?;
                if !valid_text(text) {
                    return Err("invalid_text");
                }
                Ok(text.trim().to_owned())
            })
            .collect()
    }
}

pub fn valid_text(text: &str) -> bool {
    !text.trim().is_empty()
        && text.len() <= MAX_TEXT_LEN
        && !text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        && !text.trim().starts_with("IFRUIT_")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_bad_layouts_before_rendering() {
        for raw in [
            r#"{"version":1,"rows":["text"],"pages":[["hello"]]}"#,
            r#"{"version":1,"rows":["action"],"pages":[["missing"]]}"#,
            r#"{"version":1,"rows":["button"],"pages":[["IFRUIT_ROW_0"]]}"#,
            r#"{"version":1,"rows":["button","image"],"pages":[["a","b"]]}"#,
            r#"{"version":1,"rows":["button"],"pages":[]}"#,
            r#"{"version":1,"rows":["button","button","button","button","button","button","button"],"pages":[["a","b","c","d","e","f","g"]]}"#,
        ] {
            assert!(Layout::parse(raw.as_bytes()).is_err(), "{raw}")
        }
    }
}
