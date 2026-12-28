use crate::coach::draft::{HeroAttr, HeroProfile};
use crate::coach::{MapTimerItem, Role};
use crate::overlay::OverlayPosition;
use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Stroke, Vec2};

pub mod palette {
    use eframe::egui::Color32;

    pub const SIDEBAR_BG: Color32 = Color32::from_rgb(16, 15, 19);
    pub const BG: Color32 = Color32::from_rgb(19, 18, 22);
    pub const CARD: Color32 = Color32::from_rgb(26, 24, 30);
    pub const CARD_HERO: Color32 = Color32::from_rgb(32, 23, 30);
    pub const CARD_ALT: Color32 = Color32::from_rgb(34, 31, 40);
    pub const BORDER: Color32 = Color32::from_rgb(48, 44, 56);
    pub const BORDER_CRIMSON: Color32 = Color32::from_rgb(138, 48, 68);

    pub const TEXT: Color32 = Color32::from_rgb(242, 240, 245);
    pub const MUTED: Color32 = Color32::from_rgb(149, 143, 158);
    pub const SUBTLE: Color32 = Color32::from_rgb(104, 98, 114);

    pub const CRIMSON: Color32 = Color32::from_rgb(224, 70, 94);
    pub const GOLD: Color32 = Color32::from_rgb(230, 172, 78);
    pub const GREEN: Color32 = Color32::from_rgb(68, 186, 130);
    pub const RED: Color32 = Color32::from_rgb(224, 84, 96);
    pub const BLUE: Color32 = Color32::from_rgb(85, 164, 232);
}

/// Minimal outlined user-account silhouette icon.
pub fn draw_account_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.5_f32, color);
    painter.circle_stroke(Pos2::new(c.x, c.y - 2.8), 3.3, s);
    let shoulder = vec![
        Pos2::new(c.x - 5.5, c.y + 5.8),
        Pos2::new(c.x - 4.2, c.y + 2.7),
        Pos2::new(c.x - 1.5, c.y + 1.8),
        Pos2::new(c.x + 1.5, c.y + 1.8),
        Pos2::new(c.x + 4.2, c.y + 2.7),
        Pos2::new(c.x + 5.5, c.y + 5.8),
    ];
    painter.add(egui::Shape::line(shoulder, s));
}

pub fn draw_heart_icon(painter: &egui::Painter, c: Pos2, size: f32, filled: bool, color: Color32) {
    let r = size * 0.25;
    if filled {
        painter.circle_filled(Pos2::new(c.x - r, c.y - r * 0.45), r, color);
        painter.circle_filled(Pos2::new(c.x + r, c.y - r * 0.45), r, color);
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(c.x - r * 1.92, c.y - r * 0.05),
                Pos2::new(c.x + r * 1.92, c.y - r * 0.05),
                Pos2::new(c.x, c.y + r * 2.15),
            ],
            color,
            Stroke::NONE,
        ));
    } else {
        let s = Stroke::new(1.4_f32, color);
        let pts = vec![
            Pos2::new(c.x, c.y + r * 2.0),
            Pos2::new(c.x - r * 1.9, c.y - r * 0.1),
            Pos2::new(c.x - r * 1.8, c.y - r * 1.15),
            Pos2::new(c.x - r * 0.8, c.y - r * 1.55),
            Pos2::new(c.x, c.y - r * 0.7),
            Pos2::new(c.x + r * 0.8, c.y - r * 1.55),
            Pos2::new(c.x + r * 1.8, c.y - r * 1.15),
            Pos2::new(c.x + r * 1.9, c.y - r * 0.1),
        ];
        painter.add(egui::Shape::closed_line(pts, s));
    }
}

pub fn draw_ban_icon(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let s = Stroke::new(1.4_f32, color);
    painter.circle_stroke(c, r, s);
    let d = r * 0.68;
    painter.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)], s);
}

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
    Subtitles,
    Bell,
    WardTarget,
    FarmRoute,
    MapFold,
    VolumeOff,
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

