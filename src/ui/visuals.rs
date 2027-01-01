use crate::coach::draft::{HeroAttr, HeroProfile};
use crate::coach::{MapTimerItem, Role};
use crate::overlay::OverlayPosition;
use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Stroke, Vec2};
use std::sync::{Mutex, OnceLock};

fn dota_minimap_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    static MINIMAP_TEX: OnceLock<Mutex<Option<egui::TextureHandle>>> = OnceLock::new();
    const DOTA_MINIMAP_PNG: &[u8] = include_bytes!("../../assets/dota_minimap.png");

    let slot = MINIMAP_TEX.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = slot.lock() {
        if let Some(ref handle) = *guard {
            return Some(handle.clone());
        }
        if let Ok(dyn_img) = image::load_from_memory(DOTA_MINIMAP_PNG) {
            let rgba = dyn_img.into_rgba8();
            let (w, h) = rgba.dimensions();
            let cimg =
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
            let tex = ctx.load_texture("dota_minimap_bg", cimg, egui::TextureOptions::LINEAR);
            *guard = Some(tex.clone());
            return Some(tex);
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum AppTheme {
    #[default]
    #[serde(alias = "FrostLight")]
    CrimsonDark,
    MidnightBlue,
    #[serde(alias = "EmeraldGrove")]
    Burgundy,
    VoidAmethyst,
    ImmortalGold,
}

impl AppTheme {
    pub const ALL: [AppTheme; 5] = [
        AppTheme::CrimsonDark,
        AppTheme::MidnightBlue,
        AppTheme::Burgundy,
        AppTheme::VoidAmethyst,
        AppTheme::ImmortalGold,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CrimsonDark => "Багряная",
            Self::MidnightBlue => "Полночь",
            Self::Burgundy => "Бургунди",
            Self::VoidAmethyst => "Пустота",
            Self::ImmortalGold => "Золото",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::CrimsonDark => "crimson",
            Self::MidnightBlue => "midnight",
            Self::Burgundy => "burgundy",
            Self::VoidAmethyst => "void",
            Self::ImmortalGold => "gold",
        }
    }

    pub fn colors(self) -> &'static ThemePalette {
        &THEMES[self as usize]
    }
}

pub struct ThemePalette {
    pub sidebar_bg: Color32,
    pub bg: Color32,
    pub card: Color32,
    pub card_hero: Color32,
    pub card_alt: Color32,
    pub hover: Color32,
    pub active: Color32,
    pub press: Color32,
    pub pill_bg: Color32,
    pub pill_hover: Color32,
    pub pill_press: Color32,
    pub pill_border: Color32,
    pub track_bg: Color32,
    pub toggle_on_bg: Color32,
    pub border: Color32,
    pub border_accent: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub subtle: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_press: Color32,
    pub gold: Color32,
    pub green: Color32,
    pub red: Color32,
    pub blue: Color32,
}

const THEMES: [ThemePalette; 5] = [
    // 0: CrimsonDark ("Багряная")
    ThemePalette {
        sidebar_bg: Color32::from_rgb(16, 15, 19),
        bg: Color32::from_rgb(19, 18, 22),
        card: Color32::from_rgb(26, 24, 30),
        card_hero: Color32::from_rgb(32, 23, 30),
        card_alt: Color32::from_rgb(34, 31, 40),
        hover: Color32::from_rgb(44, 41, 50),
        active: Color32::from_rgb(42, 40, 44),
        press: Color32::from_rgb(56, 36, 44),
        pill_bg: Color32::from_rgb(33, 31, 38),
        pill_hover: Color32::from_rgb(44, 41, 50),
        pill_press: Color32::from_rgb(54, 48, 60),
        pill_border: Color32::from_rgb(52, 48, 60),
        track_bg: Color32::from_rgb(48, 45, 54),
        toggle_on_bg: Color32::from_rgb(56, 26, 34),
        border: Color32::from_rgb(48, 44, 56),
        border_accent: Color32::from_rgb(138, 48, 68),
        text: Color32::from_rgb(242, 240, 245),
        muted: Color32::from_rgb(149, 143, 158),
        subtle: Color32::from_rgb(104, 98, 114),
        accent: Color32::from_rgb(224, 70, 94),
        accent_hover: Color32::from_rgb(240, 86, 110),
        accent_press: Color32::from_rgb(176, 44, 66),
        gold: Color32::from_rgb(230, 172, 78),
        green: Color32::from_rgb(68, 186, 130),
        red: Color32::from_rgb(224, 84, 96),
        blue: Color32::from_rgb(85, 164, 232),
    },
    // 1: MidnightBlue ("Полночь")
    ThemePalette {
        sidebar_bg: Color32::from_rgb(13, 18, 28),
        bg: Color32::from_rgb(16, 22, 34),
        card: Color32::from_rgb(22, 30, 45),
        card_hero: Color32::from_rgb(20, 34, 56),
        card_alt: Color32::from_rgb(29, 39, 58),
        hover: Color32::from_rgb(38, 50, 74),
        active: Color32::from_rgb(34, 46, 68),
        press: Color32::from_rgb(32, 52, 86),
        pill_bg: Color32::from_rgb(25, 34, 50),
        pill_hover: Color32::from_rgb(36, 48, 70),
        pill_press: Color32::from_rgb(46, 62, 88),
        pill_border: Color32::from_rgb(46, 62, 90),
        track_bg: Color32::from_rgb(40, 52, 76),
        toggle_on_bg: Color32::from_rgb(24, 44, 74),
        border: Color32::from_rgb(42, 56, 82),
        border_accent: Color32::from_rgb(64, 128, 214),
        text: Color32::from_rgb(238, 244, 252),
        muted: Color32::from_rgb(144, 162, 188),
        subtle: Color32::from_rgb(96, 116, 144),
        accent: Color32::from_rgb(74, 152, 246),
        accent_hover: Color32::from_rgb(96, 168, 254),
        accent_press: Color32::from_rgb(52, 120, 210),
        gold: Color32::from_rgb(236, 182, 82),
        green: Color32::from_rgb(68, 198, 144),
        red: Color32::from_rgb(232, 92, 104),
        blue: Color32::from_rgb(98, 178, 252),
    },
    // 2: Burgundy ("Бургунди")
    ThemePalette {
        sidebar_bg: Color32::from_rgb(20, 12, 16),
        bg: Color32::from_rgb(24, 14, 19),
        card: Color32::from_rgb(35, 20, 27),
        card_hero: Color32::from_rgb(47, 22, 34),
        card_alt: Color32::from_rgb(45, 26, 35),
        hover: Color32::from_rgb(60, 32, 45),
        active: Color32::from_rgb(54, 28, 40),
        press: Color32::from_rgb(76, 32, 50),
        pill_bg: Color32::from_rgb(42, 23, 32),
        pill_hover: Color32::from_rgb(58, 30, 43),
        pill_press: Color32::from_rgb(72, 36, 52),
        pill_border: Color32::from_rgb(86, 40, 58),
        track_bg: Color32::from_rgb(56, 32, 44),
        toggle_on_bg: Color32::from_rgb(82, 26, 46),
        border: Color32::from_rgb(72, 36, 51),
        border_accent: Color32::from_rgb(132, 52, 78),
        text: Color32::from_rgb(246, 238, 242),
        muted: Color32::from_rgb(168, 138, 152),
        subtle: Color32::from_rgb(122, 92, 106),
        accent: Color32::from_rgb(176, 48, 84),
        accent_hover: Color32::from_rgb(202, 66, 104),
        accent_press: Color32::from_rgb(138, 34, 64),
        gold: Color32::from_rgb(232, 178, 86),
        green: Color32::from_rgb(76, 194, 138),
        red: Color32::from_rgb(224, 78, 96),
        blue: Color32::from_rgb(98, 166, 236),
    },
    // 3: VoidAmethyst ("Пустота")
    ThemePalette {
        sidebar_bg: Color32::from_rgb(18, 14, 25),
        bg: Color32::from_rgb(22, 17, 30),
        card: Color32::from_rgb(29, 23, 39),
        card_hero: Color32::from_rgb(36, 24, 54),
        card_alt: Color32::from_rgb(38, 30, 52),
        hover: Color32::from_rgb(48, 38, 66),
        active: Color32::from_rgb(44, 34, 60),
        press: Color32::from_rgb(64, 38, 92),
        pill_bg: Color32::from_rgb(34, 27, 47),
        pill_hover: Color32::from_rgb(46, 37, 63),
        pill_press: Color32::from_rgb(58, 46, 80),
        pill_border: Color32::from_rgb(58, 46, 80),
        track_bg: Color32::from_rgb(52, 42, 70),
        toggle_on_bg: Color32::from_rgb(52, 30, 82),
        border: Color32::from_rgb(54, 44, 74),
        border_accent: Color32::from_rgb(132, 82, 216),
        text: Color32::from_rgb(244, 240, 252),
        muted: Color32::from_rgb(156, 144, 178),
        subtle: Color32::from_rgb(108, 96, 132),
        accent: Color32::from_rgb(168, 104, 252),
        accent_hover: Color32::from_rgb(186, 126, 255),
        accent_press: Color32::from_rgb(132, 76, 214),
        gold: Color32::from_rgb(236, 180, 84),
        green: Color32::from_rgb(72, 194, 142),
        red: Color32::from_rgb(234, 88, 114),
        blue: Color32::from_rgb(112, 166, 248),
    },
    // 4: ImmortalGold ("Золото")
    ThemePalette {
        sidebar_bg: Color32::from_rgb(19, 17, 15),
        bg: Color32::from_rgb(23, 20, 18),
        card: Color32::from_rgb(31, 27, 23),
        card_hero: Color32::from_rgb(42, 33, 20),
        card_alt: Color32::from_rgb(41, 36, 30),
        hover: Color32::from_rgb(52, 45, 37),
        active: Color32::from_rgb(46, 40, 32),
        press: Color32::from_rgb(72, 56, 28),
        pill_bg: Color32::from_rgb(36, 32, 27),
        pill_hover: Color32::from_rgb(48, 42, 35),
        pill_press: Color32::from_rgb(60, 52, 42),
        pill_border: Color32::from_rgb(64, 55, 43),
        track_bg: Color32::from_rgb(54, 47, 38),
        toggle_on_bg: Color32::from_rgb(64, 48, 22),
        border: Color32::from_rgb(62, 54, 42),
        border_accent: Color32::from_rgb(176, 132, 48),
        text: Color32::from_rgb(248, 244, 236),
        muted: Color32::from_rgb(168, 156, 138),
        subtle: Color32::from_rgb(118, 108, 94),
        accent: Color32::from_rgb(228, 168, 54),
        accent_hover: Color32::from_rgb(242, 186, 74),
        accent_press: Color32::from_rgb(184, 132, 38),
        gold: Color32::from_rgb(242, 190, 82),
        green: Color32::from_rgb(78, 192, 134),
        red: Color32::from_rgb(228, 86, 92),
        blue: Color32::from_rgb(94, 168, 232),
    },
];

static ACTIVE_THEME_IDX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn set_active_app_theme(theme: AppTheme) {
    ACTIVE_THEME_IDX.store(theme as usize, std::sync::atomic::Ordering::Relaxed);
}

#[allow(dead_code)]
pub fn active_app_theme() -> AppTheme {
    AppTheme::ALL
        .get(ACTIVE_THEME_IDX.load(std::sync::atomic::Ordering::Relaxed))
        .copied()
        .unwrap_or_default()
}

pub fn active_theme_palette() -> &'static ThemePalette {
    let idx = ACTIVE_THEME_IDX
        .load(std::sync::atomic::Ordering::Relaxed)
        .min(THEMES.len() - 1);
    &THEMES[idx]
}

pub mod palette {
    use super::active_theme_palette;
    use eframe::egui::Color32;

    pub fn sidebar_bg() -> Color32 { active_theme_palette().sidebar_bg }
    pub fn bg() -> Color32 { active_theme_palette().bg }
    pub fn card() -> Color32 { active_theme_palette().card }
    pub fn card_hero() -> Color32 { active_theme_palette().card_hero }
    pub fn card_alt() -> Color32 { active_theme_palette().card_alt }
    pub fn hover() -> Color32 { active_theme_palette().hover }
    pub fn active() -> Color32 { active_theme_palette().active }
    pub fn press() -> Color32 { active_theme_palette().press }
    pub fn pill_bg() -> Color32 { active_theme_palette().pill_bg }
    pub fn pill_hover() -> Color32 { active_theme_palette().pill_hover }
    pub fn pill_press() -> Color32 { active_theme_palette().pill_press }
    pub fn pill_border() -> Color32 { active_theme_palette().pill_border }
    pub fn track_bg() -> Color32 { active_theme_palette().track_bg }
    pub fn toggle_on_bg() -> Color32 { active_theme_palette().toggle_on_bg }
    pub fn border() -> Color32 { active_theme_palette().border }
    pub fn border_crimson() -> Color32 { active_theme_palette().border_accent }

    pub fn text() -> Color32 { active_theme_palette().text }
    pub fn muted() -> Color32 { active_theme_palette().muted }
    pub fn subtle() -> Color32 { active_theme_palette().subtle }

    pub fn crimson() -> Color32 { active_theme_palette().accent }
    pub fn accent_hover() -> Color32 { active_theme_palette().accent_hover }
    pub fn accent_press() -> Color32 { active_theme_palette().accent_press }
    pub fn gold() -> Color32 { active_theme_palette().gold }
    pub fn green() -> Color32 { active_theme_palette().green }
    pub fn red() -> Color32 { active_theme_palette().red }
    pub fn blue() -> Color32 { active_theme_palette().blue }
}

/// Minimal outlined user-account silhouette icon.
pub fn draw_account_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.6_f32, color);
    painter.circle_stroke(Pos2::new(c.x, c.y - 3.2), 3.6, s);
    let shoulder = vec![
        Pos2::new(c.x - 6.3, c.y + 6.4),
        Pos2::new(c.x - 5.4, c.y + 3.4),
        Pos2::new(c.x - 2.6, c.y + 1.9),
        Pos2::new(c.x + 2.6, c.y + 1.9),
        Pos2::new(c.x + 5.4, c.y + 3.4),
        Pos2::new(c.x + 6.3, c.y + 6.4),
    ];
    painter.add(egui::Shape::line(shoulder, s));
}

