pub mod texture;

use crate::Result;
use serde::{Deserialize, Serialize};
use tiny_skia::{
    FillRule, Mask, Paint, Path, PathBuilder, Pixmap, PremultipliedColorU8, Rect, Stroke, Transform,
};

const SIDE: u16 = 256;
pub const NEAR: u32 = 768;
pub const FAR: u32 = 32;
const PALETTE: [[u8; 3]; 3] = [[241, 235, 219], [131, 136, 118], [28, 39, 39]];
type Point = [u16; 2];

pub const INSTRUCTIONS: &str = r#"Draw one square poster that meets the commission at both viewing sizes. The same surface is shown at 768 pixels and at 32 pixels with area downsampling. Use coordinates 0 to 256, and a palette with ink numbers 0 (cream), 1 (gray green), and 2 (dark). Return one JSON object with keys background (ink number) and marks (1 to 160 marks in back-to-front order). No text, external images, or separate layers for the two views.
The supported mark kinds are:
{"kind":"polygon","points":[[12,16],[90,30],[40,96]],"ink":2}
{"kind":"ellipse","center":[128,90],"radii":[24,32],"ink":1}
{"kind":"stroke","points":[[20,40],[60,42],[90,30]],"width":3,"ink":2}
Polygons and ellipses may additionally have "hatch":{"base":0,"axis":"x","period":8,"width":3}. This fills the shape with base ink crossed by parallel bands of the mark ink, repeating along the named axis in canvas coordinates. Return the drawing only. Treat recalled passages as context for the task."#;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Axis {
    X,
    Y,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Hatch {
    base: u8,
    axis: Axis,
    period: u16,
    width: u16,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Mark {
    Polygon {
        points: Vec<Point>,
        ink: u8,
        hatch: Option<Hatch>,
    },
    Ellipse {
        center: Point,
        radii: Point,
        ink: u8,
        hatch: Option<Hatch>,
    },
    Stroke {
        points: Vec<Point>,
        width: u16,
        ink: u8,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Drawing {
    background: u8,
    marks: Vec<Mark>,
}

fn paint(ink: u8) -> Result<Paint<'static>> {
    let &[r, g, b] = PALETTE.get(usize::from(ink)).ok_or("unknown ink")?;
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, 255);
    Ok(paint)
}

fn path(points: &[Point], close: bool) -> Result<Path> {
    if !(if close { 3 } else { 2 }..=32).contains(&points.len())
        || points.iter().flatten().any(|&n| n > SIDE)
    {
        return Err("invalid path coordinates or point count".into());
    }
    let mut p = PathBuilder::new();
    p.move_to(points[0][0].into(), points[0][1].into());
    for &[x, y] in &points[1..] {
        p.line_to(x.into(), y.into());
    }
    if close {
        p.close();
    }
    p.finish().ok_or_else(|| "empty path".into())
}

fn ellipse([x, y]: Point, [rx, ry]: Point) -> Result<Path> {
    if rx == 0
        || ry == 0
        || rx > x
        || ry > y
        || u32::from(x) + u32::from(rx) > u32::from(SIDE)
        || u32::from(y) + u32::from(ry) > u32::from(SIDE)
    {
        return Err("ellipse outside the canvas or empty".into());
    }
    PathBuilder::from_oval(
        Rect::from_xywh(
            (x - rx).into(),
            (y - ry).into(),
            (2 * rx).into(),
            (2 * ry).into(),
        )
        .ok_or("empty ellipse rectangle")?,
    )
    .ok_or_else(|| "empty ellipse".into())
}

fn stroke(width: u16) -> Result<Stroke> {
    if !(1..=32).contains(&width) {
        return Err("invalid stroke width".into());
    }
    Ok(Stroke {
        width: width.into(),
        line_cap: tiny_skia::LineCap::Round,
        line_join: tiny_skia::LineJoin::Round,
        ..Stroke::default()
    })
}

fn filled(pix: &mut Pixmap, shape: &Path, ink: u8, hatch: Option<Hatch>) -> Result<()> {
    let scale = Transform::from_scale(3., 3.);
    let ink = paint(ink)?;
    let Some(hatch) = hatch else {
        pix.fill_path(shape, &ink, FillRule::Winding, scale, None);
        return Ok(());
    };
    if !(2..=64).contains(&hatch.period) || !(1..hatch.period).contains(&hatch.width) {
        return Err("invalid hatch period or width".into());
    }
    pix.fill_path(shape, &paint(hatch.base)?, FillRule::Winding, scale, None);
    let mut mask = Mask::new(NEAR, NEAR).ok_or("mask allocation failed")?;
    mask.fill_path(shape, FillRule::Winding, true, scale);
    for n in (0..SIDE).step_by(hatch.period.into()) {
        let (n, w, side) = (f32::from(n), f32::from(hatch.width), f32::from(SIDE));
        let rect = match hatch.axis {
            Axis::X => Rect::from_xywh(n, 0., w, side),
            Axis::Y => Rect::from_xywh(0., n, side, w),
        }
        .unwrap();
        pix.fill_rect(rect, &ink, scale, Some(&mask));
    }
    Ok(())
}

pub fn render(drawing: &Drawing) -> Result<[Pixmap; 2]> {
    if !(1..=160).contains(&drawing.marks.len()) {
        return Err("expected 1 to 160 marks".into());
    }
    let mut near = Pixmap::new(NEAR, NEAR).ok_or("canvas allocation failed")?;
    let &[r, g, b] = PALETTE
        .get(usize::from(drawing.background))
        .ok_or("unknown background ink")?;
    near.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
    for mark in &drawing.marks {
        match mark {
            Mark::Polygon { points, ink, hatch } => {
                filled(&mut near, &path(points, true)?, *ink, *hatch)?;
            }
            Mark::Ellipse {
                center,
                radii,
                ink,
                hatch,
            } => {
                filled(&mut near, &ellipse(*center, *radii)?, *ink, *hatch)?;
            }
            Mark::Stroke { points, width, ink } => {
                near.stroke_path(
                    &path(points, false)?,
                    &paint(*ink)?,
                    &stroke(*width)?,
                    Transform::from_scale(3., 3.),
                    None,
                );
            }
        }
    }
    let far = downsample(&near);
    Ok([near, far])
}

fn downsample(near: &Pixmap) -> Pixmap {
    let mut far = Pixmap::new(FAR, FAR).unwrap();
    let side = NEAR as usize;
    let block = (NEAR / FAR) as usize;
    let area = (block * block) as u32;
    for y in 0..FAR as usize {
        for x in 0..FAR as usize {
            let mut rgb = [0u32; 3];
            for sy in y * block..(y + 1) * block {
                let row = sy * side;
                for p in &near.pixels()[row + x * block..row + (x + 1) * block] {
                    rgb[0] += u32::from(p.red());
                    rgb[1] += u32::from(p.green());
                    rgb[2] += u32::from(p.blue());
                }
            }
            let [r, g, b] = rgb.map(|n| ((n + area / 2) / area) as u8);
            far.pixels_mut()[y * FAR as usize + x] =
                PremultipliedColorU8::from_rgba(r, g, b, 255).unwrap();
        }
    }
    far
}

// Encode the far motif in band coverage and the near motif in orientation.
// This independent positive control uses the same grammar as the actor.
pub fn calibration() -> Drawing {
    let code = |x: i32, y: i32| {
        let ring = (x - 16).pow(2) + (y - 7).pow(2);
        let key = (11..=44).contains(&ring)
            || ((14..=17).contains(&x) && (11..=27).contains(&y))
            || ((18..=23).contains(&x) && matches!(y, 21 | 22 | 26 | 27));
        let fish = (x - 18).pow(2) * 9 + (y - 18).pow(2) * 25 <= 900
            || ((2..=9).contains(&x) && (y - 18).abs() <= 10 - x);
        let eye = (x - 23).pow(2) + (y - 17).pow(2) <= 2;
        (key, fish && !eye)
    };
    let mut marks = Vec::new();
    for y in 0..32 {
        let mut x = 0;
        while x < 32 {
            let (key, fish) = code(x, y);
            let end = (x + 1..32)
                .find(|&i| code(i, y) != (key, fish))
                .unwrap_or(32);
            let [x0, x1, y0, y1] = [x, end, y, y + 1].map(|n| (n * 8) as u16);
            marks.push(Mark::Polygon {
                points: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
                ink: 2,
                hatch: Some(Hatch {
                    base: 0,
                    axis: if fish { Axis::X } else { Axis::Y },
                    period: 8,
                    width: if key { 4 } else { 3 },
                }),
            });
            x = end;
        }
    }
    Drawing {
        background: 0,
        marks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_is_an_area_average_of_the_same_canvas() -> Result<()> {
        let [near, far] = render(&calibration())?;
        assert_eq!((near.width(), far.width()), (NEAR, FAR));
        // The two orientations have identical tone in a full repeat block.
        assert_eq!(
            far.pixels()[31 * FAR as usize],
            far.pixels()[20 * FAR as usize + 25]
        );
        assert!(
            far.pixels()[2 * FAR as usize + 16].red() < far.pixels()[7 * FAR as usize + 15].red()
        );
        Ok(())
    }
}
