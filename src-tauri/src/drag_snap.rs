//! Snap a window by dragging it, as Windows does: onto a screen edge or corner, or onto a cell of
//! the snap bar (the row of little layouts that drops down when a window is dragged to the top).
//!
//! Only Linux needs help here: Windows and macOS snap dragged windows themselves, while GNOME only
//! offers halves and maximize. The GNOME extension watches the drag and draws the bar and preview
//! (`gnome-extension/dragSnap.js`); what each zone and cell does is decided here and sent to it,
//! and the drop comes back to the app, which does the moving.

use crate::config::Config;

#[cfg(target_os = "linux")]
pub use linux::target;

/// Turn drag-to-snap on or off to match `config`, and say how that went: `"ready"`,
/// `"conflict"` (another tiling extension also reacts to drags), `"needs_relogin"` (the running
/// extension predates this feature, or isn't running) or `"unsupported"` (not Linux).
pub fn apply(config: &Config) -> &'static str {
    #[cfg(target_os = "linux")]
    {
        match crate::platform::linux::set_drag_snap(&linux::settings(config).to_string()) {
            Ok(false) => "ready",
            Ok(true) => "conflict",
            Err(_) => "needs_relogin",
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = config;
        "unsupported"
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use serde_json::{json, Value};

    use crate::config::Config;
    use crate::core::actions::Action;
    use crate::core::geometry::{target_for_with, Rect, Tunables};

    /// Where a dropped window goes: the action it amounts to, if there is one, and the rectangle
    /// as fractions `(x, y, width, height)` of the work area.
    pub type Target = (Option<Action>, (f64, f64, f64, f64));

    /// The edge and corner zones, named as `gnome-extension/zones.js` reports them. These are
    /// Windows' zones: the sides give halves, the corners quarters, the top maximizes.
    const EDGES: [(&str, Action); 7] = [
        ("left", Action::LeftHalf),
        ("right", Action::RightHalf),
        ("top", Action::Maximize),
        ("top-left", Action::TopLeft),
        ("top-right", Action::TopRight),
        ("bottom-left", Action::BottomLeft),
        ("bottom-right", Action::BottomRight),
    ];

    /// One cell of a snap-bar layout.
    #[derive(Clone, Copy)]
    enum Cell {
        /// Where an existing action would put the window.
        Do(Action),
        /// `(column, row)` of a grid of `(columns, rows)`, for a cell no action covers.
        Grid((u8, u8), (u8, u8)),
    }

    type Layouts = [&'static [Cell]; 8];

    /// The snap bar on a wide display: full screen, then Windows 11's layouts, with two thirds on
    /// either side.
    const LANDSCAPE: Layouts = {
        use Action::*;
        use Cell::Do;
        [
            &[Do(Maximize)],
            &[Do(LeftHalf), Do(RightHalf)],
            &[Do(FirstTwoThirds), Do(LastThird)],
            &[Do(FirstThird), Do(LastTwoThirds)],
            &[Do(FirstThird), Do(CenterThird), Do(LastThird)],
            &[Do(LeftHalf), Do(TopRight), Do(BottomRight)],
            &[Do(TopLeft), Do(TopRight), Do(BottomLeft), Do(BottomRight)],
            &[Do(FirstFourth), Do(CenterHalf), Do(LastFourth)],
        ]
    };

    /// The snap bar on a vertical display: one to three rows, one or two columns. Thirds are
    /// already rows there.
    const PORTRAIT: Layouts = {
        use Action::*;
        use Cell::{Do, Grid};
        [
            &[Do(Maximize)],
            &[Do(TopHalf), Do(BottomHalf)],
            &[Do(FirstTwoThirds), Do(LastThird)],
            &[Do(FirstThird), Do(LastTwoThirds)],
            &[Do(FirstThird), Do(CenterThird), Do(LastThird)],
            &[Do(LeftHalf), Do(RightHalf)],
            &[Do(TopLeft), Do(TopRight), Do(BottomLeft), Do(BottomRight)],
            &[
                Grid((0, 0), (2, 3)),
                Grid((1, 0), (2, 3)),
                Grid((0, 1), (2, 3)),
                Grid((1, 1), (2, 3)),
                Grid((0, 2), (2, 3)),
                Grid((1, 2), (2, 3)),
            ],
        ]
    };

    fn resolve(cell: Cell, portrait: bool) -> Option<Target> {
        match cell {
            Cell::Grid((column, row), (columns, rows)) => {
                let (w, h) = (1.0 / f64::from(columns), 1.0 / f64::from(rows));
                Some((None, (f64::from(column) * w, f64::from(row) * h, w, h)))
            }
            Cell::Do(action) => {
                // Some actions depend on the display's orientation, so ask on a display of the
                // right shape and scale the answer back down.
                let (width, height) = if portrait { (1.0, 2.0) } else { (2.0, 1.0) };
                let work = Rect::new(0.0, 0.0, width, height);
                let r = target_for_with(action, 0, work, work, &[], Tunables::DEFAULT)?;
                let fraction = (r.x / width, r.y / height, r.w / width, r.h / height);
                Some((Some(action), fraction))
            }
        }
    }

    /// What a zone id sent back by the extension stands for: an edge name such as `left`, or
    /// `landscape/<layout>/<cell>` / `portrait/<layout>/<cell>` in the snap bar.
    pub fn target(id: &str) -> Option<Target> {
        if let Some(&(_, action)) = EDGES.iter().find(|(name, _)| *name == id) {
            return resolve(Cell::Do(action), false);
        }
        let mut parts = id.split('/');
        let (portrait, layouts) = match parts.next()? {
            "landscape" => (false, &LANDSCAPE),
            "portrait" => (true, &PORTRAIT),
            _ => return None,
        };
        let layout: usize = parts.next()?.parse().ok()?;
        let cell: usize = parts.next()?.parse().ok()?;
        resolve(*layouts.get(layout)?.get(cell)?, portrait)
    }

    /// A zone as the extension needs it: its id and the rectangle to preview.
    fn entry(id: &str) -> Option<Value> {
        let (_, (x, y, w, h)) = target(id)?;
        Some(json!({ "id": id, "rect": [x, y, w, h] }))
    }

    fn bar(orientation: &str, layouts: &Layouts) -> Value {
        layouts
            .iter()
            .enumerate()
            .map(|(i, cells)| {
                (0..cells.len())
                    .filter_map(|j| entry(&format!("{orientation}/{i}/{j}")))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The settings sent to the extension.
    pub fn settings(config: &Config) -> Value {
        let zones: serde_json::Map<String, Value> = EDGES
            .iter()
            .filter_map(|&(name, _)| Some((name.to_string(), entry(name)?)))
            .collect();
        json!({
            "enabled": config.drag_snap,
            "ignore": config.ignore_apps,
            "zones": zones,
            "layouts": {
                "landscape": bar("landscape", &LANDSCAPE),
                "portrait": bar("portrait", &PORTRAIT),
            },
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn rect(id: &str) -> (f64, f64, f64, f64) {
            target(id).unwrap_or_else(|| panic!("no zone {id}")).1
        }

        #[test]
        fn every_zone_and_cell_is_sent() {
            let settings = settings(&Config::default());
            assert_eq!(settings["zones"].as_object().unwrap().len(), EDGES.len());
            assert_eq!(
                settings["zones"]["right"]["rect"],
                json!([0.5, 0.0, 0.5, 1.0])
            );
            for (name, layouts) in [("landscape", &LANDSCAPE), ("portrait", &PORTRAIT)] {
                for (i, cells) in layouts.iter().enumerate() {
                    let sent = settings["layouts"][name][i].as_array().unwrap();
                    assert_eq!(sent.len(), cells.len(), "{name} layout {i}");
                }
            }
        }

        #[test]
        fn each_layout_tiles_the_whole_screen() {
            for (name, layouts) in [("landscape", &LANDSCAPE), ("portrait", &PORTRAIT)] {
                for (i, cells) in layouts.iter().enumerate() {
                    let rects: Vec<_> = (0..cells.len())
                        .map(|j| rect(&format!("{name}/{i}/{j}")))
                        .collect();
                    let area: f64 = rects.iter().map(|r| r.2 * r.3).sum();
                    assert!((area - 1.0).abs() < 1e-9, "{name} layout {i} covers {area}");
                    for (j, a) in rects.iter().enumerate() {
                        for b in &rects[j + 1..] {
                            let x = (a.0 + a.2).min(b.0 + b.2) - a.0.max(b.0);
                            let y = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
                            assert!(x < 1e-9 || y < 1e-9, "{name} layout {i} overlaps");
                        }
                    }
                }
            }
        }

        #[test]
        fn thirds_follow_the_display() {
            assert_eq!(rect("landscape/4/1").2, 1.0 / 3.0); // a column
            assert_eq!(rect("portrait/4/1").3, 1.0 / 3.0); // a row
            assert_eq!(rect("portrait/4/1").2, 1.0);
        }

        #[test]
        fn a_vertical_display_gets_at_most_three_rows_of_two() {
            for (i, cells) in PORTRAIT.iter().enumerate() {
                for j in 0..cells.len() {
                    let (_, _, w, h) = rect(&format!("portrait/{i}/{j}"));
                    assert!(w >= 0.5 - 1e-9 && h >= 1.0 / 3.0 - 1e-9, "layout {i}");
                }
            }
        }

        #[test]
        fn unknown_ids_are_ignored() {
            for id in ["", "middle", "portrait/9/0", "portrait/0/9", "square/0/0"] {
                assert!(target(id).is_none(), "{id:?}");
            }
        }
    }
}
