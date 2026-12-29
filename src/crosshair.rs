//! Reads a crosshair from settings and turns it into shapes, measured in game pixels
//! from the centre of the screen.

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Crosshair {
    pub style: u8,
    pub length: f32,
    pub gap: f32,
    pub thickness: f32,
    pub dot: bool,
    pub t_style: bool,
    pub outline: Outline,
    pub color: [u8; 4],
    pub outline_color: [u8; 4],
    /// Size of the arcs in the quadrant styles, 0 to 1.
    pub split: f32,
    /// Saved before the September 2026 update, so sizes are estimates.
    pub old_format: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outline {
    None,
    Full,
    Half,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// Left, top, right, bottom.
    Bar([f32; 4]),
    /// Radius, start and end angle in radians.
    Arc(f32, f32, f32),
}

/// The old sizes were relative to a 480 line screen. This gives pixels at 1080p.
const OLD_SCALE: f32 = 1080.0 / 480.0;

type Settings = BTreeMap<String, String>;

impl Crosshair {
    pub fn read(s: &Settings) -> Crosshair {
        let n = |name: &str, default: f32| {
            s.get(name)
                .and_then(|v| v.trim().parse::<f32>().ok())
                .filter(|v| v.is_finite())
                .unwrap_or(default)
        };
        let on = |name: &str| n(name, 0.0) != 0.0;
        let byte = |name: &str, default: f32| n(name, default).clamp(0.0, 255.0) as u8;
        let old_format = !s.contains_key("cl_crosshair_length") && s.contains_key("cl_crosshairsize");

        let [r, g, b] = match (old_format, n("cl_crosshaircolor", 5.0) as i32) {
            (true, 0) => [255, 0, 0],
            (true, 1) => [0, 255, 0],
            (true, 2) => [255, 255, 0],
            (true, 3) => [0, 0, 255],
            (true, 4) => [0, 255, 255],
            _ => [
                byte("cl_crosshaircolor_r", 0.0),
                byte("cl_crosshaircolor_g", 255.0),
                byte("cl_crosshaircolor_b", 0.0),
            ],
        };
        let alpha = match (old_format, on("cl_crosshairusealpha")) {
            (false, _) => byte("cl_crosshaircolor_a", 255.0),
            (true, true) => byte("cl_crosshairalpha", 200.0),
            (true, false) => 255,
        };
        let (length, gap, thickness) = if old_format {
            (
                (n("cl_crosshairsize", 5.0) * OLD_SCALE).round(),
                (n("cl_crosshairgap", 1.0) + 4.0).round(),
                (n("cl_crosshairthickness", 0.5) * OLD_SCALE).round().max(1.0),
            )
        } else {
            (
                n("cl_crosshair_length", 8.0),
                n("cl_crosshair_gap", 4.0),
                n("cl_crosshair_thickness", 2.0),
            )
        };
        let (style, outline) = if old_format { (4.0, 0.0) } else { (7.0, 1.0) };

        Crosshair {
            style: n("cl_crosshairstyle", style).clamp(0.0, 255.0) as u8,
            length: length.clamp(0.0, 255.0),
            gap: gap.clamp(-255.0, 255.0),
            thickness: thickness.clamp(0.0, 32.0),
            dot: on("cl_crosshairdot"),
            t_style: on("cl_crosshair_t"),
            outline: match n("cl_crosshair_drawoutline", outline) as i32 {
                0 => Outline::None,
                2 => Outline::Half,
                _ => Outline::Full,
            },
            color: [r, g, b, alpha],
            outline_color: [
                byte("cl_crosshairoutline_r", 0.0),
                byte("cl_crosshairoutline_g", 0.0),
                byte("cl_crosshairoutline_b", 0.0),
                byte("cl_crosshairoutline_a", 255.0),
            ],
            split: n("cl_crosshair_dynamic_maxdist_splitratio", 1.0).clamp(0.0, 1.0),
            old_format,
        }
    }

    pub fn style_name(&self) -> &'static str {
        match (self.style, self.old_format) {
            (0 | 1, true) => "Default",
            (2 | 3 | 5, true) => "Classic dynamic",
            (0, _) => "Dynamic cross",
            (1, _) => "Dynamic circle",
            (2, _) => "Dynamic cross (classic)",
            (3, _) => "Static circle",
            (4, _) => "Static cross",
            (5, _) => "Dynamic cross (shot feedback)",
            (6, _) => "Dot only",
            (7, _) => "Dynamic quadrant",
            (8, _) => "Static square",
            (9, _) => "Static quadrant",
            _ => "Unknown style",
        }
    }

    fn is_cross(&self) -> bool {
        self.old_format || !matches!(self.style, 1 | 3 | 6..=9)
    }

    /// Whether the preview is a close guess rather than the documented geometry.
    pub fn approximate(&self) -> bool {
        self.old_format || !(self.is_cross() || self.style == 6)
    }

    pub fn moves(&self) -> bool {
        if self.old_format {
            matches!(self.style, 0 | 2 | 3 | 5)
        } else {
            matches!(self.style, 0 | 1 | 2 | 5 | 7)
        }
    }

    /// The crosshair standing still. Styles 1, 3, 7, 8 and 9 are approximations.
    pub fn shapes(&self) -> Vec<Shape> {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
        if self.thickness <= 0.0 {
            return Vec::new();
        }
        // Whole pixels: an odd thickness puts the extra pixel right of and below the centre.
        let near = -(self.thickness / 2.0).floor();
        let far = near + self.thickness;
        let odd = near + far;
        let (start, end) = (self.gap, self.gap + self.length);
        let radius = (self.gap + self.length / 2.0).max(1.0);
        let mut shapes = Vec::new();
        if self.is_cross() {
            if self.length > 0.0 {
                shapes.push(Shape::Bar([-end, near, -start, far]));
                shapes.push(Shape::Bar([start + odd, near, end + odd, far]));
                shapes.push(Shape::Bar([near, start + odd, far, end + odd]));
                if !self.t_style {
                    shapes.push(Shape::Bar([near, -end, far, -start]));
                }
            }
        } else {
            match self.style {
                1 | 3 => shapes.push(Shape::Arc(radius, 0.0, TAU)),
                7 | 9 => {
                    let half = FRAC_PI_4 * self.split.clamp(0.1, 1.0) * 0.8;
                    shapes.extend((0..4).map(|i| {
                        let middle = FRAC_PI_4 + i as f32 * FRAC_PI_2;
                        Shape::Arc(radius, middle - half, middle + half)
                    }));
                }
                8 => {
                    let (r, t) = (radius, self.thickness);
                    shapes.push(Shape::Bar([-r, -r, r, -r + t]));
                    shapes.push(Shape::Bar([-r, r - t, r, r]));
                    shapes.push(Shape::Bar([-r, -r + t, -r + t, r - t]));
                    shapes.push(Shape::Bar([r - t, -r + t, r, r - t]));
                }
                _ => {}
            }
        }
        if self.dot || (self.style == 6 && !self.old_format) {
            shapes.push(Shape::Bar([near, near, far, far]));
        }
        shapes
    }

    /// Console commands that recreate the crosshair, using only names the game has saved.
    pub fn commands(settings: &Settings) -> String {
        settings
            .iter()
            .filter(|(name, _)| name.starts_with("cl_crosshair"))
            .map(|(name, value)| format!("{name} \"{value}\""))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(pairs: &[(&str, &str)]) -> Settings {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn valve_example_is_exact() {
        // Valve's example: 1 pixel wide, 8 pixel bars, 4 pixel gap.
        let c = Crosshair::read(&settings(&[
            ("cl_crosshairstyle", "4"),
            ("cl_crosshair_thickness", "1"),
            ("cl_crosshair_length", "8"),
            ("cl_crosshair_gap", "4"),
        ]));
        let shapes = c.shapes();
        assert_eq!(shapes.len(), 4);
        assert_eq!(shapes[0], Shape::Bar([-12.0, 0.0, -4.0, 1.0]));
        assert_eq!(shapes[1], Shape::Bar([5.0, 0.0, 13.0, 1.0]));
        assert!(!c.approximate());
    }

    #[test]
    fn styles_draw_what_they_should() {
        let draw = |style: &str, extra: &[(&str, &str)]| {
            let mut s = settings(extra);
            s.insert("cl_crosshairstyle".into(), style.into());
            Crosshair::read(&s).shapes().len()
        };
        assert_eq!(draw("4", &[("cl_crosshair_t", "1")]), 3);
        assert_eq!(draw("4", &[("cl_crosshairdot", "1")]), 5);
        assert_eq!(draw("6", &[]), 1);
        assert_eq!(draw("3", &[]), 1);
        assert_eq!(draw("7", &[]), 4);
        assert_eq!(draw("8", &[]), 4);
        assert_eq!(draw("4", &[("cl_crosshair_thickness", "0")]), 0);
        assert_eq!(draw("nonsense", &[("cl_crosshair_gap", "NaN")]), 4);
    }

    #[test]
    fn old_files_are_estimated() {
        let c = Crosshair::read(&settings(&[
            ("cl_crosshairsize", "2"),
            ("cl_crosshairgap", "-3"),
            ("cl_crosshairthickness", "0"),
            ("cl_crosshaircolor", "4"),
        ]));
        assert!(c.old_format && c.approximate());
        assert_eq!((c.length, c.gap, c.thickness), (5.0, 1.0, 1.0));
        assert_eq!(c.color, [0, 255, 255, 255]);
    }
}