/// Outlined eye icon for password visibility toggle.
pub fn draw_eye_icon(painter: &egui::Painter, c: Pos2, revealed: bool, color: Color32) {
    let s = Stroke::new(1.45_f32, color);
    let mut upper = Vec::with_capacity(9);
    let mut lower = Vec::with_capacity(9);
    for i in 0..=8 {
        let t = i as f32 / 8.0;
        let x = egui::lerp((c.x - 7.0)..=(c.x + 7.0), t);
        let arc = (std::f32::consts::PI * t).sin() * 4.4;
        upper.push(Pos2::new(x, c.y - arc));
        lower.push(Pos2::new(x, c.y + arc));
    }
    painter.add(egui::Shape::line(upper, s));
    painter.add(egui::Shape::line(lower, s));
    painter.circle_stroke(c, 2.2, s);
    if !revealed {
        painter.line_segment(
            [Pos2::new(c.x - 6.2, c.y + 5.2), Pos2::new(c.x + 6.2, c.y - 5.2)],
            s,
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarIcon {
    Home,
    Meta,
    Draft,
    Overlay,
    Match,
    MyHeroes,
    Settings,
    Bug,
}

fn cubic_bezier_pt(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    let uuu = uu * u;
    let ttt = tt * t;
    Pos2::new(
        uuu * p0.x + 3.0 * uu * t * p1.x + 3.0 * u * tt * p2.x + ttt * p3.x,
        uuu * p0.y + 3.0 * uu * t * p1.y + 3.0 * u * tt * p2.y + ttt * p3.y,
    )
}

/// Draw crisp vector icons for each left-sidebar navigation tab.
pub fn draw_sidebar_icon(painter: &egui::Painter, c: Pos2, kind: SidebarIcon, color: Color32) {
    let st = Stroke::new(1.6_f32, color);
    let p = |vx: f32, vy: f32| Pos2::new(c.x + (vx - 12.0) * 0.85, c.y + (vy - 12.0) * 0.85);

    match kind {
        SidebarIcon::Home => {
            let house = vec![
                Pos2::new(c.x - 6.8, c.y - 1.6),
                Pos2::new(c.x, c.y - 7.3),
                Pos2::new(c.x + 6.8, c.y - 1.6),
                Pos2::new(c.x + 6.8, c.y + 6.1),
                Pos2::new(c.x + 5.9, c.y + 6.9),
                Pos2::new(c.x - 5.9, c.y + 6.9),
                Pos2::new(c.x - 6.8, c.y + 6.1),
            ];
            painter.add(egui::Shape::closed_line(house, st));
            let door = vec![
                Pos2::new(c.x - 2.3, c.y + 6.9),
                Pos2::new(c.x - 2.3, c.y + 0.3),
                Pos2::new(c.x - 1.7, c.y - 0.3),
                Pos2::new(c.x + 1.7, c.y - 0.3),
                Pos2::new(c.x + 2.3, c.y + 0.3),
                Pos2::new(c.x + 2.3, c.y + 6.9),
            ];
            painter.add(egui::Shape::line(door, st));
        }
        SidebarIcon::Draft => {
            // Foreground sword: top-left to bottom-right
            painter.add(egui::Shape::line(
                vec![
                    p(14.5, 17.5),
                    p(3.0, 6.0),
                    p(3.0, 3.0),
                    p(6.0, 3.0),
                    p(17.5, 14.5),
                ],
                st,
            ));
            painter.line_segment([p(13.0, 19.0), p(19.0, 13.0)], st);
            painter.line_segment([p(16.0, 16.0), p(20.0, 20.0)], st);
            painter.line_segment([p(18.8, 21.2), p(21.2, 18.8)], st);

            // Background sword: top-right to bottom-left (split cleanly under foreground blade)
            painter.add(egui::Shape::line(
                vec![
                    p(13.2, 7.8),
                    p(18.0, 3.0),
                    p(21.0, 3.0),
                    p(21.0, 6.0),
                    p(16.2, 10.8),
                ],
                st,
            ));
            painter.line_segment([p(5.0, 14.0), p(10.0, 19.0)], st);
            painter.line_segment([p(7.5, 16.5), p(4.0, 20.0)], st);
            painter.line_segment([p(2.8, 18.8), p(5.2, 21.2)], st);
        }
        SidebarIcon::Settings => {
            // 6-tooth cog outline with center ring
            let mut pts = Vec::with_capacity(42);
            let r_out = 7.45_f32;
            let r_shoulder = 7.15_f32;
            let r_in = 5.1_f32;
            for k in 0..6 {
                let a0 = -std::f32::consts::FRAC_PI_2 + (k as f32) * std::f32::consts::TAU / 6.0;
                for (da, rad) in [
                    (-0.22, r_in),
                    (-0.19, r_shoulder),
                    (-0.11, r_out),
                    (0.11, r_out),
                    (0.19, r_shoulder),
                    (0.22, r_in),
                    (0.5236, r_in),
                ] {
                    let ang = a0 + da;
                    pts.push(Pos2::new(c.x + ang.cos() * rad, c.y + ang.sin() * rad));
                }
            }
            painter.add(egui::Shape::closed_line(pts, st));
            painter.circle_stroke(c, 2.45, st);
        }
        SidebarIcon::Match => {
            // 5 rising vertical bars + zigzag upward trend line
            let bars = [
                (-6.6_f32, 4.5_f32),
                (-3.3_f32, 1.4_f32),
                (0.0_f32, 3.0_f32),
                (3.3_f32, 1.4_f32),
                (6.6_f32, -1.5_f32),
            ];
            for (bx, top_y) in bars {
                let r = Rect::from_min_max(
                    Pos2::new(c.x + bx - 0.85, c.y + top_y),
                    Pos2::new(c.x + bx + 0.85, c.y + 7.4),
                );
                painter.rect_filled(r, CornerRadius::same(1), color);
            }
            let trend = vec![
                Pos2::new(c.x - 7.1, c.y + 1.9),
                Pos2::new(c.x - 2.6, c.y - 2.8),
                Pos2::new(c.x + 0.7, c.y + 0.2),
                Pos2::new(c.x + 7.2, c.y - 6.5),
            ];
            painter.add(egui::Shape::line(trend, Stroke::new(1.65_f32, color)));
        }
        SidebarIcon::Overlay => {
            let diamond = vec![
                Pos2::new(c.x, c.y - 6.9),
                Pos2::new(c.x + 7.2, c.y - 3.3),
                Pos2::new(c.x, c.y + 0.3),
                Pos2::new(c.x - 7.2, c.y - 3.3),
            ];
            painter.add(egui::Shape::closed_line(diamond, st));
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(c.x - 7.2, c.y + 0.2),
                    Pos2::new(c.x, c.y + 3.8),
                    Pos2::new(c.x + 7.2, c.y + 0.2),
                ],
                st,
            ));
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(c.x - 7.2, c.y + 3.6),
                    Pos2::new(c.x, c.y + 7.2),
                    Pos2::new(c.x + 7.2, c.y + 3.6),
                ],
                st,
            ));
        }
        SidebarIcon::Meta => {
            let map = vec![
                Pos2::new(c.x - 6.9, c.y - 4.4),
                Pos2::new(c.x - 2.3, c.y - 6.6),
                Pos2::new(c.x + 2.3, c.y - 4.4),
                Pos2::new(c.x + 6.9, c.y - 6.6),
                Pos2::new(c.x + 6.9, c.y + 4.4),
                Pos2::new(c.x + 2.3, c.y + 6.6),
                Pos2::new(c.x - 2.3, c.y + 4.4),
                Pos2::new(c.x - 6.9, c.y + 6.6),
            ];
            painter.add(egui::Shape::closed_line(map, st));
            painter.line_segment(
                [Pos2::new(c.x - 2.3, c.y - 6.6), Pos2::new(c.x - 2.3, c.y + 4.4)],
                st,
            );
            painter.line_segment(
                [Pos2::new(c.x + 2.3, c.y - 4.4), Pos2::new(c.x + 2.3, c.y + 6.6)],
                st,
            );
        }
        SidebarIcon::MyHeroes => {
            // Smooth outlined heart matching the My Heroes aesthetic
            let p0 = Pos2::new(0.0, -3.3);
            let p1 = Pos2::new(1.7, -6.5);
            let p2 = Pos2::new(7.2, -6.1);
            let p3 = Pos2::new(7.0, -1.5);
            let q1 = Pos2::new(6.8, 1.5);
            let q2 = Pos2::new(2.9, 4.1);
            let q3 = Pos2::new(0.0, 6.5);

            let mut right_half = Vec::with_capacity(14);
            for i in 0..=6 {
                right_half.push(cubic_bezier_pt(p0, p1, p2, p3, i as f32 / 6.0));
            }
            for i in 1..=6 {
                right_half.push(cubic_bezier_pt(p3, q1, q2, q3, i as f32 / 6.0));
            }
            let mut pts = Vec::with_capacity(right_half.len() * 2);
            for pt in &right_half {
                pts.push(Pos2::new(c.x + pt.x, c.y + pt.y));
            }
            for pt in right_half.iter().rev().skip(1).take(right_half.len().saturating_sub(2)) {
                pts.push(Pos2::new(c.x - pt.x, c.y + pt.y));
            }
            painter.add(egui::Shape::closed_line(pts, st));
        }
        SidebarIcon::Bug => {
            // Antennae
            painter.line_segment([p(8.2, 3.3), p(10.1, 5.4)], st);
            painter.line_segment([p(15.8, 3.3), p(13.9, 5.4)], st);

            // Head arch above thorax collar
            let head_arch = vec![
                p(8.6, 8.6),
                p(9.1, 6.4),
                p(10.4, 5.2),
                p(12.0, 4.9),
                p(13.6, 5.2),
                p(14.9, 6.4),
                p(15.4, 8.6),
            ];
            painter.add(egui::Shape::line(head_arch, st));

            // Beetle body capsule (flat collar at y=8.6 down to rounded bottom at y=20.4)
            let mut body_pts = Vec::with_capacity(14);
            body_pts.push(p(7.2, 8.6));
            body_pts.push(p(16.8, 8.6));
            body_pts.push(p(16.8, 15.2));
            for i in 1..=10 {
                let ang = (i as f32 / 10.0) * std::f32::consts::PI;
                let vx = 12.0 + 4.8 * ang.cos();
                let vy = 15.2 + 5.2 * ang.sin();
                body_pts.push(p(vx, vy));
            }
            painter.add(egui::Shape::closed_line(body_pts, st));

            // Center wing split
            painter.line_segment([p(12.0, 8.6), p(12.0, 20.4)], st);

            // Six angled legs
            painter.add(egui::Shape::line(vec![p(7.2, 10.8), p(5.0, 9.7), p(4.0, 8.0)], st));
            painter.add(egui::Shape::line(vec![p(16.8, 10.8), p(19.0, 9.7), p(20.0, 8.0)], st));
            painter.line_segment([p(7.2, 14.0), p(3.8, 14.0)], st);
            painter.line_segment([p(16.8, 14.0), p(20.2, 14.0)], st);
            painter.add(egui::Shape::line(vec![p(7.4, 17.0), p(5.2, 18.2), p(4.2, 20.0)], st));
            painter.add(egui::Shape::line(vec![p(16.6, 17.0), p(18.8, 18.2), p(19.8, 20.0)], st));
        }
    }
}

pub fn draw_heart_icon(painter: &egui::Painter, c: Pos2, size: f32, filled: bool, color: Color32) {
    let s = size;
    if filled {
        // Two tangent circles + convex bottom diamond wedge -> completely smooth, zero degenerate edges
        let r = s * 0.245;
        let lobe_x = s * 0.21;
        let lobe_y = -s * 0.13;
        let left_c = Pos2::new(c.x - lobe_x, c.y + lobe_y);
        let right_c = Pos2::new(c.x + lobe_x, c.y + lobe_y);
        painter.circle_filled(left_c, r, color);
        painter.circle_filled(right_c, r, color);
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(c.x - s * 0.435, c.y - s * 0.02),
                Pos2::new(c.x, c.y - s * 0.20),
                Pos2::new(c.x + s * 0.435, c.y - s * 0.02),
                Pos2::new(c.x, c.y + s * 0.43),
            ],
            color,
            Stroke::NONE,
        ));
        let shine = Color32::from_rgba_unmultiplied(255, 226, 234, 125);
        painter.circle_filled(Pos2::new(c.x - s * 0.23, c.y - s * 0.16), s * 0.07, shine);
    } else {
        let st = Stroke::new(1.4_f32, color);
        let pts = vec![
            Pos2::new(c.x, c.y + s * 0.42),
            Pos2::new(c.x - s * 0.44, c.y - s * 0.02),
            Pos2::new(c.x - s * 0.42, c.y - s * 0.24),
            Pos2::new(c.x - s * 0.20, c.y - s * 0.36),
            Pos2::new(c.x, c.y - s * 0.16),
            Pos2::new(c.x + s * 0.20, c.y - s * 0.36),
            Pos2::new(c.x + s * 0.42, c.y - s * 0.24),
            Pos2::new(c.x + s * 0.44, c.y - s * 0.02),
        ];
        painter.add(egui::Shape::closed_line(pts, st));
    }
}

pub fn draw_chevron_icon(painter: &egui::Painter, c: Pos2, down: bool, color: Color32) {
    let st = Stroke::new(1.4_f32, color);
    let pts = if down {
        vec![
            Pos2::new(c.x - 3.6, c.y - 1.6),
            Pos2::new(c.x, c.y + 2.0),
            Pos2::new(c.x + 3.6, c.y - 1.6),
        ]
    } else {
        vec![
            Pos2::new(c.x - 1.6, c.y - 3.6),
            Pos2::new(c.x + 2.0, c.y),
            Pos2::new(c.x - 1.6, c.y + 3.6),
        ]
    };
    painter.add(egui::Shape::line(pts, st));
}

pub fn draw_ban_icon(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let s = Stroke::new(1.4_f32, color);
    painter.circle_stroke(c, r, s);
    let d = r * 0.68;
    painter.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)], s);
}