/// Real Telegram paper-plane dart vector icon (Screenshot #12).
pub fn draw_telegram_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    // Main outer wing triangle tilted toward upper-right
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x + 6.4, c.y - 5.2),
            Pos2::new(c.x - 6.6, c.y - 0.3),
            Pos2::new(c.x - 1.5, c.y + 1.6),
        ],
        color,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x + 6.4, c.y - 5.2),
            Pos2::new(c.x + 3.2, c.y + 5.6),
            Pos2::new(c.x - 1.4, c.y + 1.6),
        ],
        color,
        Stroke::NONE,
    ));
    // Inner paper fold crease line
    painter.line_segment(
        [Pos2::new(c.x + 5.2, c.y - 4.2), Pos2::new(c.x - 1.4, c.y + 1.6)],
        Stroke::new(1.15_f32, palette::CARD_ALT),
    );
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x - 1.4, c.y + 1.6),
            Pos2::new(c.x - 1.0, c.y + 4.8),
            Pos2::new(c.x + 0.9, c.y + 3.1),
        ],
        Color32::from_rgb(138, 134, 148),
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
        SettingIcon::Subtitles => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(12.0, 9.0)),
                CornerRadius::same(2),
                s,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([Pos2::new(c.x - 3.5, c.y + 1.5), Pos2::new(c.x - 0.5, c.y + 1.5)], s);
            painter.line_segment([Pos2::new(c.x + 0.8, c.y + 1.5), Pos2::new(c.x + 3.5, c.y + 1.5)], s);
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
        SettingIcon::VolumeOff => {
            painter.add(egui::Shape::closed_line(
                vec![
                    Pos2::new(c.x - 5.2, c.y - 2.0),
                    Pos2::new(c.x - 2.6, c.y - 2.0),
                    Pos2::new(c.x + 0.6, c.y - 4.6),
                    Pos2::new(c.x + 0.6, c.y + 4.6),
                    Pos2::new(c.x - 2.6, c.y + 2.0),
                    Pos2::new(c.x - 5.2, c.y + 2.0),
                ],
                s,
            ));
            painter.line_segment(
                [Pos2::new(c.x + 2.6, c.y - 2.4), Pos2::new(c.x + 5.8, c.y + 2.4)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x + 5.8, c.y - 2.4), Pos2::new(c.x + 2.6, c.y + 2.4)],
                s,
            );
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
                palette::GOLD
            } else {
                palette::BLUE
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
                palette::CRIMSON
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
            let col = palette::CRIMSON;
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
                Stroke::new(2.0_f32, palette::GOLD),
            );
        }
        MapMarkerKind::GankTarget => {
            let col = palette::CRIMSON;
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

    p.rect_filled(rect, CornerRadius::same(12), Color32::from_rgb(13, 18, 23));
    p.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0_f32, palette::BORDER),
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
        Color32::from_rgb(38, 43, 48),
    );
    p.rect_filled(
        Rect::from_min_size(Pos2::new(hud_x + 12.0, rect.bottom() - 42.0), Vec2::new(42.0, 28.0)),
        CornerRadius::same(4),
        Color32::from_rgb(56, 62, 68),
    );

    // Minimap terrain plate + river diagonal
    p.rect_filled(map_rect, CornerRadius::same(7), Color32::from_rgb(28, 35, 34));
    p.rect_stroke(
        map_rect,
        CornerRadius::same(7),
        Stroke::new(1.1_f32, Color32::from_rgb(76, 94, 78)),
        egui::StrokeKind::Inside,
    );
    // Subtle inner map lines (river & lanes)
    let mpad = 7.0;
    let inner = map_rect.shrink(mpad);
    p.rect_stroke(
        inner,
        CornerRadius::same(3),
        Stroke::new(1.0_f32, Color32::from_rgb(48, 58, 54)),
        egui::StrokeKind::Inside,
    );
    p.line_segment(
        [inner.left_bottom(), inner.right_top()],
        Stroke::new(3.5_f32, Color32::from_rgb(38, 52, 56)),
    );
    p.line_segment(
        [inner.left_top(), inner.right_bottom()],
        Stroke::new(1.5_f32, Color32::from_rgb(44, 54, 50)),
    );
    // Radiant (bottom-left green) & Dire (top-right red) anchors
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(inner.left(), inner.bottom() - 10.0),
            Vec2::splat(10.0),
        ),
        CornerRadius::same(2),
        Color32::from_rgb(138, 174, 96),
    );
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(inner.right() - 10.0, inner.top()),
            Vec2::splat(10.0),
        ),
        CornerRadius::same(2),
        Color32::from_rgb(196, 86, 86),
    );

    // Coordinates relative to minimap center/size
    let pt = |u: f32, v: f32| Pos2::new(map_rect.left() + map_sz * u, map_rect.top() + map_sz * v);

    if farm_on {
        let route = [pt(0.32, 0.78), pt(0.38, 0.64), pt(0.56, 0.56), pt(0.72, 0.68)];
        p.add(egui::Shape::line(route.to_vec(), Stroke::new(2.2_f32, palette::GOLD)));
        p.circle_filled(route[0], 4.5, Color32::from_rgb(245, 244, 248));
        p.circle_stroke(route[0], 4.5, Stroke::new(1.6_f32, palette::BG));
        for node in &route[1..] {
            p.circle_filled(*node, 4.6, palette::GOLD);
            p.circle_stroke(*node, 4.6, Stroke::new(1.6_f32, palette::BG));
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
        Color32::from_rgb(48, 45, 54),
    );
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.left() + pad, cy - 2.2),
            Vec2::new(track_w * frac, 4.4),
        ),
        CornerRadius::same(2),
        Color32::from_rgb(198, 56, 78),
    );
    let knob_x = rect.left() + pad + track_w * frac;
    let active = resp.hovered() || resp.dragged();
    if active {
        p.circle_filled(
            Pos2::new(knob_x, cy),
            11.0,
            Color32::from_rgba_unmultiplied(224, 70, 94, 42),
        );
    }
    let r = if active { 7.8 } else { 6.5 };
    p.circle_filled(Pos2::new(knob_x, cy), r, palette::CRIMSON);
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
        .fill(Color32::from_rgb(19, 18, 22))
        .stroke(Stroke::new(1.0_f32, palette::BORDER))
        .corner_radius(CornerRadius::same(17))
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            let total_w = ui.available_width().max(120.0);
            ui.set_width(total_w);
            let n = choices.len().max(1);
            let seg_w = total_w / n as f32;
            let (outer_rect, _) =
                ui.allocate_exact_size(Vec2::new(total_w, 28.0), egui::Sense::hover());

            for (i, &(val, lbl)) in choices.iter().enumerate() {
                let seg_rect = Rect::from_min_size(
                    Pos2::new(outer_rect.left() + i as f32 * seg_w, outer_rect.top()),
                    Vec2::new(seg_w, 28.0),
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

                if act_t > 0.02 || hov_t > 0.02 || prs_t > 0.02 {
                    let base = Color32::from_rgba_unmultiplied(255, 255, 255, (12.0 * hov_t) as u8);
                    let act_fill = Color32::from_rgba_unmultiplied(
                        52,
                        28,
                        35,
                        (255.0 * act_t.clamp(0.0, 1.0)) as u8,
                    );
                    let fill = if act_t > 0.1 { act_fill } else { base };
                    ui.painter().rect_filled(seg_rect, CornerRadius::same(14), fill);
                    if act_t > 0.05 {
                        ui.painter().rect_stroke(
                            seg_rect,
                            CornerRadius::same(14),
                            Stroke::new(
                                1.0_f32,
                                Color32::from_rgba_unmultiplied(
                                    150,
                                    52,
                                    74,
                                    (255.0 * act_t.clamp(0.0, 1.0)) as u8,
                                ),
                            ),
                            egui::StrokeKind::Inside,
                        );
                    }
                }

                let txt_col = if active {
                    palette::TEXT
                } else if resp.hovered() {
                    Color32::from_rgb(218, 214, 224)
                } else {
                    palette::MUTED
                };
                let galley = ui.painter().layout_no_wrap(
                    lbl.to_string(),
                    FontId::proportional(11.8),
                    txt_col,
                );
                let cy = seg_rect.center().y;
                if active {
                    let check_w = 10.0;
                    let gap = 4.0;
                    let combined_w = check_w + gap + galley.size().x;
                    let start_x = seg_rect.center().x - combined_w * 0.5;
                    let ck = Stroke::new(1.5_f32, Color32::from_rgb(235, 210, 216));
                    ui.painter().line_segment(
                        [Pos2::new(start_x + 1.0, cy + 0.2), Pos2::new(start_x + 3.8, cy + 3.2)],
                        ck,
                    );
                    ui.painter().line_segment(
                        [Pos2::new(start_x + 3.8, cy + 3.2), Pos2::new(start_x + 9.2, cy - 3.0)],
                        ck,
                    );
                    ui.painter().galley(
                        Pos2::new(start_x + check_w + gap, cy - galley.size().y * 0.5),
                        galley,
                        txt_col,
                    );
                } else {
                    ui.painter().galley(
                        Pos2::new(
                            seg_rect.center().x - galley.size().x * 0.5,
                            cy - galley.size().y * 0.5,
                        ),
                        galley,
                        txt_col,
                    );
                }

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

/// Draw vector account menu icons (0: Telegram dart, 1: Heart, 2: Download tray).
pub fn draw_account_row_icon(painter: &egui::Painter, c: Pos2, kind: u8, color: Color32) {
    let s = Stroke::new(1.45_f32, color);
    match kind {
        0 => {
            draw_telegram_icon(painter, c, color);
        }
        1 => {
            draw_heart_icon(painter, c, 12.0, false, color);
        }
        2 => {
            painter.line_segment([Pos2::new(c.x, c.y - 5.2), Pos2::new(c.x, c.y + 2.2)], s);
            painter.line_segment([Pos2::new(c.x - 2.8, c.y - 0.6), Pos2::new(c.x, c.y + 2.2)], s);
            painter.line_segment([Pos2::new(c.x + 2.8, c.y - 0.6), Pos2::new(c.x, c.y + 2.2)], s);
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(c.x - 5.2, c.y + 2.8),
                    Pos2::new(c.x - 5.2, c.y + 5.2),
                    Pos2::new(c.x + 5.2, c.y + 5.2),
                    Pos2::new(c.x + 5.2, c.y + 2.8),
                ],
                s,
            ));
        }
        _ => {}
    }
}

