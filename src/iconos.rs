//! Íconos monocromos dibujados con trazos: se ven igual en Linux, Windows y macOS, sin depender
//! de que la fuente de emoji del sistema sea de color o no.

use eframe::egui::{self, Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icono {
    /// Micrófono con renglones: dictar.
    Dictado,
    /// Micrófono solo: grabar y transcribir.
    Microfono,
    /// Ondas a los lados de un punto: siempre escuchando.
    Escucha,
    /// Sobre: correo.
    Sobre,
    /// Hoja con renglones y esquina doblada: documento.
    Documento,
    /// Lupa sobre renglones: OCR.
    Lupa,
    /// Disco apilado: unidad de documentos.
    Unidad,
    /// Barras escalonadas: Gantt.
    Gantt,
}

fn arco(c: Pos2, r: f32, desde: f32, hasta: f32) -> Vec<Pos2> {
    (0..=16).map(|i| desde + (hasta - desde) * i as f32 / 16.0).map(|a| pos2(c.x + r * a.cos(), c.y + r * a.sin())).collect()
}

/// Micrófono centrado en `c` (unos 14 × 20 px a escala 1).
fn microfono(p: &Painter, c: Pos2, k: f32, color: Color32) {
    let t = Stroke::new(2.0 * k.max(0.8), color);
    let m = pos2(c.x, c.y - 3.0 * k);
    p.rect_filled(Rect::from_center_size(m, vec2(7.0 * k, 13.0 * k)), 3.5 * k, color);
    p.add(Shape::line(arco(pos2(m.x, m.y + 1.5 * k), 6.5 * k, 0.0, std::f32::consts::PI), t));
    p.line_segment([pos2(m.x, m.y + 8.0 * k), pos2(m.x, m.y + 11.5 * k)], t);
    p.line_segment([pos2(m.x - 3.5 * k, m.y + 11.5 * k), pos2(m.x + 3.5 * k, m.y + 11.5 * k)], t);
}

/// Dibuja el ícono centrado en `rect`, a la escala de su lado más corto (24 px = escala 1).
pub fn pintar(p: &Painter, rect: Rect, icono: Icono, color: Color32) {
    let k = rect.width().min(rect.height()) / 24.0;
    let c = rect.center();
    let t = Stroke::new(1.8 * k.max(0.8), color);
    let r = |x: f32, y: f32| pos2(c.x + x * k, c.y + y * k);
    match icono {
        Icono::Dictado => {
            microfono(p, r(-4.0, 0.0), k, color);
            for (y, largo) in [(-6.0, 8.0), (-1.0, 8.0), (4.0, 5.0)] {
                p.line_segment([r(4.0, y), r(4.0 + largo, y)], t);
            }
        }
        Icono::Microfono => microfono(p, c, k, color),
        Icono::Escucha => {
            p.circle_filled(c, 2.5 * k, color);
            for (radio, abre) in [(6.0, 0.75), (10.5, 0.7)] {
                p.add(Shape::line(arco(c, radio * k, -abre, abre), t));
                p.add(Shape::line(arco(c, radio * k, std::f32::consts::PI - abre, std::f32::consts::PI + abre), t));
            }
        }
        Icono::Sobre => {
            let caja = Rect::from_center_size(c, vec2(18.0 * k, 13.0 * k));
            p.rect_stroke(caja, 2.0 * k, t, egui::StrokeKind::Middle);
            p.add(Shape::line(vec![caja.left_top() + vec2(1.0, 1.0) * k, r(0.0, 1.5), caja.right_top() + vec2(-1.0, 1.0) * k], t));
        }
        Icono::Documento => {
            let pliegue = 5.0;
            p.add(Shape::closed_line(
                vec![r(-7.0, -9.5), r(7.0 - pliegue, -9.5), r(7.0, -9.5 + pliegue), r(7.0, 9.5), r(-7.0, 9.5)],
                t,
            ));
            p.add(Shape::line(vec![r(7.0 - pliegue, -9.5), r(7.0 - pliegue, -9.5 + pliegue), r(7.0, -9.5 + pliegue)], t));
            for (y, largo) in [(-2.0, 9.0), (2.0, 9.0), (6.0, 6.0)] {
                p.line_segment([r(-4.0, y), r(-4.0 + largo, y)], t);
            }
        }
        Icono::Lupa => {
            for (y, largo) in [(-7.0, 14.0), (-3.0, 8.0), (1.0, 6.0)] {
                p.line_segment([r(-9.0, y), r(-9.0 + largo, y)], t);
            }
            let centro = r(3.0, 2.0);
            p.circle_stroke(centro, 5.0 * k, t);
            p.line_segment([r(6.6, 5.6), r(10.0, 9.0)], Stroke::new(2.6 * k.max(0.8), color));
        }
        Icono::Unidad => {
            for y in [-6.0, 0.0, 6.0] {
                p.rect_stroke(Rect::from_center_size(r(0.0, y), vec2(18.0 * k, 5.0 * k)), 1.5 * k, t, egui::StrokeKind::Middle);
                p.circle_filled(r(5.5, y), 1.1 * k, color);
            }
        }
        Icono::Gantt => {
            p.line_segment([r(-9.0, -9.0), r(-9.0, 9.0)], t);
            for (x, y, largo) in [(-6.0, -5.5, 8.0), (-2.0, 0.0, 9.0), (3.0, 5.5, 6.0)] {
                p.rect_filled(Rect::from_min_size(r(x, y - 1.75), vec2(largo * k, 3.5 * k)), 1.0 * k, color);
            }
        }
    }
}

/// Un ícono suelto del tamaño dado, en el color del texto tenue.
pub fn suelto(ui: &mut egui::Ui, icono: Icono, lado: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(lado, lado), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        pintar(ui.painter(), rect, icono, ui.visuals().weak_text_color());
    }
    resp
}