#[allow(dead_code)]
pub fn draw_palette_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.4_f32, color);
    painter.circle_stroke(c, 6.2, s);
    painter.circle_filled(Pos2::new(c.x - 2.3, c.y - 2.2), 1.1, color);
    painter.circle_filled(Pos2::new(c.x + 2.0, c.y - 2.5), 1.1, color);
    painter.circle_filled(Pos2::new(c.x + 2.6, c.y + 1.2), 1.1, color);
    painter.circle_filled(Pos2::new(c.x - 1.5, c.y + 2.4), 1.4, color);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingIcon {
    Eye,
    Resize,
    Layers,
    Keyboard,
    Users,
    Coins,
    Sparkles,
    Speaker,
    Lines,
    WaveBars,
    Speed,
    Bell,
    WardTarget,
    FarmRoute,
    MapFold,
    Pin,
    MiniWindow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapMarkerKind {
    ObsAlly,
    SentryAlly,
    ObsEnemy,
    SentryEnemy,
    LikelyWard,
    FarmLine,
    GankTarget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum AvatarFrame {
    #[serde(alias = "Divine", alias = "Classic", alias = "Crimson")]
    Crystal,
    Gleam,
    #[serde(alias = "Frost")]
    Frostbite,
    #[serde(alias = "Arcana")]
    Blizzard,
    Dire,
    Radiant,
    #[serde(alias = "Void")]
    Starfall,
    #[serde(alias = "Phantom")]
    Vortex,
    #[default]
    #[serde(alias = "Titan")]
    FrozenThrone,
    #[serde(alias = "Immortal")]
    Aegis,
}

impl AvatarFrame {
    pub const ALL: [AvatarFrame; 10] = [
        AvatarFrame::Crystal,
        AvatarFrame::Gleam,
        AvatarFrame::Frostbite,
        AvatarFrame::Blizzard,
        AvatarFrame::Dire,
        AvatarFrame::Radiant,
        AvatarFrame::Starfall,
        AvatarFrame::Vortex,
        AvatarFrame::FrozenThrone,
        AvatarFrame::Aegis,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Crystal => "Кристалл",
            Self::Gleam => "Блеск",
            Self::Frostbite => "Иней",
            Self::Blizzard => "Метелица",
            Self::Dire => "Силы Тьмы",
            Self::Radiant => "Силы Света",
            Self::Starfall => "Звездопад",
            Self::Vortex => "Вихрь",
            Self::FrozenThrone => "Ледяной трон",
            Self::Aegis => "Эгида",
        }
    }

    pub fn accent_color(self) -> Color32 {
        match self {
            Self::Crystal => Color32::from_rgb(76, 152, 248),
            Self::Gleam => Color32::from_rgb(228, 174, 86),
            Self::Frostbite => Color32::from_rgb(148, 198, 226),
            Self::Blizzard => Color32::from_rgb(138, 224, 255),
            Self::Dire => Color32::from_rgb(236, 92, 54),
            Self::Radiant => Color32::from_rgb(112, 212, 134),
            Self::Starfall => Color32::from_rgb(246, 206, 118),
            Self::Vortex => Color32::from_rgb(74, 226, 206),
            Self::FrozenThrone => Color32::from_rgb(122, 212, 255),
            Self::Aegis => Color32::from_rgb(222, 170, 82),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
pub enum NickBadge {
    #[default]
    DoubleDamage,
    TownPortal,
    Winter,
    Roshan,
    Axe,
    AncientApparition,
    WraithKing,
    FacelessVoid,
    DivineRapier,
}

impl NickBadge {
    pub const ALL: [NickBadge; 9] = [
        NickBadge::DoubleDamage,
        NickBadge::TownPortal,
        NickBadge::Winter,
        NickBadge::Roshan,
        NickBadge::Axe,
        NickBadge::AncientApparition,
        NickBadge::WraithKing,
        NickBadge::FacelessVoid,
        NickBadge::DivineRapier,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::DoubleDamage => "Двойной урон",
            Self::TownPortal => "Телепорт",
            Self::Winter => "Зима",
            Self::Roshan => "Рошан",
            Self::Axe => "Axe",
            Self::AncientApparition => "Ancient Apparition",
            Self::WraithKing => "Wraith King",
            Self::FacelessVoid => "Faceless Void",
            Self::DivineRapier => "Рапира",
        }
    }

    pub fn accent_color(self) -> Color32 {
        match self {
            Self::DoubleDamage => Color32::from_rgb(82, 182, 255),
            Self::TownPortal => Color32::from_rgb(110, 198, 240),
            Self::Winter => Color32::from_rgb(138, 212, 246),
            Self::Roshan => Color32::from_rgb(224, 172, 92),
            Self::Axe => Color32::from_rgb(224, 72, 68),
            Self::AncientApparition => Color32::from_rgb(156, 224, 252),
            Self::WraithKing => Color32::from_rgb(82, 212, 148),
            Self::FacelessVoid => Color32::from_rgb(168, 108, 232),
            Self::DivineRapier => Color32::from_rgb(246, 192, 74),
        }
    }
}

pub fn build_nick_badge_texture(ctx: &egui::Context, badge: NickBadge) -> egui::TextureHandle {
    const BADGE_ROSHAN_PNG: &[u8] = include_bytes!("../../assets/badges/badge_roshan.png");
    const BADGE_AXE_PNG: &[u8] = include_bytes!("../../assets/badges/badge_axe.png");
    const BADGE_AA_PNG: &[u8] = include_bytes!("../../assets/badges/badge_aa.png");
    const BADGE_WK_PNG: &[u8] = include_bytes!("../../assets/badges/badge_wk.png");
    const BADGE_VOID_PNG: &[u8] = include_bytes!("../../assets/badges/badge_void.png");
    const BADGE_RAPIER_PNG: &[u8] = include_bytes!("../../assets/badges/badge_rapier.png");

    let embedded_png = match badge {
        NickBadge::Roshan => Some(BADGE_ROSHAN_PNG),
        NickBadge::Axe => Some(BADGE_AXE_PNG),
        NickBadge::AncientApparition => Some(BADGE_AA_PNG),
        NickBadge::WraithKing => Some(BADGE_WK_PNG),
        NickBadge::FacelessVoid => Some(BADGE_VOID_PNG),
        NickBadge::DivineRapier => Some(BADGE_RAPIER_PNG),
        _ => None,
    };

    if let Some(bytes) = embedded_png {
        if let Ok(dyn_img) = image::load_from_memory(bytes) {
            let rgba = dyn_img.into_rgba8();
            let (w, h) = rgba.dimensions();
            let cimg = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
            return ctx.load_texture(
                format!("nick_badge_png_{}", badge.label()),
                cimg,
                egui::TextureOptions::LINEAR,
            );
        }
    }

    // High-detail 24x24 pixel-art sprites for Double Damage, Town Portal, and Winter
    let rows: [&str; 24] = match badge {
        NickBadge::DoubleDamage => [
            "..........kk............",
            ".........kCCk...........",
            "........kCWWCk....sk....",
            "........kCWWBk...kCCk...",
            "........kCBWBk..kCWWk...",
            "....sk..kBBWBk..kCBbk...",
            "...kCCk.kBBBbk..kBBbk...",
            "..kCWWk.kBBbbk.kBBbdk...",
            "..kCBWBkkBBbdk.kBbbdk...",
            "..kBBBBkDBbbdkkBbddk....",
            "...kBBBddBdddkDBddk.c...",
            "s..kDBBddDdddDBddk......",
            "...kDDBdddddddddk.......",
            "....kDDdddddddddk.......",
            "....kDDddddddDddk..c....",
            ".....kddDdddDddk........",
            ".....kddddDdddk.........",
            "......kdddddddk.........",
            ".......kdddddk..........",
            "......sk.kkk..sk........",
            ".....kck.....kck........",
            "......k.......k.........",
            "........................",
            "........................",
        ],
        NickBadge::TownPortal => [
            "........................",
            ".......kkkkkkkkkk.......",
            "......kBBBBBBBBBBk......",
            ".....kBBBBddddBBBBk.....",
            ".....kBBBdKKKKdBBBk.....",
            ".....kBBdKKBBKKdBBk.....",
            ".....kBBdKBBBBKdBBk.....",
            ".....kBBBdKBBKdBBBk.....",
            "......kBBdKKKdBBBk......",
            "......kBBBddddBBk.......",
            "......kBBBBBBBBk........",
            ".....kBBBBBBBBdk........",
            "....kBBBBBBBBdk.........",
            "....kBBBBBBBdk..........",
            "....kBBdddddk...........",
            "...kcCkkkkkkCck.........",
            "..kCCCccccccCCCk........",
            ".kCCWWWWCCWWWWCCk.......",
            ".kCCCCCCCCCCCCCCk.......",
            "..kbCCCCCCCCCCbk........",
            "...kbbbbbbbbbbk.........",
            ".....kkkkkkkk...........",
            "........................",
            "........................",
        ],
        NickBadge::Winter | _ => [
            "....kk............kk....",
            "...kSSk..........kSSk...",
            "...kGGk..........kGGk...",
            "..kSGGgk........kgGGSk..",
            "..kGGggk..kkkk..kggGGk..",
            "..kGGgkdCCWWWWCCdkgGGk..",
            "..kGGgkCCWWWWWWCCkgGGk..",
            "..kSGgkCWWBBBBWWCkgGSk..",
            "...kGgkCBBCCCCBBCkgGk...",
            "...kGgkBBBBBBBBBBkgGk...",
            "....kgkdBBBBBBBBdkgk....",
            "....kGgkdBBddBBdkgGk....",
            "....kGGgkddddddkgGGk....",
            ".....kGGkkkkkkkkGGk.....",
            "......kGGGGGGGGGGk......",
            ".......kGGGGGGGGk.......",
            ".......kggGGGGggk.......",
            "........kggGGggk........",
            ".........kSSSSk.........",
            ".........kggggk.........",
            "..........kkkk..........",
            "........................",
            "........................",
            "........................",
        ],
    };

    let color_of = |ch: u8, badge: NickBadge| -> Color32 {
        match (badge, ch) {
            (_, b'.') => Color32::TRANSPARENT,
            (_, b'k') => Color32::from_rgb(16, 20, 30),
            (_, b'K') => Color32::from_rgb(56, 42, 32),
            (_, b'W') => Color32::from_rgb(240, 250, 255),
            (NickBadge::DoubleDamage, b'C') => Color32::from_rgb(162, 234, 255),
            (NickBadge::DoubleDamage, b'c') => Color32::from_rgb(118, 212, 255),
            (NickBadge::DoubleDamage, b's') => Color32::from_rgb(92, 194, 255),
            (NickBadge::DoubleDamage, b'B') => Color32::from_rgb(64, 158, 252),
            (NickBadge::DoubleDamage, b'b') => Color32::from_rgb(36, 118, 224),
            (NickBadge::DoubleDamage, b'D') => Color32::from_rgb(24, 82, 184),
            (NickBadge::DoubleDamage, b'd') => Color32::from_rgb(16, 52, 128),

            (NickBadge::TownPortal, b'B') => Color32::from_rgb(226, 200, 154),
            (NickBadge::TownPortal, b'd') => Color32::from_rgb(138, 112, 78),
            (NickBadge::TownPortal, b'C') => Color32::from_rgb(86, 192, 242),
            (NickBadge::TownPortal, b'c') => Color32::from_rgb(56, 148, 212),
            (NickBadge::TownPortal, b'b') => Color32::from_rgb(30, 88, 148),

            (_, b'S') => Color32::from_rgb(208, 220, 234),
            (_, b'G') => Color32::from_rgb(136, 150, 166),
            (_, b'g') => Color32::from_rgb(82, 94, 110),
            (_, b'C') => Color32::from_rgb(154, 228, 255),
            (_, b'B') => Color32::from_rgb(66, 156, 234),
            (_, b'd') => Color32::from_rgb(38, 96, 168),
            _ => Color32::TRANSPARENT,
        }
    };

    let mut rgba = Vec::with_capacity(24 * 24 * 4);
    for row in rows {
        let bytes = row.as_bytes();
        for x in 0..24 {
            let b = bytes.get(x).copied().unwrap_or(b'.');
            let c = color_of(b, badge);
            rgba.extend_from_slice(&[c.r(), c.g(), c.b(), c.a()]);
        }
    }
    let img = egui::ColorImage::from_rgba_unmultiplied([24, 24], &rgba);
    ctx.load_texture(
        format!("nick_badge_24_{}", badge.label()),
        img,
        egui::TextureOptions::NEAREST,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum BannerBackground {
    #[default]
    Cobalt,
    Crimson,
    DireForge,
    RadiantForest,
    ArcanaNebula,
    ImmortalGold,
}

impl BannerBackground {
    pub const ALL: [BannerBackground; 6] = [
        BannerBackground::Cobalt,
        BannerBackground::Crimson,
        BannerBackground::DireForge,
        BannerBackground::RadiantForest,
        BannerBackground::ArcanaNebula,
        BannerBackground::ImmortalGold,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cobalt => "Кобальт",
            Self::Crimson => "Алая дымка",
            Self::DireForge => "Тьма",
            Self::RadiantForest => "Свет",
            Self::ArcanaNebula => "Туманность",
            Self::ImmortalGold => "Триумф",
        }
    }

    pub fn colors(self) -> (Color32, Color32, Color32, Color32) {
        // (left, right, accent_glow, border)
        match self {
            Self::Cobalt => (
                Color32::from_rgb(18, 26, 40),
                Color32::from_rgb(24, 34, 52),
                Color32::from_rgb(66, 128, 212),
                Color32::from_rgb(56, 76, 102),
            ),
            Self::Crimson => (
                Color32::from_rgb(38, 16, 24),
                Color32::from_rgb(20, 17, 24),
                Color32::from_rgb(224, 66, 94),
                Color32::from_rgb(122, 46, 66),
            ),
            Self::DireForge => (
                Color32::from_rgb(36, 18, 14),
                Color32::from_rgb(22, 16, 20),
                Color32::from_rgb(242, 114, 52),
                Color32::from_rgb(126, 62, 40),
            ),
            Self::RadiantForest => (
                Color32::from_rgb(14, 34, 28),
                Color32::from_rgb(18, 24, 32),
                Color32::from_rgb(64, 204, 140),
                Color32::from_rgb(46, 104, 82),
            ),
            Self::ArcanaNebula => (
                Color32::from_rgb(24, 18, 46),
                Color32::from_rgb(15, 30, 44),
                Color32::from_rgb(146, 108, 255),
                Color32::from_rgb(86, 72, 144),
            ),
            Self::ImmortalGold => (
                Color32::from_rgb(36, 28, 16),
                Color32::from_rgb(22, 20, 26),
                Color32::from_rgb(238, 186, 72),
                Color32::from_rgb(128, 98, 46),
            ),
        }
    }
}

pub fn build_banner_bg_shape(
    rect: Rect,
    corner_r: f32,
    theme: BannerBackground,
    time_sec: f64,
    _hovered: bool,
) -> egui::Shape {
    let t = time_sec as f32;
    let (c_left, c_right, glow, _) = theme.colors();
    let cols = 20usize;
    let rows = 6usize;
    let mut mesh = egui::epaint::Mesh::default();
    let hw = rect.width() * 0.5;
    let hh = rect.height() * 0.5;
    let cr = corner_r.min(hw).min(hh);
    let glow_cx = 0.22 + 0.06 * (t * 0.65).sin();

    for ry in 0..=rows {
        let v = ry as f32 / rows as f32;
        let y = rect.top() + v * rect.height();
        for rx in 0..=cols {
            let u = rx as f32 / cols as f32;
            let x = rect.left() + u * rect.width();

            // Base horizontal gradient + moving soft highlight bloom
            let mut r = egui::lerp(c_left.r() as f32..=c_right.r() as f32, u);
            let mut g = egui::lerp(c_left.g() as f32..=c_right.g() as f32, u);
            let mut b = egui::lerp(c_left.b() as f32..=c_right.b() as f32, u);

            let dx = (u - glow_cx) * 1.4;
            let dy = (v - 0.5) * 1.1;
            let bloom = (1.0 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0).powi(2) * 0.28;
            r = (r + (glow.r() as f32 - r) * bloom).clamp(0.0, 255.0);
            g = (g + (glow.g() as f32 - g) * bloom).clamp(0.0, 255.0);
            b = (b + (glow.b() as f32 - b) * bloom).clamp(0.0, 255.0);

            // Exact rounded-rect SDF coverage so gradient respects corner radius cleanly
            let sdx = (x - rect.center().x).abs() - (hw - cr);
            let sdy = (y - rect.center().y).abs() - (hh - cr);
            let dist = sdx.max(0.0).hypot(sdy.max(0.0)) + sdx.max(sdy).min(0.0) - cr;
            let alpha = ((0.6 - dist).clamp(0.0, 1.0) * 255.0).round() as u8;

            mesh.vertices.push(egui::epaint::Vertex {
                pos: Pos2::new(x, y),
                uv: Pos2::ZERO,
                color: Color32::from_rgba_unmultiplied(r as u8, g as u8, b as u8, alpha),
            });
        }
    }

    let stride = (cols + 1) as u32;
    for ry in 0..(rows as u32) {
        for rx in 0..(cols as u32) {
            let i0 = ry * stride + rx;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            mesh.indices.extend_from_slice(&[i0, i1, i3, i0, i3, i2]);
        }
    }

    let mut out = vec![egui::Shape::mesh(mesh)];

    // Subtle animated atmospheric particles safely inset inside rounded rect
    let inner = rect.shrink(12.0);
    if inner.width() > 24.0 && inner.height() > 12.0 {
        for i in 0..7 {
            let fi = i as f32;
            let fx = ((0.14 + fi * 0.13 + (t * (0.015 + fi * 0.003)).fract()) % 0.92 + 0.04)
                * inner.width();
            let fy_wave = 0.5 + 0.36 * (t * (0.7 + fi * 0.17) + fi * 1.9).sin();
            let fy = fy_wave * inner.height();
            let p_alpha = ((0.35 + 0.30 * (t * 1.6 + fi).sin()) * 90.0).round() as u8;
            let pr = 1.4 + (i % 3) as f32 * 0.6;
            out.push(egui::Shape::circle_filled(
                Pos2::new(inner.left() + fx, inner.top() + fy),
                pr,
                Color32::from_rgba_unmultiplied(glow.r(), glow.g(), glow.b(), p_alpha),
            ));
        }
    }

    egui::Shape::Vec(out)
}

pub fn draw_camera_icon(painter: &egui::Painter, c: Pos2, size: f32, color: Color32) {
    let w = size;
    let h = size * 0.72;
    let body = Rect::from_center_size(Pos2::new(c.x, c.y + size * 0.06), Vec2::new(w, h));
    painter.rect_stroke(
        body,
        CornerRadius::same((size * 0.16).round() as u8),
        Stroke::new(1.5_f32, color),
        egui::StrokeKind::Inside,
    );
    // Top viewfinder bump
    let top = vec![
        Pos2::new(c.x - w * 0.24, body.top()),
        Pos2::new(c.x - w * 0.14, body.top() - h * 0.24),
        Pos2::new(c.x + w * 0.14, body.top() - h * 0.24),
        Pos2::new(c.x + w * 0.24, body.top()),
    ];
    painter.add(egui::Shape::line(top, Stroke::new(1.4_f32, color)));
    painter.circle_stroke(body.center(), h * 0.27, Stroke::new(1.4_f32, color));
}

fn pt_on(c: Pos2, ang: f32, r: f32) -> Pos2 {
    Pos2::new(c.x + ang.cos() * r, c.y + ang.sin() * r)
}

#[allow(clippy::too_many_arguments)]
fn draw_faceted_crystal(
    painter: &egui::Painter,
    base: Pos2,
    angle: f32,
    len: f32,
    half_w: f32,
    dark_c: Color32,
    mid_c: Color32,
    hi_c: Color32,
) {
    let dir = Vec2::new(angle.cos(), angle.sin());
    let perp = Vec2::new(-dir.y, dir.x);
    let tip = base + dir * len;
    let mid_spine = base + dir * (len * 0.45);
    let left = base + dir * (len * 0.18) - perp * half_w;
    let right = base + dir * (len * 0.18) + perp * half_w;
    painter.add(egui::Shape::convex_polygon(
        vec![base, left, tip, mid_spine],
        hi_c,
        Stroke::new(0.7_f32, dark_c),
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![base, mid_spine, tip, right],
        mid_c,
        Stroke::new(0.7_f32, dark_c),
    ));
}

fn draw_diamond_gem(
    painter: &egui::Painter,
    c: Pos2,
    rx: f32,
    ry: f32,
    outer_col: Color32,
    inner_col: Color32,
    rim_col: Color32,
) {
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x, c.y - ry),
            Pos2::new(c.x + rx, c.y),
            Pos2::new(c.x, c.y + ry),
            Pos2::new(c.x - rx, c.y),
        ],
        outer_col,
        Stroke::new(0.8_f32, rim_col),
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x, c.y - ry * 0.55),
            Pos2::new(c.x + rx * 0.55, c.y),
            Pos2::new(c.x, c.y + ry * 0.55),
            Pos2::new(c.x - rx * 0.55, c.y),
        ],
        inner_col,
        Stroke::NONE,
    ));
}

fn draw_laurel_leaf(
    painter: &egui::Painter,
    c: Pos2,
    tangent_ang: f32,
    len: f32,
    half_w: f32,
    dark_c: Color32,
    mid_c: Color32,
    hi_c: Color32,
) {
    let dir = Vec2::new(tangent_ang.cos(), tangent_ang.sin());
    let n = Vec2::new(-dir.y, dir.x);
    let p0 = c - dir * (len * 0.45);
    let p1 = c + n * half_w;
    let p2 = c + dir * (len * 0.65);
    let p3 = c - n * half_w;
    painter.add(egui::Shape::convex_polygon(
        vec![p0, p1, p2, p3],
        mid_c,
        Stroke::new(0.75_f32, dark_c),
    ));
    painter.line_segment([p0, p2], Stroke::new(0.75_f32, hi_c));
}