pub fn draw_pts_toggle(ui: &mut egui::Ui, value: &mut bool) -> bool {
    let desired = Vec2::new(38.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if resp.clicked() {
        *value = !*value;
    }
    let anim = ui.ctx().animate_bool(resp.id, *value);
    let bg = if *value {
        Color32::from_rgb(56, 26, 34)
    } else {
        Color32::from_rgb(44, 42, 52)
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(10), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(
            1.0_f32,
            if *value {
                Color32::from_rgb(138, 48, 68)
            } else {
                palette::BORDER
            },
        ),
        egui::StrokeKind::Inside,
    );
    let knob_x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, anim);
    p.circle_filled(
        Pos2::new(knob_x, rect.center().y),
        7.5,
        if *value {
            Color32::from_rgb(208, 62, 82)
        } else {
            Color32::from_rgb(138, 134, 146)
        },
    );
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

pub const HERO_POOL_TILE_H: f32 = 175.0_f32;

/// Fixed-height hero card modeled after PTS Booster with 3D model render and aligned uniform sizing.
pub fn draw_hero_pool_tile(
    ui: &mut egui::Ui,
    hero: &HeroProfile,
    hero_model: Option<(egui::TextureId, Vec2)>,
    hero_portrait: Option<egui::TextureId>,
    selected: bool,
) -> egui::Response {
    let attr_col = attr_color(hero.attr);
    let tile_h = HERO_POOL_TILE_H;
    let w = ui.available_width().max(64.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, tile_h), egui::Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }

    let fill = if selected {
        palette::CARD_HERO
    } else if resp.hovered() {
        Color32::from_rgb(40, 36, 48)
    } else {
        palette::CARD_ALT
    };
    let border = if selected {
        palette::CRIMSON
    } else if resp.hovered() {
        Color32::from_rgb(92, 82, 108)
    } else {
        palette::BORDER
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(10),
        fill,
        Stroke::new(if selected { 1.3_f32 } else { 1.0_f32 }, border),
        egui::StrokeKind::Middle,
    );

    // Subtle atmospheric radial aura behind the 3D hero model
    let glow_center = Pos2::new(rect.center().x, rect.top() + (tile_h - 32.0) * 0.5);
    let glow_r = (w * 0.46).min(54.0);
    ui.painter().circle_filled(
        glow_center,
        glow_r,
        Color32::from_rgba_unmultiplied(attr_col.r(), attr_col.g(), attr_col.b(), 20),
    );
    ui.painter().circle_filled(
        glow_center,
        glow_r * 0.65,
        Color32::from_rgba_unmultiplied(attr_col.r(), attr_col.g(), attr_col.b(), 28),
    );

    // Character artwork area (upper 94 px inside fixed 128 px card)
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
        let clipped_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(1.0)));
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
            hero.short_code,
            FontId::new(13.0, egui::FontFamily::Name("heading".into())),
            palette::TEXT,
        );
    }

    let p = ui.painter();

    // Top-left compact attribute pill
    let badge_rect = Rect::from_min_size(Pos2::new(rect.left() + 6.0, rect.top() + 6.0), Vec2::new(28.0, 15.0));
    p.rect_filled(
        badge_rect,
        CornerRadius::same(4),
        Color32::from_rgba_unmultiplied(16, 15, 20, 210),
    );
    p.text(
        badge_rect.center(),
        egui::Align2::CENTER_CENTER,
        hero.attr.short(),
        FontId::proportional(9.0),
        attr_col,
    );

    // Smooth dark bottom vignette holding centered hero name without word-splitting single words
    let name_bar = Rect::from_min_max(
        Pos2::new(rect.left() + 1.0, rect.bottom() - 32.0),
        Pos2::new(rect.right() - 1.0, rect.bottom() - 1.0),
    );
    p.rect_filled(
        name_bar,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 9,
            se: 9,
        },
        Color32::from_rgba_unmultiplied(18, 16, 22, 220),
    );

    let max_text_w = (w - 6.0).max(40.0);
    let mut name_size = 11.2_f32;
    let longest_word = hero.name.split_whitespace().max_by_key(|s| s.len()).unwrap_or(hero.name);
    while name_size > 9.0 {
        let test_w = p
            .layout_no_wrap(
                longest_word.to_string(),
                FontId::new(name_size, egui::FontFamily::Name("heading".into())),
                palette::TEXT,
            )
            .size()
            .x;
        if test_w <= max_text_w {
            break;
        }
        name_size -= 0.4;
    }

    let mut job = egui::text::LayoutJob::simple(
        hero.name.to_string(),
        FontId::new(name_size, egui::FontFamily::Name("heading".into())),
        palette::TEXT,
        max_text_w,
    );
    job.halign = egui::Align::Center;
    let galley = p.layout_job(job);
    let text_pos = Pos2::new(
        rect.center().x,
        name_bar.center().y - galley.size().y * 0.5,
    );
    p.galley(text_pos, galley, palette::TEXT);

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
        palette::CARD_ALT
    };
    let border = if timer.highlight {
        palette::GOLD
    } else {
        palette::BORDER
    };
    let accent = if timer.highlight {
        palette::GOLD
    } else {
        match timer.label.as_str() {
            "Лотосы" | "Мудрость" | "Руны воды" => palette::BLUE,
            "Терзатель" => palette::CRIMSON,
            _ => palette::GREEN,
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
                ui.label(RichText::new(&timer.label).size(11.0).color(palette::MUTED));
            });
            ui.add_space(3.0);
            ui.label(
                RichText::new(format_clock_fn(timer.seconds_left))
                    .font(FontId::new(17.0, egui::FontFamily::Name("heading".into())))
                    .color(if timer.highlight {
                        palette::GOLD
                    } else {
                        palette::TEXT
                    }),
            );
            ui.add_space(4.0);

            let frac = (1.0 - (timer.seconds_left as f32 / 120.0)).clamp(0.08, 1.0);
            let (bar_rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 3.0),
                egui::Sense::hover(),
            );
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::same(2), Color32::from_rgb(44, 40, 52));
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
            ui.label(RichText::new(label).size(11.0).color(palette::MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{cur} / {max}")).size(11.0).color(palette::TEXT));
            });
        });

        let frac = (pct.clamp(0, 100) as f32) / 100.0;
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(3), Color32::from_rgb(38, 34, 44));

        let fill_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width() * frac, rect.height()));
        p.rect_filled(fill_rect, CornerRadius::same(3), color);

        if segments > 1 {
            for i in 1..segments {
                let x = rect.left() + rect.width() * (i as f32 / segments as f32);
                p.line_segment(
                    [Pos2::new(x, rect.top() + 1.0), Pos2::new(x, rect.bottom() - 1.0)],
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(16, 14, 18, 160)),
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
        palette::GREEN
    } else if delta >= -6 {
        palette::GOLD
    } else {
        palette::CRIMSON
    };

    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), egui::Sense::hover());
    let p = ui.painter();
    let track = Rect::from_min_size(
        Pos2::new(rect.left(), rect.center().y - 2.5),
        Vec2::new(rect.width(), 5.0),
    );
    p.rect_filled(track, CornerRadius::same(3), Color32::from_rgb(40, 36, 46));
    p.rect_filled(
        Rect::from_min_size(track.min, Vec2::new(track.width() * actual_frac, track.height())),
        CornerRadius::same(3),
        bar_col,
    );
    let mark_x = track.left() + track.width() * expected_frac;
    p.line_segment(
        [Pos2::new(mark_x, rect.top()), Pos2::new(mark_x, rect.bottom())],
        Stroke::new(2.0_f32, palette::TEXT),
    );
}

