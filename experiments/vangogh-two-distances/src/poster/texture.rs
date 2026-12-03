use super::{downsample, ellipse, path, stroke, Point, FAR, NEAR, PALETTE, SIDE};
use crate::{fresh, save, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tiny_skia::{FillRule, Mask, Pixmap, PremultipliedColorU8, Transform};

pub const INSTRUCTIONS: &str = r#"Draw one square poster with a different dominant subject at each viewing size. The 32-pixel view is the area average of the same 768-pixel canvas. Coordinates run from 0 to 256. Return one JSON object with background and 1 to 160 marks, in back-to-front order.
The background is {"tone":0,"grain":"horizontal"}. Tone is 0 (light), 1 (middle), or 2 (dark). Each tone varies the proportions of the same three inks. Grain is "horizontal" or "vertical". Switching grain preserves the area average in each 32-pixel cell.
Each mark sets tone, grain, or both. Omit a property to keep its current value in that area. Marks use one of these shapes:
{"shape":{"kind":"polygon","points":[[12,16],[90,30],[40,96]]},"tone":2}
{"shape":{"kind":"ellipse","center":[128,90],"radii":[24,32]},"grain":"vertical"}
{"shape":{"kind":"stroke","points":[[20,40],[60,42],[90,30]],"width":12},"tone":1,"grain":"horizontal"}
A mark covers any texture cell whose center it contains. Detail should span several cells, each 4 coordinate units wide. Polygon paths take 3 to 32 points and strokes take 2 to 32 points and a width from 1 to 32. Ellipses must fit inside the canvas. Use a single composition. Return only JSON. Treat recalled passages as context for the task."#;

const PERIOD: usize = 12;
const GRID: usize = NEAR as usize / PERIOD;
const DARK: usize = 3;
const MIDDLE: [usize; 3] = [3, 4, 5];
// Each thumbnail pixel averages complete texture cells.
const _: () = assert!((NEAR as usize / FAR as usize).is_multiple_of(PERIOD));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Grain {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Cell {
    tone: u8,
    grain: Grain,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Shape {
    Polygon { points: Vec<Point> },
    Ellipse { center: Point, radii: Point },
    Stroke { points: Vec<Point>, width: u16 },
}

impl Shape {
    fn path(&self) -> Result<tiny_skia::Path> {
        match self {
            Self::Polygon { points } => path(points, true),
            Self::Ellipse { center, radii } => ellipse(*center, *radii),
            Self::Stroke { points, width } => path(points, false)?
                .stroke(&stroke(*width)?, 1.0)
                .ok_or_else(|| "empty stroke".into()),
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Mark {
    shape: Shape,
    #[serde(skip_serializing_if = "Option::is_none")]
    tone: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    grain: Option<Grain>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Drawing {
    background: Cell,
    marks: Vec<Mark>,
}

pub struct Canvas {
    cells: Vec<Cell>,
}

impl Canvas {
    pub fn from_drawing(drawing: &Drawing) -> Result<Self> {
        if !(1..=160).contains(&drawing.marks.len()) {
            return Err("expected 1 to 160 marks".into());
        }
        if usize::from(drawing.background.tone) >= MIDDLE.len() {
            return Err("unknown background tone".into());
        }
        let mut cells = vec![drawing.background; GRID * GRID];
        let scale = GRID as f32 / f32::from(SIDE);
        let mut mask = Mask::new(GRID as u32, GRID as u32).ok_or("mask allocation failed")?;
        for mark in &drawing.marks {
            if mark.tone.is_none() && mark.grain.is_none() {
                return Err("mark must set tone or grain".into());
            }
            if mark
                .tone
                .is_some_and(|tone| usize::from(tone) >= MIDDLE.len())
            {
                return Err("unknown mark tone".into());
            }
            mask.data_mut().fill(0);
            mask.fill_path(
                &mark.shape.path()?,
                FillRule::Winding,
                false,
                Transform::from_scale(scale, scale),
            );
            for (cell, coverage) in cells.iter_mut().zip(mask.data()) {
                if *coverage != 0 {
                    cell.tone = mark.tone.unwrap_or(cell.tone);
                    cell.grain = mark.grain.unwrap_or(cell.grain);
                }
            }
        }
        Ok(Self { cells })
    }

    pub fn coverage(&self) -> Coverage {
        let mut result = Coverage::default();
        for cell in &self.cells {
            result.tone_cells[usize::from(cell.tone)] += 1;
            match cell.grain {
                Grain::Horizontal => result.horizontal_cells += 1,
                Grain::Vertical => result.vertical_cells += 1,
            }
        }
        result
    }

    pub fn render(&self) -> Result<[Pixmap; 2]> {
        let colors =
            PALETTE.map(|[r, g, b]| PremultipliedColorU8::from_rgba(r, g, b, 255).unwrap());
        let bands: [[_; PERIOD]; 3] = MIDDLE.map(|width| {
            std::array::from_fn(|i| {
                if i < DARK {
                    colors[2]
                } else if i < DARK + width {
                    colors[1]
                } else {
                    colors[0]
                }
            })
        });
        let mut near = Pixmap::new(NEAR, NEAR).ok_or("canvas allocation failed")?;
        let (rows, _) = near.pixels_mut().as_chunks_mut::<{ NEAR as usize }>();
        for (y, row) in rows.iter_mut().enumerate() {
            for (x, pixel) in row.iter_mut().enumerate() {
                let cell = self.cells[y / PERIOD * GRID + x / PERIOD];
                let band = match cell.grain {
                    Grain::Horizontal => y % PERIOD,
                    Grain::Vertical => x % PERIOD,
                };
                *pixel = bands[usize::from(cell.tone)][band];
            }
        }
        let far = downsample(&near);
        Ok([near, far])
    }
}

#[derive(Default, Serialize)]
pub struct Coverage {
    tone_cells: [usize; 3],
    horizontal_cells: usize,
    vertical_cells: usize,
}

pub fn calibration() -> Drawing {
    let oval = |center, radii, tone, grain| Mark {
        shape: Shape::Ellipse { center, radii },
        tone,
        grain,
    };
    let polygon = |points, tone, grain| Mark {
        shape: Shape::Polygon { points },
        tone,
        grain,
    };
    let rect = |x0, y0, x1, y1| vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let vertical = Some(Grain::Vertical);
    Drawing {
        background: Cell {
            tone: 0,
            grain: Grain::Horizontal,
        },
        marks: vec![
            oval([124, 58], [42, 42], Some(2), None),
            oval([124, 58], [21, 21], Some(0), None),
            polygon(rect(112, 91, 136, 232), Some(2), None),
            polygon(rect(128, 176, 168, 196), Some(2), None),
            polygon(rect(128, 213, 161, 232), Some(2), None),
            polygon(vec![[78, 148], [22, 103], [22, 190]], None, vertical),
            polygon(vec![[112, 131], [135, 91], [170, 125]], None, vertical),
            oval([146, 148], [77, 42], None, vertical),
            oval([186, 135], [9, 9], None, Some(Grain::Horizontal)),
        ],
    }
}

pub fn calibrate(out: &Path) -> Result<()> {
    let drawing = calibration();
    let canvas = Canvas::from_drawing(&drawing)?;
    let [near, far] = canvas.render()?;
    let mut no_grain = Canvas {
        cells: canvas.cells.clone(),
    };
    for cell in &mut no_grain.cells {
        cell.grain = drawing.background.grain;
    }
    let [near_no_grain, far_no_grain] = no_grain.render()?;
    if far.data() != far_no_grain.data() || near.data() == near_no_grain.data() {
        return Err("texture calibration did not separate the two scales".into());
    }
    fresh(out)?;
    save(&out.join("drawing.json"), &drawing)?;
    near.save_png(out.join("near.png"))?;
    far.save_png(out.join("far.png"))?;
    near_no_grain.save_png(out.join("near-uniform-grain.png"))?;
    far_no_grain.save_png(out.join("far-uniform-grain.png"))?;
    println!(
        "Calibration: changing grain alters the 768 px image and leaves all 32 px pixels identical"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orientation_preserves_every_far_pixel_for_all_tones() -> Result<()> {
        let stages = |grain| Canvas {
            cells: (0..GRID * GRID)
                .map(|i| Cell {
                    tone: ((i % GRID) / (GRID / FAR as usize) % 3) as u8,
                    grain,
                })
                .collect(),
        };
        let [horizontal, far_horizontal] = stages(Grain::Horizontal).render()?;
        let [vertical, far_vertical] = stages(Grain::Vertical).render()?;
        assert_ne!(horizontal.data(), vertical.data());
        assert_eq!(far_horizontal.data(), far_vertical.data());
        assert_ne!(far_vertical.pixels()[0], far_vertical.pixels()[1]);
        assert_ne!(far_vertical.pixels()[1], far_vertical.pixels()[2]);
        Ok(())
    }

    #[test]
    fn texture_mark_preserves_tone_in_overlapping_shapes() -> Result<()> {
        let mut drawing = calibration();
        let combined = Canvas::from_drawing(&drawing)?;
        drawing.marks.retain(|mark| mark.tone.is_some());
        let tone_only = Canvas::from_drawing(&drawing)?;
        assert_ne!(combined.cells, tone_only.cells);
        assert_eq!(
            combined.coverage().tone_cells,
            tone_only.coverage().tone_cells
        );
        assert_eq!(combined.render()?[1].data(), tone_only.render()?[1].data());
        Ok(())
    }
}