fn draw_four_point_star(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let hw = (r * 0.28).max(0.8);
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x, c.y - r),
            Pos2::new(c.x + hw, c.y),
            Pos2::new(c.x, c.y + r),
            Pos2::new(c.x - hw, c.y),
        ],
        color,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x - r, c.y),
            Pos2::new(c.x, c.y + hw),
            Pos2::new(c.x + r, c.y),
            Pos2::new(c.x, c.y - hw),
        ],
        color,
        Stroke::NONE,
    ));
}

#[allow(clippy::too_many_arguments)]
fn draw_swirl_arc(
    painter: &egui::Painter,
    c: Pos2,
    r0: f32,
    r1: f32,
    a0: f32,
    sweep: f32,
    steps: usize,
    head_w: f32,
    head_c: Color32,
    tail_c: Color32,
) {
    for i in 0..steps {
        let f0 = i as f32 / steps as f32;
        let f1 = (i + 1) as f32 / steps as f32;
        let rad0 = egui::lerp(r0..=r1, f0);
        let rad1 = egui::lerp(r0..=r1, f1);
        let ang0 = a0 + sweep * f0;
        let ang1 = a0 + sweep * f1;
        let w = (head_w * (1.0 - f0 * 0.85)).max(0.6);
        let r = egui::lerp(head_c.r() as f32..=tail_c.r() as f32, f0) as u8;
        let g = egui::lerp(head_c.g() as f32..=tail_c.g() as f32, f0) as u8;
        let b = egui::lerp(head_c.b() as f32..=tail_c.b() as f32, f0) as u8;
        let a = ((head_c.a() as f32) * (1.0 - f0 * 0.90)).round() as u8;
        painter.line_segment(
            [pt_on(c, ang0, rad0), pt_on(c, ang1, rad1)],
            Stroke::new(w, Color32::from_rgba_unmultiplied(r, g, b, a)),
        );
    }
}

fn draw_beveled_metal_ring(
    painter: &egui::Painter,
    c: Pos2,
    radius: f32,
    shadow: Color32,
    mid: Color32,
    hi: Color32,
    glint_ang: f32,
    glint_col: Color32,
) {
    let s = (radius / 22.0).clamp(0.65, 1.3);
    painter.circle_stroke(c, radius + 2.1 * s, Stroke::new(3.2 * s, shadow));
    painter.circle_stroke(c, radius + 1.5 * s, Stroke::new(2.2 * s, mid));
    painter.circle_stroke(c, radius + 0.3 * s, Stroke::new(1.0 * s, hi));
    // Traveling specular metallic sheen along ring
    draw_swirl_arc(
        painter,
        c,
        radius + 1.6 * s,
        radius + 1.6 * s,
        glint_ang,
        1.15,
        8,
        1.8 * s,
        glint_col,
        mid,
    );
    draw_swirl_arc(
        painter,
        c,
        radius + 1.6 * s,
        radius + 1.6 * s,
        glint_ang + std::f32::consts::PI,
        1.0,
        8,
        1.6 * s,
        glint_col,
        mid,
    );
}

pub fn draw_profile_avatar(
    painter: &egui::Painter,
    c: Pos2,
    radius: f32,
    frame: Option<AvatarFrame>,
    photo_tex: Option<&egui::TextureHandle>,
    hover_t: f32,
    time_sec: f64,
) {
    let t = time_sec as f32;
    let s = (radius / 22.0).clamp(0.65, 1.3);
    let pulse = 0.5 + 0.5 * (t * 2.2).sin();

    // 1. Frame animated outer aura halo (only when frame is equipped)
    if let Some(f) = frame {
        let halo_col = match f {
            AvatarFrame::Crystal => Color32::from_rgba_unmultiplied(64, 148, 248, (22.0 + 24.0 * pulse) as u8),
            AvatarFrame::Gleam => Color32::from_rgba_unmultiplied(228, 174, 82, (20.0 + 22.0 * pulse) as u8),
            AvatarFrame::Frostbite => Color32::from_rgba_unmultiplied(142, 206, 236, (20.0 + 20.0 * pulse) as u8),
            AvatarFrame::Blizzard => Color32::from_rgba_unmultiplied(128, 218, 255, (24.0 + 26.0 * pulse) as u8),
            AvatarFrame::Dire => Color32::from_rgba_unmultiplied(232, 78, 42, (26.0 + 28.0 * pulse) as u8),
            AvatarFrame::Radiant => Color32::from_rgba_unmultiplied(102, 208, 128, (22.0 + 24.0 * pulse) as u8),
            AvatarFrame::Starfall => Color32::from_rgba_unmultiplied(244, 198, 96, (22.0 + 24.0 * pulse) as u8),
            AvatarFrame::Vortex => Color32::from_rgba_unmultiplied(64, 224, 202, (24.0 + 26.0 * pulse) as u8),
            AvatarFrame::FrozenThrone => Color32::from_rgba_unmultiplied(104, 208, 255, (28.0 + 28.0 * pulse) as u8),
            AvatarFrame::Aegis => Color32::from_rgba_unmultiplied(222, 168, 72, (24.0 + 24.0 * pulse) as u8),
        };
        painter.circle_filled(c, radius + (5.8 + 1.5 * pulse) * s, halo_col);
    }

    // 2. Interior: uploaded circular photo or crisp "A" monogram
    painter.circle_filled(c, radius, Color32::from_rgb(48, 50, 58));
    if let Some(tex) = photo_tex {
        let img_rect = Rect::from_center_size(c, Vec2::splat(radius * 2.0));
        painter.image(
            tex.id(),
            img_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        painter.text(
            c,
            egui::Align2::CENTER_CENTER,
            "A",
            FontId::new((radius * 0.80).max(11.0), egui::FontFamily::Proportional),
            palette::text(),
        );
    }

    // 3. Hover photo-upload prompt overlay inside the avatar circle (behind outer 3D frame)
    if hover_t > 0.02 {
        let mask_a = (196.0 * hover_t).round() as u8;
        let fg_a = (248.0 * hover_t).round() as u8;
        painter.circle_filled(c, radius - 0.5, Color32::from_rgba_unmultiplied(14, 15, 22, mask_a));
        let fg = Color32::from_rgba_unmultiplied(245, 244, 252, fg_a);
        draw_camera_icon(painter, Pos2::new(c.x, c.y - radius * 0.16), radius * 0.64, fg);
        if radius >= 20.0 {
            painter.text(
                Pos2::new(c.x, c.y + radius * 0.36),
                egui::Align2::CENTER_CENTER,
                "Фото",
                FontId::new((radius * 0.34).clamp(8.5, 11.0), egui::FontFamily::Proportional),
                fg,
            );
        }
    }

    // 4. Sculpted ornate animated Dota-themed ring frames (or clean subtle hairline if removed)
    let Some(frame) = frame else {
        painter.circle_stroke(c, radius, Stroke::new(1.0_f32, palette::border()));
        return;
    };
    match frame {
        AvatarFrame::Crystal => {
            draw_beveled_metal_ring(
                painter,
                c,
                radius,
                Color32::from_rgb(24, 30, 44),
                Color32::from_rgb(76, 90, 116),
                Color32::from_rgb(138, 160, 198),
                t * 1.1,
                Color32::from_rgba_unmultiplied(140, 212, 255, 210),
            );
            let dark = Color32::from_rgb(18, 44, 98);
            let mid = Color32::from_rgb(56, 134, 242);
            let hi = Color32::from_rgb(142, 214, 255);
            for side in [-1.0_f32, 1.0] {
                let a_main = (-90.0 + side * 44.0).to_radians();
                let a_sub = (-90.0 + side * 56.0).to_radians();
                draw_faceted_crystal(
                    painter,
                    pt_on(c, a_main, radius + 0.5 * s),
                    a_main - side * 0.18,
                    (7.8 + 0.7 * pulse) * s,
                    2.6 * s,
                    dark,
                    mid,
                    hi,
                );
                draw_faceted_crystal(
                    painter,
                    pt_on(c, a_sub, radius + 0.8 * s),
                    a_sub - side * 0.05,
                    5.2 * s,
                    1.9 * s,
                    dark,
                    mid,
                    hi,
                );
            }
            draw_diamond_gem(
                painter,
                Pos2::new(c.x, c.y + radius + 1.4 * s),
                2.2 * s,
                2.8 * s,
                mid,
                hi,
                dark,
            );
        }
        AvatarFrame::Gleam => {
            let outline = Color32::from_rgb(44, 30, 18);
            let bronze = Color32::from_rgb(154, 114, 56);
            let gold = Color32::from_rgb(228, 178, 92);
            draw_beveled_metal_ring(
                painter,
                c,
                radius,
                outline,
                bronze,
                gold,
                -t * 0.9,
                Color32::from_rgba_unmultiplied(255, 238, 182, 220),
            );
            // Twin rising golden crescent horns
            for side in [-1.0_f32, 1.0] {
                let dir = if side < 0.0 { 1.0 } else { -1.0 };
                let a0 = (90.0 - side * 38.0).to_radians();
                for i in 0..11 {
                    let frac0 = i as f32 / 11.0;
                    let frac1 = (i + 1) as f32 / 11.0;
                    let ang0 = a0 + dir * frac0 * 2.25;
                    let ang1 = a0 + dir * frac1 * 2.25;
                    let r0 = radius + (1.2 + (frac0 * std::f32::consts::PI).sin() * 3.8 + frac0 * 1.4) * s;
                    let r1 = radius + (1.2 + (frac1 * std::f32::consts::PI).sin() * 3.8 + frac1 * 1.4) * s;
                    let thick = ((1.0 - frac0 * 0.65) * 3.4) * s;
                    painter.line_segment(
                        [pt_on(c, ang0, r0), pt_on(c, ang1, r1)],
                        Stroke::new(thick + 1.0 * s, outline),
                    );
                    painter.line_segment(
                        [pt_on(c, ang0, r0), pt_on(c, ang1, r1)],
                        Stroke::new(thick, if i % 2 == 0 { gold } else { bronze }),
                    );
                }
            }
            // Bottom crimson ruby stone
            draw_diamond_gem(
                painter,
                Pos2::new(c.x, c.y + radius + 1.8 * s),
                2.5 * s,
                2.8 * s,
                Color32::from_rgb(186, 46, 48),
                Color32::from_rgb(252, 134, 108),
                outline,
            );
        }
        AvatarFrame::Frostbite => {
            let shadow = Color32::from_rgb(36, 46, 58);
            let steel = Color32::from_rgb(112, 134, 154);
            let frost = Color32::from_rgb(206, 226, 244);
            draw_beveled_metal_ring(
                painter,
                c,
                radius,
                shadow,
                steel,
                frost,
                t * 0.85,
                Color32::from_rgba_unmultiplied(235, 250, 255, 225),
            );
            // 4 cardinal sculpted frost bevel wings
            for k in 0..4 {
                let ang = k as f32 * std::f32::consts::FRAC_PI_2 - std::f32::consts::FRAC_PI_2;
                let base = pt_on(c, ang, radius + 0.4 * s);
                draw_faceted_crystal(
                    painter,
                    base,
                    ang,
                    (if k == 2 { 5.8 } else { 4.8 }) * s,
                    3.2 * s,
                    shadow,
                    steel,
                    frost,
                );
            }
            draw_diamond_gem(
                painter,
                Pos2::new(c.x, c.y + radius + 1.8 * s),
                2.3 * s,
                2.8 * s,
                Color32::from_rgb(66, 178, 228),
                Color32::from_rgb(192, 244, 255),
                shadow,
            );
        }
        AvatarFrame::Blizzard => {
            painter.circle_stroke(
                c,
                radius + 1.0 * s,
                Stroke::new(1.8 * s, Color32::from_rgba_unmultiplied(74, 172, 238, 210)),
            );
            let spin = t * 1.35;
            for arm in 0..3 {
                let base = spin + arm as f32 * (std::f32::consts::TAU / 3.0);
                draw_swirl_arc(
                    painter,
                    c,
                    radius + 1.3 * s,
                    radius + 5.6 * s,
                    base,
                    1.55,
                    10,
                    2.6 * s,
                    Color32::from_rgba_unmultiplied(156, 224, 255, 248),
                    Color32::from_rgb(44, 128, 218),
                );
            }
            for k in 0..5 {
                let fk = k as f32;
                let ang = -spin * 0.7 + fk * (std::f32::consts::TAU / 5.0);
                let rr = radius + (2.6 + (fk * 1.7 + t * 2.0).sin().abs() * 3.2) * s;
                let star_s = (1.6 + 0.7 * (t * 3.0 + fk).sin().abs()) * s;
                draw_four_point_star(
                    painter,
                    pt_on(c, ang, rr),
                    star_s,
                    Color32::from_rgb(132, 214, 255),
                );
            }
        }
        AvatarFrame::Dire => {
            let obs = Color32::from_rgb(36, 24, 28);
            let iron = Color32::from_rgb(82, 54, 58);
            let lava = Color32::from_rgb(236, 78, 36);
            let hot = Color32::from_rgb(255, 168, 72);
            painter.circle_stroke(c, radius + 2.4 * s, Stroke::new(4.2 * s, obs));
            painter.circle_stroke(c, radius + 1.2 * s, Stroke::new(2.2 * s, iron));
            painter.circle_stroke(
                c,
                radius + 0.5 * s,
                Stroke::new(
                    1.2 * s,
                    Color32::from_rgba_unmultiplied(248, 92, 42, (160.0 + 90.0 * pulse) as u8),
                ),
            );
            // Jagged obsidian horns & lava spikes
            for &(deg, len) in &[
                (-132.0_f32, 7.6),
                (-158.0, 5.4),
                (152.0, 5.0),
                (-48.0, 7.6),
                (-22.0, 5.4),
                (28.0, 5.0),
                (90.0, 5.2),
            ] {
                let ang = deg.to_radians();
                draw_faceted_crystal(
                    painter,
                    pt_on(c, ang, radius + 0.6 * s),
                    ang,
                    len * s,
                    2.6 * s,
                    obs,
                    iron,
                    lava,
                );
            }
            for i in 0..3 {
                let ang = t * 1.4 + i as f32 * (std::f32::consts::TAU / 3.0);
                painter.circle_filled(
                    pt_on(c, ang, radius + (2.0 + 0.8 * pulse) * s),
                    1.7 * s,
                    hot,
                );
            }
        }
        AvatarFrame::Radiant => {
            let dark = Color32::from_rgb(48, 62, 46);
            let sage = Color32::from_rgb(138, 164, 126);
            let gold_leaf = Color32::from_rgb(208, 198, 146);
            draw_beveled_metal_ring(
                painter,
                c,
                radius,
                dark,
                Color32::from_rgb(112, 134, 98),
                gold_leaf,
                t * 0.75,
                Color32::from_rgba_unmultiplied(212, 255, 210, 210),
            );
            for side in [-1.0_f32, 1.0] {
                for step in 0..5 {
                    let frac = step as f32 / 4.0;
                    let ang = (90.0 - side * (28.0 + frac * 118.0)).to_radians();
                    let tang = ang - side * std::f32::consts::FRAC_PI_2;
                    let col = if step % 2 == 0 { sage } else { gold_leaf };
                    draw_laurel_leaf(
                        painter,
                        pt_on(c, ang, radius + 2.4 * s),
                        tang,
                        4.8 * s,
                        1.7 * s,
                        dark,
                        col,
                        Color32::from_rgb(228, 246, 206),
                    );
                }
            }
            // Top emerald jewel
            draw_diamond_gem(
                painter,
                Pos2::new(c.x, c.y - radius - 1.5 * s),
                2.4 * s,
                3.0 * s,
                Color32::from_rgb(54, 196, 118),
                Color32::from_rgb(186, 255, 214),
                dark,
            );
        }
        AvatarFrame::Starfall => {
            painter.circle_stroke(
                c,
                radius + 0.9 * s,
                Stroke::new(1.7 * s, Color32::from_rgba_unmultiplied(214, 162, 64, 210)),
            );
            let spin = -t * 1.15;
            for i in 0..3 {
                let a = spin + i as f32 * (std::f32::consts::TAU / 3.0);
                draw_swirl_arc(
                    painter,
                    c,
                    radius + 2.8 * s,
                    radius + 1.4 * s,
                    a,
                    -1.25,
                    9,
                    2.5 * s,
                    Color32::from_rgba_unmultiplied(244, 194, 82, 248),
                    Color32::from_rgb(138, 96, 36),
                );
                draw_four_point_star(
                    painter,
                    pt_on(c, a, radius + 2.8 * s),
                    (2.8 + 0.7 * pulse) * s,
                    Color32::from_rgb(248, 206, 102),
                );
            }
            for k in 0..4 {
                let fk = k as f32;
                let ang = spin * 0.5 + fk * 1.57 + 0.5;
                draw_four_point_star(
                    painter,
                    pt_on(c, ang, radius + 4.4 * s),
                    1.4 * s,
                    Color32::from_rgba_unmultiplied(96, 178, 244, 220),
                );
            }
        }
        AvatarFrame::Vortex => {
            painter.circle_stroke(
                c,
                radius + 1.0 * s,
                Stroke::new(2.0 * s, Color32::from_rgba_unmultiplied(46, 178, 168, 190)),
            );
            let spin = -t * 1.95;
            for i in 0..4 {
                let a = spin + i as f32 * std::f32::consts::FRAC_PI_2;
                draw_swirl_arc(
                    painter,
                    c,
                    radius + 1.0 * s,
                    radius + 5.8 * s,
                    a,
                    1.15,
                    9,
                    2.7 * s,
                    Color32::from_rgba_unmultiplied(144, 255, 242, 245),
                    Color32::from_rgb(26, 136, 148),
                );
            }
            for i in 0..2 {
                let a = spin + i as f32 * std::f32::consts::PI;
                painter.circle_filled(pt_on(c, a, radius + 2.2 * s), 1.9 * s, Color32::from_rgb(218, 255, 252));
            }
        }
        AvatarFrame::FrozenThrone => {
            let outline = Color32::from_rgb(26, 36, 58);
            let silver = Color32::from_rgb(154, 172, 206);
            let rim = Color32::from_rgb(226, 236, 255);
            let ice_d = Color32::from_rgb(36, 118, 214);
            let ice_m = Color32::from_rgb(84, 192, 255);
            let ice_h = Color32::from_rgb(198, 246, 255);

            draw_beveled_metal_ring(
                painter,
                c,
                radius,
                outline,
                silver,
                rim,
                t * 1.15,
                ice_h,
            );
            // Ornate glowing blue ice wings on both flanks
            for side in [-1.0_f32, 1.0] {
                for &(ang_deg, tilt, len, w) in &[
                    (-90.0 + side * 46.0, -side * 0.25, 8.6_f32, 2.7_f32),
                    (-90.0 + side * 66.0, -side * 0.12, 6.2, 2.1),
                    (-90.0 + side * 124.0, side * 0.18, 5.8, 2.0),
                ] {
                    let ang = ang_deg.to_radians();
                    draw_faceted_crystal(
                        painter,
                        pt_on(c, ang, radius + 0.5 * s),
                        ang + tilt,
                        (len + 0.6 * pulse) * s,
                        w * s,
                        outline,
                        ice_m,
                        ice_h,
                    );
                }
            }
            // Central Lich-King crown crest at top + ice spear at bottom
            draw_faceted_crystal(
                painter,
                Pos2::new(c.x, c.y - radius - 0.6 * s),
                -std::f32::consts::FRAC_PI_2,
                (7.4 + 0.8 * pulse) * s,
                3.2 * s,
                ice_d,
                ice_m,
                ice_h,
            );
            draw_faceted_crystal(
                painter,
                Pos2::new(c.x, c.y + radius + 0.5 * s),
                std::f32::consts::FRAC_PI_2,
                6.2 * s,
                2.5 * s,
                outline,
                silver,
                ice_h,
            );
            let glint_a = -t * 1.3;
            draw_four_point_star(
                painter,
                pt_on(c, glint_a, radius + 2.8 * s),
                2.0 * s,
                Color32::WHITE,
            );
        }
        AvatarFrame::Aegis => {
            let outline = Color32::from_rgb(46, 32, 16);
            let bronze = Color32::from_rgb(164, 118, 54);
            let gold = Color32::from_rgb(232, 186, 94);
            let cream = Color32::from_rgb(252, 226, 156);
            draw_beveled_metal_ring(
                painter,
                c,
                radius,
                outline,
                bronze,
                gold,
                t * 0.7,
                cream,
            );
            // Sculpted Aegis spiral petals wrapping around the rim
            let petals = 10usize;
            for i in 0..petals {
                let ang = (i as f32 / petals as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let tang = ang + 0.95;
                draw_laurel_leaf(
                    painter,
                    pt_on(c, ang, radius + 2.6 * s),
                    tang,
                    5.6 * s,
                    2.0 * s,
                    outline,
                    if i % 2 == 0 { gold } else { bronze },
                    cream,
                );
            }
            draw_diamond_gem(
                painter,
                Pos2::new(c.x, c.y + radius + 1.8 * s),
                2.1 * s,
                2.5 * s,
                gold,
                cream,
                outline,
            );
        }
    }
}

/// Real sculpted Telegram paper-plane vector icon.
pub fn draw_telegram_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    // Upper crisp sky-blue wing
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x + 7.2, c.y - 5.6),
            Pos2::new(c.x - 7.4, c.y - 0.3),
            Pos2::new(c.x - 1.8, c.y + 1.6),
        ],
        color,
        Stroke::NONE,
    ));
    // Lower wing
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x + 7.2, c.y - 5.6),
            Pos2::new(c.x + 3.8, c.y + 5.8),
            Pos2::new(c.x - 0.4, c.y + 2.6),
        ],
        color,
        Stroke::NONE,
    ));
    // Inner shaded fold triangle
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x + 7.2, c.y - 5.6),
            Pos2::new(c.x - 1.8, c.y + 1.6),
            Pos2::new(c.x - 0.4, c.y + 2.6),
        ],
        Color32::from_rgb(36, 134, 198),
        Stroke::NONE,
    ));
    // Fold tail flap
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x - 1.8, c.y + 1.6),
            Pos2::new(c.x - 1.2, c.y + 5.0),
            Pos2::new(c.x + 1.1, c.y + 3.3),
        ],
        Color32::from_rgb(28, 108, 168),
        Stroke::NONE,
    ));
}

