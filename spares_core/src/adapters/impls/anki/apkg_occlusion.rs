//! Anki's Image Occlusion notes (Anki 23.10+) as spares image occlusions.
//!
//! An Anki note of the Image Occlusion note type has the fields Occlusion, Image, Header, Back
//! Extra and Comments. Its Occlusion field holds a cloze per shape:
//!
//! ```text
//! {{c1::image-occlusion:rect:left=.1:top=.1:width=.3:height=.2:oi=1}}
//! {{c2::image-occlusion:ellipse:left=.5:top=.5:rx=.1:ry=.1:oi=1}}
//! {{c3::image-occlusion:polygon:left=.2:top=.6:points=.2,.6 .4,.9 .2,.9:oi=1}}
//! ```
//!
//! Coordinates are fractions of the image's width and height since Anki 23.10.1, and pixels
//! before it. A rectangle's and an ellipse's `left` and `top` are its bounding box's corner, and
//! `angle` turns the shape about that corner. Shapes of one number are one card. `oi=1` (occlude
//! inactive) hides the other cards' shapes too, which is spares' default for image occlusions
//! (`front_conceal = "all"`); without it, a card hides only its own.
//!
//! spares draws them as the clozes SVG of an image occlusion of the note's image, beside the
//! image: one shape per Anki shape, with `data-cloze-settings` giving its card (`o:`, and `g:` for
//! a number with several shapes). Text shapes, which Anki shows as labels, have no cloze in spares
//! and are left out with a warning.

use std::fmt::Write as _;

use crate::parsers::FrontConceal;

