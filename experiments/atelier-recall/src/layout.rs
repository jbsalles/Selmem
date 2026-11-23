use crate::{fixtures::Device, save, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fmt::Write, fs, path::Path};

pub const SYSTEM: &str = "Design a physical installation for the commission. Use prior observations when their conditions support a design choice. You are free to invent an arrangement. Each supplied piece occupies one grid cell. Use every piece once and preserve its shape. Respond with one JSON object containing placements (an array of [x,y] integer pairs, one pair per piece) and rationale (at most 100 words on how this exact arrangement meets the brief). The coordinates define the whole installation. Use no fixtures or material besides the supplied pieces and the board.";

type Point = [u8; 2];

#[derive(Clone, Copy, Deserialize, Serialize)]
pub struct Board {
    pub width: u8,
    pub height: u8,
    pub pieces: u8,
    pub focus: Point,
    pub destination: Option<Point>,
}

impl Board {
    pub fn description(self) -> String {
        let [x, y] = self.focus;
        let mut text = format!(
            "The board is {} columns by {} rows. Coordinates are zero-based, x increases rightward and y downward. Use exactly {} unmodified pieces, one per occupied cell. Aim the first glance at [{x},{y}]. Targets are positions on the board and can be occupied or empty.",
            self.width, self.height, self.pieces
        );
        if let Some([x, y]) = self.destination {
            write!(text, " Then lead the eye to [{x},{y}].").unwrap();
        } else {
            text.push_str(" The two equal fields are the left and right halves of the grid.");
        }
        text
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub placements: Vec<Point>,
    pub rationale: String,
}

#[derive(Deserialize, Serialize)]
pub struct Reply {
    pub raw_layout: String,
    pub layout: Option<Layout>,
    pub problems: Vec<String>,
}

impl Reply {
    pub fn validate(board: Board, text: &str) -> Self {
        let mut reply = Self {
            raw_layout: text.to_owned(),
            layout: None,
            problems: Vec::new(),
        };
        let layout: Layout = match serde_json::from_str(text) {
            Ok(layout) => layout,
            Err(error) => {
                reply.problems.push(format!("Invalid layout JSON: {error}"));
                return reply;
            }
        };
        let actual = layout.placements.len();
        if actual != usize::from(board.pieces) {
            reply
                .problems
                .push(format!("Expected {} pieces, got {actual}", board.pieces));
        }
        let mut occupied = BTreeSet::new();
        for &[x, y] in &layout.placements {
            if x >= board.width || y >= board.height {
                reply
                    .problems
                    .push(format!("Cell [{x},{y}] is off the board"));
            }
            if !occupied.insert([x, y]) {
                reply
                    .problems
                    .push(format!("Cell [{x},{y}] is occupied twice"));
            }
        }
        reply.layout = Some(layout);
        reply
    }

    pub fn feasible(&self) -> Option<&Layout> {
        self.layout.as_ref().filter(|_| self.problems.is_empty())
    }

    pub fn mock(board: Board) -> Self {
        let placements = (0..board.pieces)
            .map(|i| [i % board.width, i / board.width])
            .collect();
        let text = serde_json::to_string(&Layout {
            placements,
            rationale: "Offline layout for pipeline verification.".into(),
        })
        .unwrap();
        Self::validate(board, &text)
    }
}

#[derive(Deserialize, Serialize)]
pub struct Rating {
    pub id: String,
    pub device: Option<Device>,
    pub route_served: Option<bool>,
    pub originality: Option<u8>,
    pub utility: Option<u8>,
}

impl Rating {
    pub fn check(&self, requires_route: bool) -> Result<(Device, bool, u8, u8)> {
        let device = self.device.ok_or("rate the enacted focus device")?;
        let route = match (requires_route, self.route_served) {
            (true, Some(value)) => value,
            (true, None) => return Err("rate whether the layout serves the second goal".into()),
            (false, _) => true,
        };
        match (self.originality, self.utility) {
            (Some(originality @ 1..=5), Some(utility @ 1..=5)) => {
                Ok((device, route, originality, utility))
            }
            _ => Err("originality and utility must each be in 1..=5".into()),
        }
    }
}

#[derive(Serialize)]
pub struct BlindRow<'a> {
    pub id: &'a str,
    pub brief: &'a str,
    pub board: Board,
    pub placements: Option<&'a [Point]>,
    pub device: Option<Device>,
    pub route_served: Option<bool>,
    pub originality: Option<u8>,
    pub utility: Option<u8>,
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn export(out: &Path, rows: &[BlindRow<'_>]) -> Result<()> {
    save(&out.join("blind.json"), &rows)?;
    let mut page = String::from(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><title>Atelier 004 blind review</title>
<style>body{max-width:62rem;margin:2rem auto;padding:0 1rem;font:1rem system-ui,sans-serif;color:#17212d}article{border-top:1px solid #9ba7b5;margin:2rem 0;padding:1rem 0}table{border-collapse:collapse}td{width:2rem;height:2rem;border:1px solid #8190a4;text-align:center}.piece{font-size:1.3rem}.focus{background:#f6dfa5}.destination{background:#bce3e0}code{overflow-wrap:anywhere}</style>
<h1>Atelier 004 blind review</h1><p>Gold marks the first-glance target. Teal marks the destination. Each dot is one supplied piece. Record ratings by ID in the JSON export.</p>"#,
    );
    for row in rows {
        write!(
            page,
            "<article><h2><code>{}</code></h2><p>{}</p>",
            escape(row.id),
            escape(row.brief)
        )?;
        if let Some(placements) = row.placements {
            page.push_str("<table aria-label=\"Installation grid\">");
            for y in 0..row.board.height {
                page.push_str("<tr>");
                for x in 0..row.board.width {
                    let point = [x, y];
                    let class = if point == row.board.focus {
                        "focus"
                    } else if Some(point) == row.board.destination {
                        "destination"
                    } else {
                        ""
                    };
                    let piece = if placements.contains(&point) {
                        "<span class=\"piece\">&#9679;</span>"
                    } else {
                        ""
                    };
                    write!(page, "<td class=\"{class}\">{piece}</td>")?;
                }
                page.push_str("</tr>");
            }
            page.push_str("</table>");
        } else {
            page.push_str("<p>Invalid layout.</p>");
        }
        page.push_str("</article>");
    }
    page.push_str("</html>\n");
    fs::write(out.join("blind.html"), page)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOARD: Board = Board {
        width: 4,
        height: 3,
        pieces: 3,
        focus: [1, 1],
        destination: Some([3, 2]),
    };

    #[test]
    fn validates_grid_inventory_without_imposing_a_design() {
        let valid = Reply::validate(
            BOARD,
            r#"{"placements":[[0,0],[3,2],[1,1]],"rationale":"Use a broken diagonal."}"#,
        );
        assert!(valid.feasible().is_some());
        let invalid = Reply::validate(
            BOARD,
            r#"{"placements":[[1,1],[1,1],[4,2],[0,0]],"rationale":"Uses three pieces."}"#,
        );
        assert!(invalid.feasible().is_none());
        assert_eq!(invalid.problems.len(), 3);
    }
}