pub fn draw_setting_icon(painter: &egui::Painter, c: Pos2, kind: SettingIcon, color: Color32) {
    let s = Stroke::new(1.4_f32, color);
    match kind {
        SettingIcon::Eye => {
            painter.add(egui::Shape::closed_line(
                vec![
                    Pos2::new(c.x - 6.0, c.y),
                    Pos2::new(c.x - 2.6, c.y - 3.4),
                    Pos2::new(c.x + 2.6, c.y - 3.4),
                    Pos2::new(c.x + 6.0, c.y),
                    Pos2::new(c.x + 2.6, c.y + 3.4),
                    Pos2::new(c.x - 2.6, c.y + 3.4),
                ],
                s,
            ));
            painter.circle_filled(c, 1.9, color);
        }
        SettingIcon::Resize => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(10.5)),
                CornerRadius::same(2),
                s,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([Pos2::new(c.x - 2.0, c.y + 2.0), Pos2::new(c.x + 3.0, c.y - 3.0)], s);
            painter.line_segment([Pos2::new(c.x + 0.2, c.y - 3.0), Pos2::new(c.x + 3.0, c.y - 3.0)], s);
            painter.line_segment([Pos2::new(c.x + 3.0, c.y - 0.2), Pos2::new(c.x + 3.0, c.y - 3.0)], s);
        }
        SettingIcon::Layers => {
            for dy in [-3.2_f32, 0.0, 3.2] {
                painter.add(egui::Shape::line(
                    vec![
                        Pos2::new(c.x - 5.2, c.y + dy),
                        Pos2::new(c.x, c.y + dy + 2.2),
                        Pos2::new(c.x + 5.2, c.y + dy),
                    ],
                    s,
                ));
            }
            painter.add(egui::Shape::closed_line(
                vec![
                    Pos2::new(c.x - 5.2, c.y - 3.2),
                    Pos2::new(c.x, c.y - 5.4),
                    Pos2::new(c.x + 5.2, c.y - 3.2),
                    Pos2::new(c.x, c.y - 1.0),
                ],
                s,
            ));
        }
        SettingIcon::Keyboard => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(12.5, 8.5)),
                CornerRadius::same(2),
                s,
                egui::StrokeKind::Inside,
            );
            for dx in [-3.5_f32, 0.0, 3.5] {
                painter.circle_filled(Pos2::new(c.x + dx, c.y - 1.4), 0.9, color);
            }
            painter.line_segment([Pos2::new(c.x - 3.2, c.y + 1.8), Pos2::new(c.x + 3.2, c.y + 1.8)], s);
        }
        SettingIcon::Users => {
            painter.circle_stroke(Pos2::new(c.x - 2.0, c.y - 2.5), 2.4, s);
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(c.x - 5.8, c.y + 4.8),
                    Pos2::new(c.x - 4.0, c.y + 1.6),
                    Pos2::new(c.x, c.y + 1.6),
                    Pos2::new(c.x + 1.8, c.y + 4.8),
                ],
                s,
            ));
            painter.circle_stroke(Pos2::new(c.x + 3.2, c.y - 2.0), 1.9, s);
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(c.x + 2.6, c.y + 1.8),
                    Pos2::new(c.x + 5.8, c.y + 4.6),
                ],
                s,
            ));
        }
        SettingIcon::Coins => {
            painter.circle_stroke(Pos2::new(c.x - 2.0, c.y - 1.5), 3.6, s);
            painter.circle_stroke(Pos2::new(c.x + 2.2, c.y + 2.0), 3.6, s);
        }
        SettingIcon::Sparkles => {
            draw_sparkle(painter, Pos2::new(c.x - 0.6, c.y + 0.5), 4.8, color);
            draw_sparkle(painter, Pos2::new(c.x + 4.5, c.y - 4.2), 2.3, color);
        }
        SettingIcon::Speaker => {
            painter.add(egui::Shape::closed_line(
                vec![
                    Pos2::new(c.x - 5.2, c.y - 2.0),
                    Pos2::new(c.x - 2.6, c.y - 2.0),
                    Pos2::new(c.x + 0.8, c.y - 4.8),
                    Pos2::new(c.x + 0.8, c.y + 4.8),
                    Pos2::new(c.x - 2.6, c.y + 2.0),
                    Pos2::new(c.x - 5.2, c.y + 2.0),
                ],
                s,
            ));
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(c.x + 3.2, c.y - 2.6),
                    Pos2::new(c.x + 4.5, c.y),
                    Pos2::new(c.x + 3.2, c.y + 2.6),
                ],
                s,
            ));
        }
        SettingIcon::Lines => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(11.0, 11.0)),
                CornerRadius::same(2),
                s,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([Pos2::new(c.x - 3.0, c.y - 2.2), Pos2::new(c.x + 3.0, c.y - 2.2)], s);
            painter.line_segment([Pos2::new(c.x - 3.0, c.y + 0.2), Pos2::new(c.x + 3.0, c.y + 0.2)], s);
            painter.line_segment([Pos2::new(c.x - 3.0, c.y + 2.6), Pos2::new(c.x + 1.2, c.y + 2.6)], s);
        }
        SettingIcon::WaveBars => {
            for (dx, h) in [(-4.2_f32, 2.5), (-1.4, 5.2), (1.4, 3.6), (4.2, 4.6)] {
                painter.line_segment([Pos2::new(c.x + dx, c.y - h), Pos2::new(c.x + dx, c.y + h)], s);
            }
        }
        SettingIcon::Speed => {
            let mut pts = Vec::with_capacity(9);
            for i in 0..=8 {
                let ang = std::f32::consts::PI * (1.0 - i as f32 / 8.0);
                pts.push(Pos2::new(c.x + ang.cos() * 5.6, c.y + 1.8 - ang.sin() * 5.6));
            }
            painter.add(egui::Shape::line(pts, s));
            painter.line_segment([Pos2::new(c.x, c.y + 1.8), Pos2::new(c.x + 3.2, c.y - 2.2)], s);
            painter.circle_filled(Pos2::new(c.x, c.y + 1.8), 1.4, color);
        }
        SettingIcon::Bell => {
            painter.add(egui::Shape::closed_line(
                vec![
                    Pos2::new(c.x - 4.4, c.y + 2.6),
                    Pos2::new(c.x - 3.5, c.y - 2.0),
                    Pos2::new(c.x, c.y - 4.8),
                    Pos2::new(c.x + 3.5, c.y - 2.0),
                    Pos2::new(c.x + 4.4, c.y + 2.6),
                ],
                s,
            ));
            painter.circle_filled(Pos2::new(c.x, c.y + 4.5), 1.3, color);
        }
        SettingIcon::WardTarget => {
            painter.circle_stroke(c, 4.5, s);
            painter.circle_filled(c, 1.5, color);
            painter.line_segment([Pos2::new(c.x - 6.2, c.y), Pos2::new(c.x - 3.0, c.y)], s);
            painter.line_segment([Pos2::new(c.x + 3.0, c.y), Pos2::new(c.x + 6.2, c.y)], s);
            painter.line_segment([Pos2::new(c.x, c.y - 6.2), Pos2::new(c.x, c.y - 3.0)], s);
            painter.line_segment([Pos2::new(c.x, c.y + 3.0), Pos2::new(c.x, c.y + 6.2)], s);
        }
        SettingIcon::FarmRoute => {
            painter.circle_stroke(Pos2::new(c.x - 3.5, c.y - 3.0), 1.8, s);
            painter.circle_stroke(Pos2::new(c.x + 3.5, c.y + 3.0), 1.8, s);
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(c.x - 1.5, c.y - 3.0),
                    Pos2::new(c.x + 2.5, c.y - 3.0),
                    Pos2::new(c.x - 2.5, c.y + 3.0),
                    Pos2::new(c.x + 1.5, c.y + 3.0),
                ],
                s,
            ));
        }
        SettingIcon::MapFold => {
            painter.add(egui::Shape::closed_line(
                vec![
                    Pos2::new(c.x - 5.8, c.y - 3.5),
                    Pos2::new(c.x - 1.8, c.y - 5.0),
                    Pos2::new(c.x + 1.8, c.y - 3.5),
                    Pos2::new(c.x + 5.8, c.y - 5.0),
                    Pos2::new(c.x + 5.8, c.y + 3.5),
                    Pos2::new(c.x + 1.8, c.y + 5.0),
                    Pos2::new(c.x - 1.8, c.y + 3.5),
                    Pos2::new(c.x - 5.8, c.y + 5.0),
                ],
                s,
            ));
        }
        SettingIcon::Pin => {
            painter.line_segment(
                [Pos2::new(c.x - 3.0, c.y - 3.8), Pos2::new(c.x + 3.8, c.y - 3.0)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x + 0.4, c.y - 3.4), Pos2::new(c.x + 0.4, c.y + 1.6)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x - 4.4, c.y + 1.6), Pos2::new(c.x + 4.4, c.y + 1.6)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x, c.y + 1.6), Pos2::new(c.x, c.y + 5.8)],
                s,
            );
        }
        SettingIcon::MiniWindow => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(12.0, 9.5)),
                CornerRadius::same(2),
                s,
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(c.x + 0.4, c.y + 0.2), Vec2::new(4.8, 3.8)),
                CornerRadius::same(1),
                color,
            );
        }
    }
}

pub fn draw_map_legend_icon(painter: &egui::Painter, c: Pos2, kind: MapMarkerKind) {
    match kind {
        MapMarkerKind::ObsAlly | MapMarkerKind::SentryAlly => {
            let col = if kind == MapMarkerKind::ObsAlly {
                palette::gold()
            } else {
                palette::blue()
            };
            painter.circle_stroke(c, 6.2, Stroke::new(1.2_f32, col));
            painter.add(egui::Shape::closed_line(
                vec![
                    Pos2::new(c.x - 3.8, c.y),
                    Pos2::new(c.x, c.y - 2.4),
                    Pos2::new(c.x + 3.8, c.y),
                    Pos2::new(c.x, c.y + 2.4),
                ],
                Stroke::new(1.2_f32, col),
            ));
            painter.circle_filled(c, 1.3, col);
        }
        MapMarkerKind::ObsEnemy | MapMarkerKind::SentryEnemy => {
            let col = if kind == MapMarkerKind::ObsEnemy {
                palette::crimson()
            } else {
                Color32::from_rgb(176, 108, 240)
            };
            painter.add(egui::Shape::closed_line(
                vec![
                    Pos2::new(c.x, c.y - 5.8),
                    Pos2::new(c.x + 5.8, c.y + 4.8),
                    Pos2::new(c.x - 5.8, c.y + 4.8),
                ],
                Stroke::new(1.3_f32, col),
            ));
            painter.circle_filled(Pos2::new(c.x, c.y + 1.3), 1.4, col);
        }
        MapMarkerKind::LikelyWard => {
            let col = palette::crimson();
            painter.circle_stroke(c, 5.8, Stroke::new(1.3_f32, col));
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                "?",
                FontId::proportional(9.5),
                col,
            );
        }
        MapMarkerKind::FarmLine => {
            painter.line_segment(
                [Pos2::new(c.x - 6.0, c.y), Pos2::new(c.x + 6.0, c.y)],
                Stroke::new(2.0_f32, palette::gold()),
            );
        }
        MapMarkerKind::GankTarget => {
            let col = palette::crimson();
            let s = Stroke::new(1.5_f32, col);
            let b = 5.2;
            let t = 2.6;
            painter.add(egui::Shape::line(vec![Pos2::new(c.x - b, c.y - t), Pos2::new(c.x - b, c.y - b), Pos2::new(c.x - t, c.y - b)], s));
            painter.add(egui::Shape::line(vec![Pos2::new(c.x + t, c.y - b), Pos2::new(c.x + b, c.y - b), Pos2::new(c.x + b, c.y - t)], s));
            painter.add(egui::Shape::line(vec![Pos2::new(c.x - b, c.y + t), Pos2::new(c.x - b, c.y + b), Pos2::new(c.x - t, c.y + b)], s));
            painter.add(egui::Shape::line(vec![Pos2::new(c.x + t, c.y + b), Pos2::new(c.x + b, c.y + b), Pos2::new(c.x + b, c.y + t)], s));
        }
    }
}