/// Compact stat tile for Live Match telemetry (KDA, Last Hits/Denies, GPM/XPM, Gold).
pub fn draw_stat_kpi(ui: &mut egui::Ui, title: &str, value: &str, sub: &str, accent: Color32) {
    let resp = egui::Frame::NONE
        .fill(palette::CARD_ALT)
        .stroke(Stroke::new(1.0_f32, palette::BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(9, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(10.0).color(palette::MUTED));
            ui.add_space(2.0);
            ui.label(
                RichText::new(value)
                    .font(FontId::new(14.5, egui::FontFamily::Name("heading".into())))
                    .color(accent),
            );
            if !sub.is_empty() {
                ui.label(RichText::new(sub).size(10.5).color(palette::SUBTLE));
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

    p.rect_filled(rect, CornerRadius::same(10), Color32::from_rgb(14, 13, 17));
    p.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, palette::BORDER),
        egui::StrokeKind::Inside,
    );

    // Subtle Dota 2 HUD silhouettes
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.center().x - 46.0, rect.top() + 6.0),
            Vec2::new(92.0, 5.0),
        ),
        CornerRadius::same(2),
        Color32::from_rgb(38, 35, 44),
    );
    let minimap = Rect::from_min_size(
        Pos2::new(rect.left() + 7.0, rect.bottom() - 35.0),
        Vec2::new(28.0, 28.0),
    );
    p.rect_filled(minimap, CornerRadius::same(3), Color32::from_rgb(32, 30, 38));
    p.rect_stroke(
        minimap,
        CornerRadius::same(3),
        Stroke::new(1.0_f32, Color32::from_rgb(56, 52, 66)),
        egui::StrokeKind::Inside,
    );
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.center().x - 38.0, rect.bottom() - 16.0),
            Vec2::new(76.0, 10.0),
        ),
        CornerRadius::same(2),
        Color32::from_rgb(32, 30, 38),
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
        let fill = if active {
            Color32::from_rgba_unmultiplied(224, 70, 94, 46)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 10)
        };
        let stroke = if active {
            Stroke::new(1.5_f32, palette::CRIMSON)
        } else {
            Stroke::new(1.0_f32, Color32::from_rgb(64, 58, 72))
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
        alpha_c(Color32::from_rgb(25, 20, 17), 248),
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(rad),
        Stroke::new(1.0_f32, alpha_c(Color32::from_rgb(176, 128, 52), 255)),
        egui::StrokeKind::Inside,
    );

    // Glowing Rune crystal icon on the left
    let ic = Pos2::new(rect.left() + 26.0 * s, rect.center().y);
    p.circle_filled(
        ic,
        14.0 * s,
        alpha_c(Color32::from_rgb(238, 178, 74), 38),
    );
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(ic.x, ic.y - 9.5 * s),
            Pos2::new(ic.x + 7.4 * s, ic.y),
            Pos2::new(ic.x, ic.y + 9.5 * s),
            Pos2::new(ic.x - 7.4 * s, ic.y),
        ],
        alpha_c(Color32::from_rgb(240, 184, 78), 255),
        Stroke::new(1.0_f32, alpha_c(Color32::from_rgb(255, 232, 168), 255)),
    ));
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(ic.x, ic.y - 4.8 * s),
            Pos2::new(ic.x + 3.5 * s, ic.y),
            Pos2::new(ic.x, ic.y + 4.8 * s),
            Pos2::new(ic.x - 3.5 * s, ic.y),
        ],
        alpha_c(Color32::from_rgb(255, 242, 198), 255),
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
        alpha_c(palette::TEXT, 255),
    );

    // Lifetime progress bar at bottom
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.left() + 14.0 * s, rect.bottom() - (4.0 * s).max(2.5)),
            Vec2::new((rect.width() - 28.0 * s).max(16.0) * 0.68, (2.2 * s).max(1.5)),
        ),
        CornerRadius::same(2),
        alpha_c(palette::GOLD, 255),
    );
}

/// Crossed-swords vector icon for the header status pill (Screenshot #4).
pub fn draw_crossed_swords_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.35_f32, color);
    // Blade 1 (bottom-left to top-right) + crossguard + pommel
    painter.line_segment(
        [Pos2::new(c.x - 4.8, c.y + 4.8), Pos2::new(c.x + 5.2, c.y - 5.2)],
        s,
    );
    painter.line_segment(
        [Pos2::new(c.x - 4.8, c.y + 1.6), Pos2::new(c.x - 1.6, c.y + 4.8)],
        s,
    );
    // Blade 2 (bottom-right to top-left) + crossguard
    painter.line_segment(
        [Pos2::new(c.x + 4.8, c.y + 4.8), Pos2::new(c.x - 5.2, c.y - 5.2)],
        s,
    );
    painter.line_segment(
        [Pos2::new(c.x + 4.8, c.y + 1.6), Pos2::new(c.x + 1.6, c.y + 4.8)],
        s,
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