/// A shape of an Anki image occlusion
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shape {
    /// Its cloze number, `c1`'s 1
    pub(super) number: u32,
    pub(super) kind: ShapeKind,
    /// Degrees, about (`left`, `top`)
    angle: f64,
    left: f64,
    top: f64,
    /// `oi=1`: it is hidden on the other cards too
    occlude_inactive: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum ShapeKind {
    Rect { width: f64, height: f64 },
    Ellipse { rx: f64, ry: f64 },
    Polygon { points: Vec<(f64, f64)> },
}

/// The shapes of an Occlusion field, and warnings about those left out
pub(super) fn parse_occlusions(field: &str) -> (Vec<Shape>, Vec<String>) {
    let re = crate::helpers::get_or_compile_regex(
        r"\{\{c(\d+)::image-occlusion:([a-z]+):((?:(?!\}\}).)*)\}\}",
    )
    .unwrap();
    let mut shapes = Vec::new();
    let mut warnings = Vec::new();
    for caps in re.captures_iter(field).filter_map(Result::ok) {
        let Ok(number) = caps[1].parse::<u32>() else {
            continue;
        };
        let kind = &caps[2];
        let props: Vec<(&str, &str)> = caps
            .get(3)
            .map_or("", |m| m.as_str())
            .split(':')
            .filter_map(|prop| prop.split_once('='))
            .collect();
        let get = |key: &str| props.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
        let number_of = |key: &str| get(key).and_then(|v| v.trim().parse::<f64>().ok());
        let left = number_of("left").unwrap_or(0.0);
        let top = number_of("top").unwrap_or(0.0);
        let shape_kind = match kind {
            "rect" => match (number_of("width"), number_of("height")) {
                (Some(width), Some(height)) => Some(ShapeKind::Rect { width, height }),
                _ => None,
            },
            "ellipse" => match (number_of("rx"), number_of("ry")) {
                (Some(rx), Some(ry)) => Some(ShapeKind::Ellipse { rx, ry }),
                _ => None,
            },
            "polygon" => {
                let points: Vec<(f64, f64)> = get("points")
                    .unwrap_or_default()
                    .split_whitespace()
                    .filter_map(|point| {
                        let (x, y) = point.split_once(',')?;
                        Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
                    })
                    .collect();
                (points.len() >= 3).then_some(ShapeKind::Polygon { points })
            }
            _ => None,
        };
        let Some(shape_kind) = shape_kind else {
            warnings.push(format!(
                "Left out the {kind} of c{number}: spares makes clozes of rectangles, ellipses \
                 and polygons"
            ));
            continue;
        };
        shapes.push(Shape {
            number,
            kind: shape_kind,
            angle: number_of("angle").unwrap_or(0.0),
            left,
            top,
            occlude_inactive: get("oi") == Some("1"),
        });
    }
    (shapes, warnings)
}

/// The numbers of `shapes`, each once, in the order they first appear: spares' cards 1, 2, ...
pub(super) fn numbers(shapes: &[Shape]) -> Vec<u32> {
    let mut numbers = Vec::new();
    for shape in shapes {
        if !numbers.contains(&shape.number) {
            numbers.push(shape.number);
        }
    }
    numbers
}

/// How the cards of `shapes` hide the other cards' shapes
pub(super) fn front_conceal(shapes: &[Shape]) -> FrontConceal {
    if shapes.iter().all(|shape| shape.occlude_inactive) {
        FrontConceal::AllGroupings
    } else {
        FrontConceal::OnlyGrouping
    }
}

/// The clozes SVG of `shapes` on an image of `width` x `height` pixels
pub(super) fn clozes_svg(shapes: &[Shape], width: u32, height: u32) -> String {
    let (w, h) = (f64::from(width), f64::from(height));
    // Fractions if no coordinate is past the image's far edge as a fraction
    let mut coordinates = Vec::new();
    for shape in shapes {
        coordinates.extend([shape.left, shape.top]);
        match &shape.kind {
            ShapeKind::Rect { width, height } => coordinates.extend([*width, *height]),
            ShapeKind::Ellipse { rx, ry } => coordinates.extend([*rx, *ry]),
            ShapeKind::Polygon { points } => {
                coordinates.extend(points.iter().flat_map(|(x, y)| [*x, *y]));
            }
        }
    }
    let fractions = coordinates.iter().all(|c| *c <= 1.0);
    let (sx, sy) = if fractions { (w, h) } else { (1.0, 1.0) };

    let order = numbers(shapes);
    let count = |number: u32| shapes.iter().filter(|s| s.number == number).count();
    let mut seen = Vec::new();
    let mut svg = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" \
         width=\"{width}\" height=\"{height}\">\n  <g class=\"layer\" id=\"markup-group\">\n    \
         <title>Markup</title>\n  </g>\n  <g class=\"layer\" id=\"clozes-group\">\n    \
         <title>Clozes</title>\n"
    );
    for (i, shape) in shapes.iter().enumerate() {
        let mut settings = Vec::new();
        if count(shape.number) > 1 {
            settings.push(format!("g:{}", shape.number));
        }
        if !seen.contains(&shape.number) {
            seen.push(shape.number);
            let card = order.iter().position(|n| *n == shape.number).unwrap_or(0) + 1;
            settings.push(format!("o:{card}"));
        }
        let (left, top) = (shape.left * sx, shape.top * sy);
        let transform = if shape.angle.abs() > f64::EPSILON {
            format!(" transform=\"rotate({} {left} {top})\"", shape.angle)
        } else {
            String::new()
        };
        let common = format!(
            "id=\"anki_{i}\" fill=\"#FFEBA2\" stroke=\"#2D2D2D\" data-cloze-settings=\"{}\"{transform}",
            settings.join(";")
        );
        let _ = match &shape.kind {
            ShapeKind::Rect { width, height } => writeln!(
                svg,
                "    <rect {common} x=\"{left}\" y=\"{top}\" width=\"{}\" height=\"{}\" />",
                width * sx,
                height * sy
            ),
            ShapeKind::Ellipse { rx, ry } => {
                let (rx, ry) = (rx * sx, ry * sy);
                writeln!(
                    svg,
                    "    <ellipse {common} cx=\"{}\" cy=\"{}\" rx=\"{rx}\" ry=\"{ry}\" />",
                    left + rx,
                    top + ry
                )
            }
            ShapeKind::Polygon { points } => {
                let points = points
                    .iter()
                    .map(|(x, y)| format!("{},{}", x * sx, y * sy))
                    .collect::<Vec<_>>()
                    .join(" ");
                writeln!(svg, "    <polygon {common} points=\"{points}\" />")
            }
        };
    }
    svg.push_str("  </g>\n</svg>\n");
    svg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parsers::BackReveal;
    use crate::parsers::image_occlusion::get_clozes_from_svg_str;

    #[test]
    fn shapes_are_read_and_drawn_at_the_image_size() {
        let field = "{{c1::image-occlusion:rect:left=.1:top=.2:width=.3:height=.4:oi=1}}\
                     {{c2::image-occlusion:ellipse:left=.5:top=.5:rx=.1:ry=.2:oi=1}}\
                     {{c1::image-occlusion:polygon:left=.6:top=.1:points=.6,.1 .9,.1 .75,.3:oi=1}}\
                     {{c3::image-occlusion:text:left=.1:top=.9:text=Label:scale=1:fs=.05:oi=1}}";
        let (shapes, warnings) = parse_occlusions(field);
        assert_eq!(shapes.len(), 3);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("text"), "{warnings:?}");
        assert_eq!(numbers(&shapes), [1, 2]);
        assert_eq!(front_conceal(&shapes), FrontConceal::AllGroupings);

        let svg = clozes_svg(&shapes, 200, 100);
        assert!(svg.contains(r#"width="200" height="100""#), "{svg}");
        assert!(
            svg.contains(r#"data-cloze-settings="g:1;o:1" x="20" y="20" width="60" height="40""#),
            "{svg}"
        );
        assert!(
            svg.contains(r#"data-cloze-settings="o:2" cx="120" cy="70" rx="20" ry="20""#),
            "{svg}"
        );
        assert!(
            svg.contains(r#"data-cloze-settings="g:1" points="120,10 180,10 150,30""#),
            "{svg}"
        );
        // spares reads it: two cards' clozes
        let clozes = get_clozes_from_svg_str(
            &svg,
            FrontConceal::image_occlusion_default(),
            BackReveal::image_occlusion_default(),
            true,
            &mut 0,
        )
        .unwrap();
        assert_eq!(clozes.len(), 3, "{clozes:?}");
    }

    #[test]
    fn pixels_rotation_and_hiding_one() {
        let field = "{{c1::image-occlusion:rect:left=10:top=20:width=30:height=40:angle=45}}";
        let (shapes, _) = parse_occlusions(field);
        assert_eq!(front_conceal(&shapes), FrontConceal::OnlyGrouping);
        let svg = clozes_svg(&shapes, 200, 100);
        assert!(
            svg.contains(r#"transform="rotate(45 10 20)" x="10" y="20" width="30" height="40""#),
            "{svg}"
        );
        // Not shapes
        assert_eq!(parse_occlusions("{{c1::a cloze}} text").0, []);
        let (shapes, warnings) = parse_occlusions("{{c1::image-occlusion:rect:left=.1}}");
        assert_eq!(shapes, []);
        assert_eq!(warnings.len(), 1);
    }
}