/// Interactive Dota 2 Minimap Screen Preview matching Screenshot #6.
pub fn draw_minimap_showcase_card(
    ui: &mut egui::Ui,
    minimap_left: bool,
    minimap_large: bool,
    wards_on: bool,
    farm_on: bool,
) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 198.0), egui::Sense::hover());
    let p = ui.painter();

    p.rect_filled(rect, CornerRadius::same(12), palette::bg());
    p.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0_f32, palette::border()),
        egui::StrokeKind::Inside,
    );

    let map_sz = if minimap_large { 134.0 } else { 112.0 };
    let map_x = if minimap_left {
        rect.left() + 14.0
    } else {
        rect.right() - 14.0 - map_sz
    };
    let map_y = rect.bottom() - 14.0 - map_sz;
    let map_rect = Rect::from_min_size(Pos2::new(map_x, map_y), Vec2::splat(map_sz));

    // Opposite HUD shop/item bar block silhouette
    let hud_w = 104.0;
    let hud_x = if minimap_left {
        rect.right() - hud_w - 8.0
    } else {
        rect.left() + 8.0
    };
    p.rect_filled(
        Rect::from_min_size(Pos2::new(hud_x, rect.bottom() - 48.0), Vec2::new(hud_w, 40.0)),
        CornerRadius::same(5),
        palette::card_alt(),
    );
    p.rect_filled(
        Rect::from_min_size(Pos2::new(hud_x + 12.0, rect.bottom() - 42.0), Vec2::new(42.0, 28.0)),
        CornerRadius::same(4),
        palette::track_bg(),
    );

    // Minimap terrain texture (same real Dota 2 minimap asset as website) with rounded corners
    {
        let p = ui.painter();
        p.rect_filled(map_rect, CornerRadius::same(7), Color32::from_rgb(20, 26, 26));
    }
    if let Some(tex) = dota_minimap_texture(ui.ctx()) {
        egui::Image::new((tex.id(), map_rect.size()))
            .corner_radius(CornerRadius::same(7))
            .tint(Color32::from_rgba_unmultiplied(238, 240, 244, 245))
            .paint_at(ui, map_rect);
    }
    let p = ui.painter();
    p.rect_filled(
        map_rect,
        CornerRadius::same(7),
        Color32::from_rgba_unmultiplied(10, 13, 18, 38),
    );
    p.rect_stroke(
        map_rect,
        CornerRadius::same(7),
        Stroke::new(1.1_f32, Color32::from_rgb(76, 94, 78)),
        egui::StrokeKind::Inside,
    );

    // Coordinates relative to minimap center/size
    let pt = |u: f32, v: f32| Pos2::new(map_rect.left() + map_sz * u, map_rect.top() + map_sz * v);

    if farm_on {
        let route = [pt(0.32, 0.78), pt(0.38, 0.64), pt(0.56, 0.56), pt(0.72, 0.68)];
        p.add(egui::Shape::line(route.to_vec(), Stroke::new(2.2_f32, palette::gold())));
        p.circle_filled(route[0], 4.5, Color32::from_rgb(245, 244, 248));
        p.circle_stroke(route[0], 4.5, Stroke::new(1.6_f32, palette::bg()));
        for node in &route[1..] {
            p.circle_filled(*node, 4.6, palette::gold());
            p.circle_stroke(*node, 4.6, Stroke::new(1.6_f32, palette::bg()));
        }
    }

    if wards_on {
        draw_map_legend_icon(p, pt(0.24, 0.28), MapMarkerKind::GankTarget);
        draw_map_legend_icon(p, pt(0.52, 0.20), MapMarkerKind::LikelyWard);
        draw_map_legend_icon(p, pt(0.76, 0.26), MapMarkerKind::ObsEnemy);
        draw_map_legend_icon(p, pt(0.49, 0.43), MapMarkerKind::ObsAlly);
        draw_map_legend_icon(p, pt(0.65, 0.50), MapMarkerKind::SentryAlly);
    }
}

/// Crimson-themed slider bar matching Screenshots #3 & #4.
pub fn draw_crimson_slider(ui: &mut egui::Ui, value: &mut i32, min: i32, max: i32) -> bool {
    let w = ui.available_width().max(100.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), egui::Sense::click_and_drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let old = *value;
    if (resp.clicked() || resp.dragged()) && rect.width() > 8.0 {
        if let Some(pos) = resp.interact_pointer_pos() {
            let pad = 8.0;
            let frac = ((pos.x - (rect.left() + pad)) / (rect.width() - pad * 2.0)).clamp(0.0, 1.0);
            *value = min + ((max - min) as f32 * frac).round() as i32;
        }
        ui.ctx().request_repaint();
    }
    let p = ui.painter();
    let pad = 8.0;
    let track_w = rect.width() - pad * 2.0;
    let frac = ((*value - min) as f32 / (max - min).max(1) as f32).clamp(0.0, 1.0);
    let cy = rect.center().y;
    p.rect_filled(
        Rect::from_min_size(Pos2::new(rect.left() + pad, cy - 2.2), Vec2::new(track_w, 4.4)),
        CornerRadius::same(2),
        palette::track_bg(),
    );
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.left() + pad, cy - 2.2),
            Vec2::new(track_w * frac, 4.4),
        ),
        CornerRadius::same(2),
        palette::crimson(),
    );
    let knob_x = rect.left() + pad + track_w * frac;
    let active = resp.hovered() || resp.dragged();
    let acc = palette::crimson();
    if active {
        p.circle_filled(
            Pos2::new(knob_x, cy),
            11.0,
            Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 46),
        );
    }
    let r = if active { 7.8 } else { 6.5 };
    p.circle_filled(Pos2::new(knob_x, cy), r, acc);
    *value != old
}

pub fn draw_segmented_choices<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    choices: &[(T, &str)],
    current: &mut T,
) -> bool {
    let mut changed = false;
    let old = *current;
    egui::Frame::NONE
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .inner_margin(egui::Margin::symmetric(0, 2))
        .show(ui, |ui| {
            let total_w = ui.available_width().max(120.0);
            ui.set_width(total_w);
            let n = choices.len().max(1);
            let seg_w = total_w / n as f32;
            let (outer_rect, _) =
                ui.allocate_exact_size(Vec2::new(total_w, 30.0), egui::Sense::hover());

            let active_idx = choices.iter().position(|(v, _)| *v == *current);
            if let Some(target_idx) = active_idx {
                let glider_id = ui.make_persistent_id((
                    "seg_glider",
                    n,
                    choices.first().map(|c| c.1).unwrap_or(""),
                ));
                let target_f = target_idx as f32;
                let cur_f = ui.ctx().data(|d| d.get_temp::<f32>(glider_id)).unwrap_or(target_f);
                let next_f = if (target_f - cur_f).abs() <= 0.002 {
                    target_f
                } else {
                    let dt = ui.ctx().input(|i| i.unstable_dt).clamp(0.001, 0.05);
                    let alpha = 1.0 - (-dt * 18.0).exp();
                    let v = cur_f + (target_f - cur_f) * alpha;
                    ui.ctx().request_repaint();
                    v
                };
                ui.ctx().data_mut(|d| d.insert_temp(glider_id, next_f));

                let glider_x = outer_rect.left() + next_f * seg_w;
                let glider_rect = Rect::from_min_size(
                    Pos2::new(glider_x, outer_rect.top()),
                    Vec2::new(seg_w, 30.0),
                )
                .shrink2(Vec2::new(3.0, 1.0));
                ui.painter().rect_stroke(
                    glider_rect,
                    CornerRadius::same(14),
                    Stroke::new(1.25_f32, palette::crimson()),
                    egui::StrokeKind::Inside,
                );
            }

            for (i, &(val, lbl)) in choices.iter().enumerate() {
                let seg_rect = Rect::from_min_size(
                    Pos2::new(outer_rect.left() + i as f32 * seg_w, outer_rect.top()),
                    Vec2::new(seg_w, 30.0),
                );
                let seg_id = ui.make_persistent_id(("seg_choice", i, lbl));
                let resp = ui
                    .interact(seg_rect, seg_id, egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let active = *current == val;
                let (was_hov, was_prs) = ui
                    .ctx()
                    .data(|d| d.get_temp::<(bool, bool)>(seg_id).unwrap_or((false, false)));
                let act_t = ui.ctx().animate_bool(seg_id.with("a"), active);
                let hov_t = ui.ctx().animate_bool(seg_id.with("h"), was_hov && !active);
                let prs_t = ui
                    .ctx()
                    .animate_bool(seg_id.with("p"), was_prs);
                ui.ctx().data_mut(|d| {
                    d.insert_temp(seg_id, (resp.hovered(), resp.is_pointer_button_down_on()))
                });

                if !active && (hov_t > 0.02 || prs_t > 0.02) {
                    let hov_border = blend_color(palette::subtle(), palette::crimson(), 0.58 + prs_t * 0.42);
                    let alpha = ((hov_t * 170.0).max(prs_t * 220.0)).round() as u8;
                    let pill_box = seg_rect.shrink2(Vec2::new(3.0, 1.0));
                    ui.painter().rect_stroke(
                        pill_box,
                        CornerRadius::same(14),
                        Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(
                                hov_border.r(),
                                hov_border.g(),
                                hov_border.b(),
                                alpha,
                            ),
                        ),
                        egui::StrokeKind::Inside,
                    );
                }

                let hi_t = act_t.max(hov_t * 0.85).max(prs_t);
                let txt_col = blend_color(palette::muted(), Color32::WHITE, hi_t);
                let galley = ui.painter().layout_no_wrap(
                    lbl.to_string(),
                    FontId::new(12.0, egui::FontFamily::Name("heading".into())),
                    txt_col,
                );
                let cy = seg_rect.center().y;
                ui.painter().galley(
                    Pos2::new(
                        seg_rect.center().x - galley.size().x * 0.5,
                        cy - galley.size().y * 0.5,
                    ),
                    galley,
                    txt_col,
                );

                if resp.clicked() {
                    *current = val;
                }
            }
        });
    if *current != old {
        changed = true;
    }
    changed
}

/// Vector icons for Account menu rows (0: Telegram, 1: Support Heart, 2: Release Shield) without square box backgrounds.
#[allow(dead_code)]
pub fn draw_account_row_badge(painter: &egui::Painter, box_rect: Rect, kind: u8) {
    draw_account_row_icon(painter, box_rect.center(), kind, palette::text());
}

pub fn draw_account_row_icon(painter: &egui::Painter, c: Pos2, kind: u8, _color: Color32) {
    match kind {
        0 => {
            draw_telegram_icon(painter, c, Color32::from_rgb(76, 198, 255));
        }
        1 => {
            draw_heart_icon(painter, c, 14.0, true, Color32::from_rgb(236, 84, 112));
        }
        2 => {
            // Verified release shield + checkmark glyph
            let mint = Color32::from_rgb(86, 218, 154);
            let shield = vec![
                Pos2::new(c.x, c.y - 6.6),
                Pos2::new(c.x + 5.6, c.y - 4.4),
                Pos2::new(c.x + 5.0, c.y + 1.4),
                Pos2::new(c.x, c.y + 6.4),
                Pos2::new(c.x - 5.0, c.y + 1.4),
                Pos2::new(c.x - 5.6, c.y - 4.4),
            ];
            painter.add(egui::Shape::convex_polygon(
                shield.clone(),
                Color32::from_rgba_unmultiplied(86, 218, 154, 42),
                Stroke::new(1.35_f32, mint),
            ));
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(c.x - 2.6, c.y + 0.1),
                    Pos2::new(c.x - 0.5, c.y + 2.3),
                    Pos2::new(c.x + 3.0, c.y - 1.9),
                ],
                Stroke::new(1.7_f32, Color32::from_rgb(220, 252, 236)),
            ));
        }
        _ => {}
    }
}

pub(super) fn blend_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 * inv + b.r() as f32 * t).round() as u8,
        (a.g() as f32 * inv + b.g() as f32 * t).round() as u8,
        (a.b() as f32 * inv + b.b() as f32 * t).round() as u8,
        (a.a() as f32 * inv + b.a() as f32 * t).round() as u8,
    )
}

pub fn draw_pts_toggle(ui: &mut egui::Ui, value: &mut bool) -> bool {
    let desired = Vec2::new(38.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        *value = !*value;
    }
    let anim = ui.ctx().animate_bool(resp.id, *value);
    let hov = ui.ctx().animate_bool(resp.id.with("hov"), resp.hovered());
    let bg = blend_color(
        blend_color(palette::track_bg(), palette::toggle_on_bg(), anim),
        palette::hover(),
        hov * 0.35 * (1.0 - anim),
    );
    let border_col = blend_color(
        blend_color(palette::border(), palette::border_crimson(), anim),
        palette::crimson(),
        hov * 0.55,
    );
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(10), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, border_col),
        egui::StrokeKind::Inside,
    );
    let knob_x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, anim);
    let knob_col = blend_color(
        blend_color(palette::muted(), palette::text(), hov * 0.65),
        palette::crimson(),
        anim,
    );
    p.circle_filled(Pos2::new(knob_x, rect.center().y), 7.5 + hov * 0.4, knob_col);
    resp.clicked()
}

fn draw_sparkle(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let ir = r * 0.34;
    let pts = vec![
        Pos2::new(c.x, c.y - r),
        Pos2::new(c.x + ir, c.y - ir),
        Pos2::new(c.x + r, c.y),
        Pos2::new(c.x + ir, c.y + ir),
        Pos2::new(c.x, c.y + r),
        Pos2::new(c.x - ir, c.y + ir),
        Pos2::new(c.x - r, c.y),
        Pos2::new(c.x - ir, c.y - ir),
    ];
    painter.add(egui::Shape::convex_polygon(
        vec![pts[0], pts[1], pts[4], pts[7]],
        color,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![pts[2], pts[3], pts[6], pts[5]],
        color,
        Stroke::NONE,
    ));
}

fn draw_hand_silhouette(painter: &egui::Painter, c: Pos2, color: Color32) {
    // Cuff rectangle on left wrist
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x - 6.6, c.y + 3.2),
            Pos2::new(c.x - 4.4, c.y + 3.2),
            Pos2::new(c.x - 4.4, c.y + 7.4),
            Pos2::new(c.x - 6.6, c.y + 7.4),
        ],
        color,
        Stroke::NONE,
    ));
    // Extended palm cradling upward
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x - 3.6, c.y + 3.0),
            Pos2::new(c.x + 1.4, c.y + 2.8),
            Pos2::new(c.x + 6.4, c.y + 2.0),
            Pos2::new(c.x + 6.2, c.y + 4.4),
            Pos2::new(c.x + 1.4, c.y + 6.8),
            Pos2::new(c.x - 3.6, c.y + 6.8),
        ],
        color,
        Stroke::NONE,
    ));
}

