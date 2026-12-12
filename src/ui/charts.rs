use gpui::{
    AnyElement, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Point, Styled, canvas,
    linear_color_stop, linear_gradient, point, px, quad, size,
};

/// Renders a minimalist, GPU-accelerated real-time area chart with explicit height.
pub fn minimalist_area_chart(
    values: Vec<f32>,
    accent: Hsla,
    grid_color: Hsla,
    height: Pixels,
    show_grid: bool,
    stroke_width: f32,
) -> AnyElement {
    build_chart_canvas(values, accent, grid_color, show_grid, stroke_width)
        .w_full()
        .h(height)
        .into_any_element()
}

/// Renders the same GPU-accelerated area chart filling 100% of its flex parent (`size_full()`),
/// preventing any vertical overflow inside resizable cards.
pub fn minimalist_area_chart_fill(
    values: Vec<f32>,
    accent: Hsla,
    grid_color: Hsla,
    show_grid: bool,
    stroke_width: f32,
) -> AnyElement {
    build_chart_canvas(values, accent, grid_color, show_grid, stroke_width)
        .size_full()
        .into_any_element()
}

fn build_chart_canvas(
    values: Vec<f32>,
    accent: Hsla,
    grid_color: Hsla,
    show_grid: bool,
    stroke_width: f32,
) -> gpui::Canvas<()> {
    let series = if values.is_empty() {
        vec![0.0, 0.0]
    } else if values.len() == 1 {
        vec![values[0], values[0]]
    } else {
        values
    };

    canvas(
        |_bounds, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _cx| {
            let w = f32::from(bounds.size.width).max(2.0);
            let h = f32::from(bounds.size.height).max(2.0);
            let pad_top = (h * 0.10).clamp(2.0, 5.0);
            let pad_bottom = (h * 0.08).clamp(2.0, 4.0);
            let usable_h = (h - pad_top - pad_bottom).max(1.0);

            if show_grid {
                for pct in [0.25f32, 0.50, 0.75] {
                    let y = bounds.origin.y + px(pad_top + usable_h * (1.0 - pct));
                    let mut grid_path = PathBuilder::stroke(px(1.0));
                    grid_path.move_to(point(bounds.origin.x, y));
                    grid_path.line_to(point(bounds.origin.x + px(w), y));
                    if let Ok(path) = grid_path.build() {
                        window.paint_path(path, grid_color);
                    }
                }
            }

            let count = series.len();
            let max_slots = 59.0f32;
            let start_x = if count < 60 {
                w * ((60 - count) as f32 / max_slots)
            } else {
                0.0
            };
            let span_w = (w - start_x).max(1.0);

            let pts: Vec<Point<Pixels>> = series
                .iter()
                .enumerate()
                .map(|(i, &val)| {
                    let t = if count > 1 {
                        i as f32 / (count - 1) as f32
                    } else {
                        1.0
                    };
                    let x = bounds.origin.x + px(start_x + t * span_w);
                    let norm = (val / 100.0).clamp(0.0, 1.0);
                    let y = bounds.origin.y + px(pad_top + usable_h * (1.0 - norm));
                    point(x, y)
                })
                .collect();

            if pts.len() < 2 {
                return;
            }

            let mut area_builder = PathBuilder::fill();
            let mut line_builder = PathBuilder::stroke(px(stroke_width));

            area_builder.move_to(pts[0]);
            line_builder.move_to(pts[0]);

            let y_min = f32::from(bounds.origin.y) + pad_top;
            let y_max = f32::from(bounds.origin.y) + h - pad_bottom;
            let n = pts.len();
            for i in 0..(n - 1) {
                let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
                let p1 = pts[i];
                let p2 = pts[i + 1];
                let p3 = if i + 2 < n { pts[i + 2] } else { pts[n - 1] };

                let p0_y = f32::from(p0.y);
                let p1_y = f32::from(p1.y);
                let p2_y = f32::from(p2.y);
                let p3_y = f32::from(p3.y);

                let c1 = point(
                    p1.x + (p2.x - p0.x) / 6.0,
                    px((p1_y + (p2_y - p0_y) / 6.0).clamp(y_min, y_max)),
                );
                let c2 = point(
                    p2.x - (p3.x - p1.x) / 6.0,
                    px((p2_y - (p3_y - p1_y) / 6.0).clamp(y_min, y_max)),
                );

                area_builder.cubic_bezier_to(p2, c1, c2);
                line_builder.cubic_bezier_to(p2, c1, c2);
            }

            let bottom_y = bounds.origin.y + px(h - pad_bottom);
            area_builder.line_to(point(pts[n - 1].x, bottom_y));
            area_builder.line_to(point(pts[0].x, bottom_y));
            area_builder.close();

            if let Ok(area_path) = area_builder.build() {
                let fill = linear_gradient(
                    180.0,
                    linear_color_stop(accent.opacity(0.35), 0.0),
                    linear_color_stop(accent.opacity(0.02), 1.0),
                );
                window.paint_path(area_path, fill);
            }

            if let Ok(line_path) = line_builder.build() {
                window.paint_path(line_path, accent);
            }

            if let Some(&last) = pts.last() {
                let dot_r = px(2.5);
                window.paint_quad(quad(
                    Bounds::new(
                        point(last.x - dot_r, last.y - dot_r),
                        size(dot_r * 2.0, dot_r * 2.0),
                    ),
                    px(99.0),
                    accent,
                    px(0.0),
                    gpui::transparent_black(),
                    Default::default(),
                ));
            }
        },
    )
}
