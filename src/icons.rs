use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

pub fn show(ui: &mut egui::Ui, kind: &str, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    draw(ui.painter(), rect, kind, color);
}

pub fn draw(p: &egui::Painter, rect: Rect, kind: &str, color: Color32) {
    let r = Rect::from_center_size(
        rect.center(),
        Vec2::splat(rect.width().min(rect.height()) * 0.72),
    );
    let s = r.width() / 24.0;
    let at = |x: f32, y: f32| Pos2::new(r.left() + x * s, r.top() + y * s);
    let st = Stroke::new((1.8 * s).max(1.2), color);
    let line = |a: (f32, f32), b: (f32, f32)| {
        p.line_segment([at(a.0, a.1), at(b.0, b.1)], st);
    };
    let box_at = |x1, y1, x2, y2, radius| {
        p.rect_stroke(
            Rect::from_min_max(at(x1, y1), at(x2, y2)),
            radius,
            st,
            StrokeKind::Inside,
        );
    };
    match kind {
        "grid" | "logo" => {
            for y in [2., 13.] {
                for x in [2., 13.] {
                    box_at(x, y, x + 9., y + 9., 2.);
                }
            }
        }
        "image" | "image-compress" | "image-convert" | "image-resize" | "image-watermark" => {
            box_at(2., 3., 22., 21., 3.);
            p.circle_stroke(at(16.5, 8.), 2.0 * s, st);
            line((3., 18.), (8., 12.));
            line((8., 12.), (12., 16.));
            line((12., 16.), (15., 13.));
            line((15., 13.), (21., 19.));
        }
        "folder" | "folder-size" => {
            line((2., 8.), (2., 19.));
            line((2., 19.), (21., 19.));
            line((21., 19.), (22., 9.));
            line((22., 9.), (2., 9.));
            line((2., 8.), (2., 5.));
            line((2., 5.), (9., 5.));
            line((9., 5.), (11., 8.));
            line((11., 8.), (20., 8.));
        }
        "developer" | "json-format" | "base64" | "file-hash" => {
            line((8., 6.), (3., 12.));
            line((3., 12.), (8., 18.));
            line((16., 6.), (21., 12.));
            line((21., 12.), (16., 18.));
            line((14., 3.), (10., 21.));
        }
        "favorite" => {
            let mut points = Vec::new();
            for i in 0..10 {
                let a = std::f32::consts::PI * 2.0 * i as f32 / 10.0 - std::f32::consts::FRAC_PI_2;
                let radius = if i % 2 == 0 { 10.0 } else { 4.5 };
                points.push(at(12.0 + radius * a.cos(), 12.0 + radius * a.sin()));
            }
            points.push(points[0]);
            p.add(egui::Shape::line(points, st));
        }
        "utility" | "timestamp" => {
            p.circle_stroke(at(12., 12.), 9. * s, st);
            line((12., 6.), (12., 12.));
            line((12., 12.), (16., 14.));
        }
        "back" => {
            line((14., 5.), (7., 12.));
            line((7., 12.), (14., 19.));
        }
        "duplicate-files" => {
            box_at(7., 7., 20., 21., 2.);
            line((4., 17.), (4., 3.));
            line((4., 3.), (17., 3.));
        }
        "qr-code" => {
            for (x, y) in [(3., 3.), (15., 3.), (3., 15.)] {
                box_at(x, y, x + 6., y + 6., 1.);
            }
            line((15., 15.), (21., 15.));
            line((18., 15.), (18., 21.));
            line((15., 21.), (21., 21.));
        }
        _ => {
            box_at(4., 2., 20., 22., 2.);
            line((8., 8.), (16., 8.));
            line((8., 12.), (16., 12.));
            line((8., 16.), (14., 16.));
        }
    }
}

pub fn icon_button(ui: &mut egui::Ui, kind: &str, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(32.), Sense::click());
    let fill = if response.is_pointer_button_down_on() {
        Color32::from_rgb(220, 230, 242)
    } else if response.hovered() {
        Color32::from_rgb(239, 244, 250)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 8., fill);
    draw(
        ui.painter(),
        rect.shrink(5.),
        kind,
        if selected {
            Color32::from_rgb(0, 102, 204)
        } else {
            Color32::from_rgb(128, 138, 151)
        },
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