pub fn draw_role_icon(
    painter: &egui::Painter,
    center: Pos2,
    role: Role,
    color: Color32,
    cutout_bg: Color32,
) {
    match role {
        Role::Carry => {
            // Solid broadsword silhouette pointed top-right
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x + 7.5, center.y - 7.5),
                    Pos2::new(center.x + 7.0, center.y - 3.8),
                    Pos2::new(center.x + 0.4, center.y + 2.8),
                    Pos2::new(center.x - 2.8, center.y - 0.4),
                    Pos2::new(center.x + 3.8, center.y - 7.0),
                ],
                color,
                Stroke::NONE,
            ));
            // Inner fuller line inside blade
            painter.line_segment(
                [
                    Pos2::new(center.x + 0.2, center.y - 0.2),
                    Pos2::new(center.x + 4.8, center.y - 4.8),
                ],
                Stroke::new(1.1_f32, cutout_bg),
            );
            // Crossguard & hilt
            painter.line_segment(
                [
                    Pos2::new(center.x - 4.6, center.y - 1.4),
                    Pos2::new(center.x + 1.4, center.y + 4.6),
                ],
                Stroke::new(2.2_f32, color),
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - 2.0, center.y + 2.0),
                    Pos2::new(center.x - 6.4, center.y + 6.4),
                ],
                Stroke::new(2.2_f32, color),
            );
            painter.circle_filled(Pos2::new(center.x - 6.6, center.y + 6.6), 1.6, color);
        }
        Role::Mid => {
            // Curved composite bow aimed top-right + piercing diagonal arrow
            let p0 = Pos2::new(center.x - 4.6, center.y - 5.2);
            let ctrl = Pos2::new(center.x + 6.2, center.y - 6.2);
            let p2 = Pos2::new(center.x + 5.2, center.y + 4.6);
            let mut arc_pts = Vec::with_capacity(9);
            for i in 0..=8 {
                let t = i as f32 / 8.0;
                let inv = 1.0 - t;
                arc_pts.push(Pos2::new(
                    inv * inv * p0.x + 2.0 * inv * t * ctrl.x + t * t * p2.x,
                    inv * inv * p0.y + 2.0 * inv * t * ctrl.y + t * t * p2.y,
                ));
            }
            painter.add(egui::Shape::line(arc_pts, Stroke::new(1.9_f32, color)));
            // Bowstring chord
            painter.line_segment([p0, p2], Stroke::new(1.0_f32, color));
            // Arrow shaft + fletching + solid triangular arrowhead
            painter.line_segment(
                [
                    Pos2::new(center.x - 6.4, center.y + 6.4),
                    Pos2::new(center.x + 5.2, center.y - 5.2),
                ],
                Stroke::new(1.6_f32, color),
            );
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x + 7.6, center.y - 7.6),
                    Pos2::new(center.x + 6.4, center.y - 2.6),
                    Pos2::new(center.x + 2.6, center.y - 6.4),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Role::Offlane => {
            // Solid heater shield with crisp negative lightning bolt cutout
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x - 6.4, center.y - 6.6),
                    Pos2::new(center.x, center.y - 7.4),
                    Pos2::new(center.x + 6.4, center.y - 6.6),
                    Pos2::new(center.x + 6.0, center.y + 1.0),
                    Pos2::new(center.x, center.y + 7.8),
                    Pos2::new(center.x - 6.0, center.y + 1.0),
                ],
                color,
                Stroke::NONE,
            ));
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x + 1.2, center.y - 4.8),
                    Pos2::new(center.x - 3.0, center.y + 0.5),
                    Pos2::new(center.x + 0.5, center.y + 0.5),
                ],
                cutout_bg,
                Stroke::NONE,
            ));
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x - 0.5, center.y - 0.5),
                    Pos2::new(center.x + 3.0, center.y - 0.5),
                    Pos2::new(center.x - 1.2, center.y + 4.8),
                ],
                cutout_bg,
                Stroke::NONE,
            ));
        }
        Role::Support4 => {
            // Open palm cradling two bright 4-point sparkles
            draw_hand_silhouette(painter, center, color);
            draw_sparkle(painter, Pos2::new(center.x - 0.4, center.y - 2.6), 4.0, color);
            draw_sparkle(painter, Pos2::new(center.x + 4.4, center.y - 5.4), 2.3, color);
        }
        Role::Support5 => {
            // Open palm cradling glowing ward/flame drop with inner cutout
            draw_hand_silhouette(painter, Pos2::new(center.x, center.y + 0.4), color);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x, center.y - 7.4),
                    Pos2::new(center.x + 3.4, center.y - 2.8),
                    Pos2::new(center.x + 2.8, center.y + 0.2),
                    Pos2::new(center.x, center.y + 1.6),
                    Pos2::new(center.x - 2.8, center.y + 0.2),
                    Pos2::new(center.x - 3.4, center.y - 2.8),
                ],
                color,
                Stroke::NONE,
            ));
            painter.circle_filled(Pos2::new(center.x, center.y - 1.4), 1.35, cutout_bg);
        }
    }
}

pub fn attr_color(attr: HeroAttr) -> Color32 {
    match attr {
        HeroAttr::Strength => Color32::from_rgb(220, 86, 86),
        HeroAttr::Agility => Color32::from_rgb(76, 190, 128),
        HeroAttr::Intelligence => Color32::from_rgb(86, 166, 236),
        HeroAttr::Universal => Color32::from_rgb(214, 152, 72),
    }
}

pub const HERO_POOL_TILE_H: f32 = 150.0_f32;

fn sdf_grid_mesh(
    rect: Rect,
    corner_r: f32,
    cols: usize,
    rows: usize,
    mut shade: impl FnMut(f32, f32, f32) -> Color32,
) -> egui::Shape {
    let mut mesh = egui::epaint::Mesh::default();
    let hw = rect.width() * 0.5;
    let hh = rect.height() * 0.5;
    let cr = corner_r.min(hw).min(hh);

    for ry in 0..=rows {
        let v = ry as f32 / rows as f32;
        let y = rect.top() + v * rect.height();
        for rx in 0..=cols {
            let u = rx as f32 / cols as f32;
            let x = rect.left() + u * rect.width();

            let sdx = (x - rect.center().x).abs() - (hw - cr);
            let sdy = (y - rect.center().y).abs() - (hh - cr);
            let dist = sdx.max(0.0).hypot(sdy.max(0.0)) + sdx.max(sdy).min(0.0) - cr;
            let cov = (0.65 - dist).clamp(0.0, 1.0);

            mesh.vertices.push(egui::epaint::Vertex {
                pos: Pos2::new(x, y),
                uv: Pos2::ZERO,
                color: shade(u, v, cov),
            });
        }
    }

    let stride = (cols + 1) as u32;
    for ry in 0..(rows as u32) {
        for rx in 0..(cols as u32) {
            let i0 = ry * stride + rx;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            mesh.indices.extend_from_slice(&[i0, i1, i3, i0, i3, i2]);
        }
    }

    egui::Shape::mesh(mesh)
}

fn hero_card_backdrop_mesh(
    rect: Rect,
    corner_r: f32,
    base_fill: Color32,
    attr_col: Color32,
    hovered: bool,
    selected: bool,
) -> egui::Shape {
    let boost = if selected {
        1.26
    } else if hovered {
        1.14
    } else {
        1.0
    };
    let crimson = palette::crimson();

    sdf_grid_mesh(rect, corner_r, 14, 16, |u, v, cov| {
        // Vertical depth ramp + edge vignette so card recesses cleanly from frame border
        let vert_shade = 1.08 - v * 0.34;
        let edge_dark = 1.0 - (((u - 0.5).abs() * 2.0).powi(2) * 0.17);
        let mut r = base_fill.r() as f32 * vert_shade * edge_dark;
        let mut g = base_fill.g() as f32 * vert_shade * edge_dark;
        let mut b = base_fill.b() as f32 * vert_shade * edge_dark;

        // Smooth atmospheric studio spotlight behind hero torso
        let dx = (u - 0.5) * 1.52;
        let dy = (v - 0.37) * 1.30;
        let radial = (-(dx * dx + dy * dy) * 2.0).exp();
        let aura_k = radial * 0.30 * boost;
        r += (attr_col.r() as f32 - r) * aura_k;
        g += (attr_col.g() as f32 - g) * aura_k;
        b += (attr_col.b() as f32 - b) * aura_k;

        // Soft pale core scatter so dark hero silhouettes separate cleanly from background
        let core_k = radial.powi(3) * 0.13 * boost;
        let core_r = (attr_col.r() as f32 * 0.65 + 88.0).min(255.0);
        let core_g = (attr_col.g() as f32 * 0.65 + 88.0).min(255.0);
        let core_b = (attr_col.b() as f32 * 0.65 + 88.0).min(255.0);
        r += (core_r - r) * core_k;
        g += (core_g - g) * core_k;
        b += (core_b - b) * core_k;

        // Smooth diagonal prism light beam fading seamlessly near borders
        let beam = (1.0 - ((u * 0.85 - v * 0.62 - 0.08).abs() * 2.7))
            .clamp(0.0, 1.0)
            .powi(2)
            * (1.0 - v * 0.55)
            * (v * 3.8).clamp(0.0, 1.0);
        r += (attr_col.r() as f32 * 0.38 + 20.0) * beam * 0.22;
        g += (attr_col.g() as f32 * 0.38 + 20.0) * beam * 0.22;
        b += (attr_col.b() as f32 * 0.38 + 20.0) * beam * 0.22;

        // Subtle elliptical ground-stage reflection underneath hero boots
        let fdx = (u - 0.5) * 1.9;
        let fdy = (v - 0.74) * 5.2;
        let ground = (-(fdx * fdx + fdy * fdy) * 1.6).exp() * 0.14 * boost;
        r += (attr_col.r() as f32 - r) * ground;
        g += (attr_col.g() as f32 - g) * ground;
        b += (attr_col.b() as f32 - b) * ground;

        if selected {
            let sel_glow = ((v - 0.52).max(0.0) / 0.48).powi(2) * 0.24;
            r += (crimson.r() as f32 - r) * sel_glow;
            g += (crimson.g() as f32 - g) * sel_glow;
            b += (crimson.b() as f32 - b) * sel_glow;
        }

        Color32::from_rgba_unmultiplied(
            r.clamp(0.0, 255.0) as u8,
            g.clamp(0.0, 255.0) as u8,
            b.clamp(0.0, 255.0) as u8,
            (cov * 255.0).round() as u8,
        )
    })
}

fn hero_card_name_fade_mesh(rect: Rect, corner_r: f32) -> egui::Shape {
    let base_dark = palette::bg();
    let dr = (base_dark.r() as u16 * 3 / 4) as u8;
    let dg = (base_dark.g() as u16 * 3 / 4) as u8;
    let db = (base_dark.b() as u16 * 3 / 4) as u8;

    sdf_grid_mesh(rect, corner_r, 8, 8, |_u, v, cov| {
        let local_t = ((v - 0.66).max(0.0) / 0.34).clamp(0.0, 1.0);
        let fade_a = local_t.powf(1.25) * 0.94;
        Color32::from_rgba_unmultiplied(dr, dg, db, (fade_a * cov * 255.0).round() as u8)
    })
}

/// Returns crisp black/dark-ink foreground on bright accents (e.g. Gold) and pure white on darker accents.
pub fn contrast_fg_on(bg: Color32) -> Color32 {
    let lum = 0.299 * (bg.r() as f32) + 0.587 * (bg.g() as f32) + 0.114 * (bg.b() as f32);
    if lum > 152.0 {
        Color32::from_rgb(20, 18, 16)
    } else {
        Color32::WHITE
    }
}

/// Renders a filled circle badge with pixel-centered inked text (`galley.mesh_bounds`).
pub fn draw_centered_circle_badge(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    fill: Color32,
    text: &str,
    font_size: f32,
    fg_override: Option<Color32>,
) {
    painter.circle_filled(center, radius, fill);
    let fg = fg_override.unwrap_or_else(|| contrast_fg_on(fill));
    let galley = painter.layout_no_wrap(
        text.to_string(),
        FontId::new(font_size, egui::FontFamily::Name("heading".into())),
        fg,
    );
    let mb = galley.mesh_bounds;
    let offset = if mb.is_positive() {
        mb.center().to_vec2()
    } else {
        galley.size() * 0.5
    };
    painter.galley(center - offset, galley, fg);
}

/// Fixed-height hero card modeled after PTS Booster with 3D model render and aligned uniform sizing.
pub fn draw_hero_pool_tile(
    ui: &mut egui::Ui,
    hero: &HeroProfile,
    hero_model: Option<(egui::TextureId, Vec2)>,
    hero_portrait: Option<egui::TextureId>,
    selected: bool,
) -> egui::Response {
    draw_hero_card_tile(
        ui,
        hero.id,
        hero.name,
        hero.short_code,
        hero.attr,
        None,
        hero_model,
        hero_portrait,
        selected,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn draw_hero_card_tile(
    ui: &mut egui::Ui,
    hero_id: &str,
    hero_name: &str,
    short_code: &str,
    attr: HeroAttr,
    fav_rank: Option<usize>,
    hero_model: Option<(egui::TextureId, Vec2)>,
    hero_portrait: Option<egui::TextureId>,
    selected: bool,
) -> egui::Response {
    let attr_col = attr_color(attr);
    let tile_h = HERO_POOL_TILE_H;
    let w = ui.available_width().max(64.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, tile_h), egui::Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

    let tile_id = ui.make_persistent_id(("pool_hero_tile", hero_id));
    let (was_hov, was_prs) = ui
        .ctx()
        .data(|d| d.get_temp::<(bool, bool)>(tile_id).unwrap_or((false, false)));
    let act_t = ui.ctx().animate_bool(tile_id.with("a"), selected);
    let hov_t = ui.ctx().animate_bool(tile_id.with("h"), was_hov);
    let prs_t = ui.ctx().animate_bool(tile_id.with("p"), was_prs);
    ui.ctx()
        .data_mut(|d| d.insert_temp(tile_id, (resp.hovered(), resp.is_pointer_button_down_on())));

    let hov_fill = blend_color(palette::hover(), palette::toggle_on_bg(), 0.25);
    let active_fill = blend_color(palette::card(), palette::toggle_on_bg(), 0.85);
    let fav_tint = if fav_rank.is_some() { 0.35 } else { 0.0 };
    let fill = blend_color(
        blend_color(blend_color(palette::card_alt(), hov_fill, hov_t), active_fill, act_t.max(fav_tint)),
        palette::press(),
        prs_t * 0.55,
    );
    let fav_border = palette::crimson().gamma_multiply(0.55);
    let base_border = if fav_rank.is_some() { fav_border } else { palette::border() };
    let hov_border = blend_color(palette::subtle(), palette::crimson(), 0.58);
    let border = blend_color(
        blend_color(base_border, hov_border, hov_t),
        palette::crimson(),
        act_t.max(prs_t),
    );

    // Multi-layered procedural backdrop with SDF radial hero spotlight, diagonal prism beam & ground glow
    ui.painter()
        .add(hero_card_backdrop_mesh(rect, 10.0, fill, attr_col, hov_t > 0.35, selected || act_t > 0.45));

    let cp = ui.painter().with_clip_rect(rect.shrink(1.0));
    let stage_center = Pos2::new(rect.center().x, rect.top() + (tile_h - 32.0) * 0.48);
    let ring_r = (w * 0.37).min(41.0);

    // Delicate orbital halo + diamond reticles framing the hero without hard edges
    let halo_col = Color32::from_rgba_unmultiplied(attr_col.r(), attr_col.g(), attr_col.b(), 32);
    let inner_halo_col = Color32::from_rgba_unmultiplied(255, 255, 255, 16);
    cp.circle_stroke(stage_center, ring_r, Stroke::new(1.0_f32, halo_col));
    cp.circle_stroke(
        Pos2::new(stage_center.x, stage_center.y + 3.0),
        ring_r * 0.72,
        Stroke::new(0.8_f32, inner_halo_col),
    );
    for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let px = stage_center.x + sx * ring_r * 0.707;
        let py = stage_center.y + sy * ring_r * 0.707;
        cp.circle_filled(
            Pos2::new(px, py),
            1.5,
            Color32::from_rgba_unmultiplied(attr_col.r(), attr_col.g(), attr_col.b(), 68),
        );
    }

    // Subtle top inner glass specular highlight
    cp.line_segment(
        [
            Pos2::new(rect.left() + 12.0, rect.top() + 1.5),
            Pos2::new(rect.right() - 12.0, rect.top() + 1.5),
        ],
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(255, 255, 255, if selected { 40 } else { 22 }),
        ),
    );

    // Character artwork area clipped cleanly to the rounded card frame
    let art_area = Rect::from_min_max(
        Pos2::new(rect.left() + 4.0, rect.top() + 6.0),
        Pos2::new(rect.right() - 4.0, rect.bottom() - 28.0),
    );
    if let Some((tid, raw_sz)) = hero_model {
        let aspect = if raw_sz.y > 0.0 {
            raw_sz.x / raw_sz.y
        } else {
            1.0
        };
        let mut draw_h = art_area.height() + 10.0;
        let mut draw_w = draw_h * aspect;
        let max_w = art_area.width() + 10.0;
        if draw_w > max_w {
            draw_w = max_w;
            draw_h = draw_w / aspect.max(0.2);
        }
        let img_rect = Rect::from_center_size(
            Pos2::new(art_area.center().x, art_area.center().y + 2.0),
            Vec2::new(draw_w, draw_h),
        );
        let mut clipped_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(1.0)));
        clipped_ui.set_clip_rect(rect.shrink(1.0));
        egui::Image::new((tid, img_rect.size())).paint_at(&clipped_ui, img_rect);
    } else if let Some(tid) = hero_portrait {
        let pw = (art_area.width() - 8.0).min(72.0);
        let ph = pw * 0.56;
        let img_rect = Rect::from_center_size(art_area.center(), Vec2::new(pw, ph));
        egui::Image::new((tid, img_rect.size()))
            .corner_radius(CornerRadius::same(6))
            .paint_at(ui, img_rect);
    } else {
        let cc = art_area.center();
        let p = ui.painter();
        p.circle_filled(
            cc,
            18.0,
            Color32::from_rgba_unmultiplied(attr_col.r(), attr_col.g(), attr_col.b(), 32),
        );
        p.circle_stroke(cc, 18.0, Stroke::new(1.5_f32, attr_col));
        p.text(
            cc,
            egui::Align2::CENTER_CENTER,
            short_code,
            FontId::new(13.0, egui::FontFamily::Name("heading".into())),
            palette::text(),
        );
    }

    let p = ui.painter();

    // Seamless vertical gradient bottom vignette holding centered hero name without harsh box seam
    p.add(hero_card_name_fade_mesh(rect, 10.0));
    let div_y = rect.bottom() - 29.0;
    let div_col = if selected { palette::crimson() } else { attr_col };
    let div_a = if selected { 72 } else { 30 };
    p.line_segment(
        [Pos2::new(rect.left() + 26.0, div_y), Pos2::new(rect.right() - 26.0, div_y)],
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(div_col.r(), div_col.g(), div_col.b(), div_a / 2),
        ),
    );
    p.line_segment(
        [
            Pos2::new(rect.center().x - w * 0.18, div_y),
            Pos2::new(rect.center().x + w * 0.18, div_y),
        ],
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(div_col.r(), div_col.g(), div_col.b(), div_a),
        ),
    );

    // Top-left priority # badge (when from "Мои герои") or attribute pill
    if let Some(rank) = fav_rank {
        let badge_c = Pos2::new(rect.left() + 15.0, rect.top() + 15.0);
        draw_centered_circle_badge(
            p,
            badge_c,
            9.5,
            palette::crimson(),
            &rank.to_string(),
            10.2,
            None,
        );
    } else {
        let badge_rect = Rect::from_min_size(Pos2::new(rect.left() + 6.0, rect.top() + 6.0), Vec2::new(28.0, 15.0));
        p.rect(
            badge_rect,
            CornerRadius::same(5),
            Color32::from_rgba_unmultiplied(14, 14, 20, 215),
            Stroke::new(
                0.8_f32,
                Color32::from_rgba_unmultiplied(attr_col.r(), attr_col.g(), attr_col.b(), 80),
            ),
            egui::StrokeKind::Inside,
        );
        p.text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            attr.short(),
            FontId::proportional(9.0),
            attr_col,
        );
    }

    let name_bar = Rect::from_min_max(
        Pos2::new(rect.left() + 1.0, rect.bottom() - 30.0),
        Pos2::new(rect.right() - 1.0, rect.bottom() - 1.0),
    );

    let max_text_w = (w - 6.0).max(40.0);
    let hero_bar_text = Color32::from_rgb(244, 243, 248);
    let mut name_size = 11.2_f32;
    let longest_word = hero_name.split_whitespace().max_by_key(|s| s.len()).unwrap_or(hero_name);
    while name_size > 9.0 {
        let test_w = p
            .layout_no_wrap(
                longest_word.to_string(),
                FontId::new(name_size, egui::FontFamily::Name("heading".into())),
                hero_bar_text,
            )
            .size()
            .x;
        if test_w <= max_text_w {
            break;
        }
        name_size -= 0.4;
    }

    let mut job = egui::text::LayoutJob::simple(
        hero_name.to_string(),
        FontId::new(name_size, egui::FontFamily::Name("heading".into())),
        hero_bar_text,
        max_text_w,
    );
    job.halign = egui::Align::Center;
    let galley = p.layout_job(job);
    let text_pos = Pos2::new(
        rect.center().x,
        name_bar.center().y - galley.size().y * 0.5,
    );
    p.galley(text_pos, galley, hero_bar_text);

    // Outer frame drawn last so rounded corners stay crisp over artwork and nameplate fade
    p.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(if selected { 1.4_f32 } else { 1.0_f32 }, border),
        egui::StrokeKind::Inside,
    );

    resp
}

pub fn draw_timer_tile(
    ui: &mut egui::Ui,
    timer: &MapTimerItem,
    format_clock_fn: fn(i32) -> String,
) {
    let bg = if timer.highlight {
        Color32::from_rgba_unmultiplied(230, 172, 78, 28)
    } else {
        palette::card_alt()
    };
    let border = if timer.highlight {
        palette::gold()
    } else {
        palette::border()
    };
    let accent = if timer.highlight {
        palette::gold()
    } else {
        match timer.label.as_str() {
            "Лотосы" | "Мудрость" | "Руны воды" => palette::blue(),
            "Терзатель" => palette::crimson(),
            _ => palette::green(),
        }
    };

    egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(egui::Margin::symmetric(10, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon_rect, _) =
                    ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                draw_timer_glyph(ui.painter(), icon_rect.center(), &timer.label, accent);
                ui.label(RichText::new(&timer.label).size(11.0).color(palette::muted()));
            });
            ui.add_space(3.0);
            ui.label(
                RichText::new(format_clock_fn(timer.seconds_left))
                    .font(FontId::new(17.0, egui::FontFamily::Name("heading".into())))
                    .color(if timer.highlight {
                        palette::gold()
                    } else {
                        palette::text()
                    }),
            );
            ui.add_space(4.0);

            let frac = (1.0 - (timer.seconds_left as f32 / 120.0)).clamp(0.08, 1.0);
            let (bar_rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 3.0),
                egui::Sense::hover(),
            );
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::same(2), palette::track_bg());
            let fill_rect = Rect::from_min_size(
                bar_rect.min,
                Vec2::new(bar_rect.width() * frac, bar_rect.height()),
            );
            ui.painter()
                .rect_filled(fill_rect, CornerRadius::same(2), accent);
        });
}

fn draw_timer_glyph(painter: &egui::Painter, c: Pos2, label: &str, color: Color32) {
    let s = Stroke::new(1.4_f32, color);
    if label.contains("Мудрост") {
        let pts = vec![
            Pos2::new(c.x, c.y - 5.0),
            Pos2::new(c.x + 4.0, c.y),
            Pos2::new(c.x, c.y + 5.0),
            Pos2::new(c.x - 4.0, c.y),
        ];
        painter.add(egui::Shape::convex_polygon(
            pts,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 40),
            s,
        ));
    } else if label.contains("Лотос") {
        painter.circle_stroke(Pos2::new(c.x - 2.0, c.y), 3.0, s);
        painter.circle_stroke(Pos2::new(c.x + 2.0, c.y), 3.0, s);
    } else if label.contains("богатств") {
        painter.circle_stroke(c, 4.5, s);
        painter.circle_filled(c, 1.5, color);
    } else {
        painter.circle_stroke(c, 4.5, s);
        painter.line_segment([c, Pos2::new(c.x, c.y - 3.0)], s);
        painter.line_segment([c, Pos2::new(c.x + 2.5, c.y)], s);
    }
}

pub fn draw_segmented_bar(
    ui: &mut egui::Ui,
    label: &str,
    cur: i32,
    max: i32,
    pct: i32,
    color: Color32,
    segments: usize,
) {
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).size(11.0).color(palette::muted()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{cur} / {max}")).size(11.0).color(palette::text()));
            });
        });

        let frac = (pct.clamp(0, 100) as f32) / 100.0;
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(3), palette::track_bg());

        let fill_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width() * frac, rect.height()));
        p.rect_filled(fill_rect, CornerRadius::same(3), color);

        if segments > 1 {
            let bgc = palette::card();
            for i in 1..segments {
                let x = rect.left() + rect.width() * (i as f32 / segments as f32);
                p.line_segment(
                    [Pos2::new(x, rect.top() + 1.0), Pos2::new(x, rect.bottom() - 1.0)],
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(bgc.r(), bgc.g(), bgc.b(), 180)),
                );
            }
        }
    });
}

pub fn draw_pace_gauge(ui: &mut egui::Ui, actual: i32, expected: i32, delta: i32) {
    let target_scale = (expected.max(1) as f32) * 1.35;
    let actual_frac = (actual as f32 / target_scale).clamp(0.03, 1.0);
    let expected_frac = (expected as f32 / target_scale).clamp(0.05, 0.95);
    let bar_col = if delta >= 0 {
        palette::green()
    } else if delta >= -6 {
        palette::gold()
    } else {
        palette::crimson()
    };

    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), egui::Sense::hover());
    let p = ui.painter();
    let track = Rect::from_min_size(
        Pos2::new(rect.left(), rect.center().y - 2.5),
        Vec2::new(rect.width(), 5.0),
    );
    p.rect_filled(track, CornerRadius::same(3), palette::track_bg());
    p.rect_filled(
        Rect::from_min_size(track.min, Vec2::new(track.width() * actual_frac, track.height())),
        CornerRadius::same(3),
        bar_col,
    );
    let mark_x = track.left() + track.width() * expected_frac;
    p.line_segment(
        [Pos2::new(mark_x, rect.top()), Pos2::new(mark_x, rect.bottom())],
        Stroke::new(2.0_f32, palette::text()),
    );
}

/// Compact stat tile for Live Match telemetry (KDA, Last Hits/Denies, GPM/XPM, Gold).
pub fn draw_stat_kpi(ui: &mut egui::Ui, title: &str, value: &str, sub: &str, accent: Color32) {
    let resp = egui::Frame::NONE
        .fill(palette::card_alt())
        .stroke(Stroke::new(1.0_f32, palette::border()))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(9, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(10.0).color(palette::muted()));
            ui.add_space(2.0);
            ui.label(
                RichText::new(value)
                    .font(FontId::new(14.5, egui::FontFamily::Name("heading".into())))
                    .color(accent),
            );
            if !sub.is_empty() {
                ui.label(RichText::new(sub).size(10.5).color(palette::subtle()));
            }
        })
        .response;

    // Subtle colored top accent line inside the stat card
    let r = resp.rect;
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(r.left() + 8.0, r.top() + 1.0), Vec2::new((r.width() - 16.0).max(8.0), 2.0)),
        CornerRadius::same(1),
        accent,
    );
}

pub fn draw_screen_preview(ui: &mut egui::Ui, current: &mut OverlayPosition) -> bool {
    let mut changed = false;
    let avail_w = ui.available_width();
    let (stage, response) = ui.allocate_exact_size(Vec2::new(avail_w, 126.0), egui::Sense::click());
    let preview_w = avail_w.min(260.0);
    let rect = Rect::from_center_size(stage.center(), Vec2::new(preview_w, 122.0));
    let p = ui.painter();

    p.rect_filled(rect, CornerRadius::same(10), palette::bg());
    p.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, palette::border()),
        egui::StrokeKind::Inside,
    );

    // Subtle Dota 2 HUD silhouettes
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.center().x - 46.0, rect.top() + 6.0),
            Vec2::new(92.0, 5.0),
        ),
        CornerRadius::same(2),
        palette::card_alt(),
    );
    let minimap = Rect::from_min_size(
        Pos2::new(rect.left() + 7.0, rect.bottom() - 35.0),
        Vec2::new(28.0, 28.0),
    );
    p.rect_filled(minimap, CornerRadius::same(3), palette::pill_bg());
    p.rect_stroke(
        minimap,
        CornerRadius::same(3),
        Stroke::new(1.0_f32, palette::pill_border()),
        egui::StrokeKind::Inside,
    );
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.center().x - 38.0, rect.bottom() - 16.0),
            Vec2::new(76.0, 10.0),
        ),
        CornerRadius::same(2),
        palette::pill_bg(),
    );

    let zones = [
        (
            OverlayPosition::TopCenter,
            Rect::from_min_size(
                Pos2::new(rect.center().x - 38.0, rect.top() + 18.0),
                Vec2::new(76.0, 20.0),
            ),
        ),
        (
            OverlayPosition::TopRight,
            Rect::from_min_size(
                Pos2::new(rect.right() - 74.0, rect.top() + 18.0),
                Vec2::new(66.0, 20.0),
            ),
        ),
        (
            OverlayPosition::AboveMinimap,
            Rect::from_min_size(
                Pos2::new(rect.left() + 7.0, rect.bottom() - 62.0),
                Vec2::new(76.0, 20.0),
            ),
        ),
    ];

    if response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            for (anchor, zone_rect) in &zones {
                if zone_rect.expand(6.0).contains(pos) {
                    *current = *anchor;
                    changed = true;
                    break;
                }
            }
        }
    }

    for (anchor, zone_rect) in &zones {
        let active = *current == *anchor;
        let acc = palette::crimson();
        let fill = if active {
            Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 52)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 10)
        };
        let stroke = if active {
            Stroke::new(1.5_f32, palette::crimson())
        } else {
            Stroke::new(1.0_f32, palette::pill_border())
        };
        p.rect_filled(*zone_rect, CornerRadius::same(5), fill);
        p.rect_stroke(
            *zone_rect,
            CornerRadius::same(5),
            stroke,
            egui::StrokeKind::Inside,
        );
    }

    changed
}

/// Live-scaled & live-opacity preview of the compact in-game notification toast card inside the Overlay tab.
pub fn draw_toast_preview_card(ui: &mut egui::Ui, scale_pct: i32, opacity_pct: i32) {
    let w = ui.available_width();
    let stage_h = 92.0_f32;
    let (stage, _) = ui.allocate_exact_size(Vec2::new(w, stage_h), egui::Sense::hover());
    let p = ui.painter();

    let s = (scale_pct as f32 / 100.0).clamp(0.5, 1.5);
    let op = (opacity_pct as f32 / 100.0).clamp(0.25, 1.0);
    let alpha_c = |col: Color32, base_a: u8| -> Color32 {
        Color32::from_rgba_unmultiplied(
            col.r(),
            col.g(),
            col.b(),
            ((base_a as f32) * op).round().clamp(12.0, 255.0) as u8,
        )
    };

    let width_frac = (0.64 + (s - 0.5) * 0.36).clamp(0.64, 1.0);
    let card_w = (w * width_frac).min(w);
    let card_h = (52.0 * s).clamp(28.0, 82.0);
    let rect = Rect::from_center_size(stage.center(), Vec2::new(card_w, card_h));
    let rad = (11.0 * s).round().clamp(6.0, 18.0) as u8;

    p.rect_filled(
        rect,
        CornerRadius::same(rad),
        alpha_c(palette::card_hero(), 248),
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(rad),
        Stroke::new(1.1_f32, alpha_c(palette::border_crimson(), 255)),
        egui::StrokeKind::Inside,
    );

    // Glowing icon crystal on the left matched with active app theme accent
    let ic = Pos2::new(rect.left() + 26.0 * s, rect.center().y);
    p.circle_filled(
        ic,
        14.0 * s,
        alpha_c(palette::crimson(), 42),
    );
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(ic.x, ic.y - 9.5 * s),
            Pos2::new(ic.x + 7.4 * s, ic.y),
            Pos2::new(ic.x, ic.y + 9.5 * s),
            Pos2::new(ic.x - 7.4 * s, ic.y),
        ],
        alpha_c(palette::crimson(), 255),
        Stroke::new(1.0_f32, alpha_c(palette::accent_hover(), 255)),
    ));
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(ic.x, ic.y - 4.8 * s),
            Pos2::new(ic.x + 3.5 * s, ic.y),
            Pos2::new(ic.x, ic.y + 4.8 * s),
            Pos2::new(ic.x - 3.5 * s, ic.y),
        ],
        alpha_c(palette::text(), 235),
        Stroke::NONE,
    ));

    // Single headline centered vertically directly opposite the rune icon
    let clip = rect.shrink2(Vec2::new(10.0 * s, 2.0));
    let cp = p.with_clip_rect(clip);
    cp.text(
        Pos2::new(rect.left() + 48.0 * s, rect.center().y),
        egui::Align2::LEFT_CENTER,
        "Руна усиления через 20 секунд",
        FontId::new((12.4 * s).clamp(8.5, 19.0), egui::FontFamily::Name("heading".into())),
        alpha_c(palette::text(), 255),
    );

    // Lifetime progress bar at bottom
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.left() + 14.0 * s, rect.bottom() - (4.0 * s).max(2.5)),
            Vec2::new((rect.width() - 28.0 * s).max(16.0) * 0.68, (2.2 * s).max(1.5)),
        ),
        CornerRadius::same(2),
        alpha_c(palette::crimson(), 255),
    );
}

/// Crisp window control icon (`minimize` = horizontal dash, `!minimize` = close X).
pub fn draw_window_control_icon(painter: &egui::Painter, c: Pos2, minimize: bool, color: Color32) {
    let s = Stroke::new(1.55_f32, color);
    if minimize {
        painter.line_segment(
            [Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x + 5.0, c.y)],
            s,
        );
    } else {
        painter.line_segment(
            [Pos2::new(c.x - 4.4, c.y - 4.4), Pos2::new(c.x + 4.4, c.y + 4.4)],
            s,
        );
        painter.line_segment(
            [Pos2::new(c.x + 4.4, c.y - 4.4), Pos2::new(c.x - 4.4, c.y + 4.4)],
            s,
        );
    }
}
