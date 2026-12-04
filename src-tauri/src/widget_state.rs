use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Mutex, time::Duration};
use tauri::{Emitter, Manager, PhysicalPosition, WebviewWindow};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct WidgetState {
    visible: bool,
    position: Option<Point>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Point {
    x: i32,
    y: i32,
}

#[derive(Clone, Copy, Debug)]
struct Area {
    x: i64,
    y: i64,
    width: i64,
    height: i64,
}

struct StoredState {
    path: PathBuf,
    state: Mutex<WidgetState>,
}

impl StoredState {
    fn update(&self, change: impl FnOnce(&mut WidgetState)) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let previous = *state;
        change(&mut state);
        if *state == previous {
            return;
        }
        let result = (|| -> anyhow::Result<()> {
            let parent = self
                .path
                .parent()
                .ok_or_else(|| anyhow::anyhow!("missing state directory"))?;
            std::fs::create_dir_all(parent)?;
            let mut temp = tempfile::NamedTempFile::new_in(parent)?;
            serde_json::to_writer(&mut temp, &*state)?;
            temp.persist(&self.path)?;
            Ok(())
        })();
        if let Err(error) = result {
            eprintln!("Unable to save widget state: {error}");
            // Retry on the next update if the write failed.
            *state = previous;
        }
    }
}

// Keep the window inside the work area with the largest overlap. If it is
// entirely off-screen, use the nearest work area. All coordinates are physical.
fn visible_position(position: Point, size: (u32, u32), areas: &[Area]) -> Option<Point> {
    let x = i64::from(position.x);
    let y = i64::from(position.y);
    let width = i64::from(size.0);
    let height = i64::from(size.1);
    let area = areas
        .iter()
        .filter(|a| a.width > 0 && a.height > 0)
        .max_by_key(|a| {
            let overlap_x = (x + width).min(a.x + a.width) - x.max(a.x);
            let overlap_y = (y + height).min(a.y + a.height) - y.max(a.y);
            let overlap = overlap_x.max(0) * overlap_y.max(0);
            let dx = if x + width < a.x {
                a.x - x - width
            } else if x > a.x + a.width {
                x - a.x - a.width
            } else {
                0
            };
            let dy = if y + height < a.y {
                a.y - y - height
            } else if y > a.y + a.height {
                y - a.y - a.height
            } else {
                0
            };
            (
                overlap,
                -(dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))),
            )
        })?;
    let right = (area.x + area.width - width).max(area.x);
    let bottom = (area.y + area.height - height).max(area.y);
    Some(Point {
        x: x.clamp(area.x, right)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        y: y.clamp(area.y, bottom)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
    })
}

pub fn ensure_visible(window: &WebviewWindow) {
    let (Ok(position), Ok(size), Ok(monitors)) = (
        window.outer_position(),
        window.outer_size(),
        window.available_monitors(),
    ) else {
        return;
    };
    let areas: Vec<_> = monitors
        .iter()
        .map(|monitor| {
            let area = monitor.work_area();
            Area {
                x: i64::from(area.position.x),
                y: i64::from(area.position.y),
                width: i64::from(area.size.width),
                height: i64::from(area.size.height),
            }
        })
        .collect();
    let current = Point {
        x: position.x,
        y: position.y,
    };
    if let Some(target) = visible_position(current, (size.width, size.height), &areas) {
        if target != current {
            let _ = window.set_position(PhysicalPosition::new(target.x, target.y));
        }
    }
}

pub fn set_visible(app: &tauri::AppHandle, visible: bool) {
    if let Some(store) = app.try_state::<StoredState>() {
        let position = app
            .get_webview_window("widget")
            .and_then(|window| window.outer_position().ok())
            .map(|p| Point { x: p.x, y: p.y });
        store.update(|state| {
            state.visible = visible;
            if position.is_some() {
                state.position = position;
            }
        });
    }
}

pub fn capture(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("widget") {
        if let Ok(visible) = window.is_visible() {
            set_visible(app, visible);
        }
    }
}

pub fn initialize(app: &tauri::AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    let path = app.path().app_config_dir()?.join("widget-state.json");
    let state: WidgetState = std::fs::read(&path)
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default();
    app.manage(StoredState {
        path,
        state: Mutex::new(state),
    });
    if let Some(position) = state.position {
        let _ = window.set_position(PhysicalPosition::new(position.x, position.y));
    }
    if state.visible {
        ensure_visible(window);
        window.show()?;
        let _ = window.emit("widget-shown", ());
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(2));
        let Some(window) = app.get_webview_window("widget") else {
            break;
        };
        if window.is_visible().unwrap_or(false) {
            ensure_visible(&window);
            if let (Some(store), Ok(position)) =
                (app.try_state::<StoredState>(), window.outer_position())
            {
                store.update(|state| {
                    if state.visible {
                        state.position = Some(Point {
                            x: position.x,
                            y: position.y,
                        });
                    }
                });
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_positions_on_negative_origin_display() {
        let areas = [Area {
            x: -1920,
            y: 30,
            width: 1920,
            height: 1050,
        }];
        assert_eq!(
            visible_position(Point { x: -500, y: 100 }, (194, 200), &areas),
            Some(Point { x: -500, y: 100 })
        );
    }

    #[test]
    fn rescues_disconnected_display_and_respects_work_area() {
        let areas = [Area {
            x: 0,
            y: 25,
            width: 1440,
            height: 850,
        }];
        assert_eq!(
            visible_position(Point { x: 2500, y: 1000 }, (194, 200), &areas),
            Some(Point { x: 1246, y: 675 })
        );
        assert_eq!(
            visible_position(Point { x: 0, y: 0 }, (194, 200), &areas),
            Some(Point { x: 0, y: 25 })
        );
    }

    #[test]
    fn handles_no_displays_and_window_larger_than_work_area() {
        assert_eq!(
            visible_position(Point { x: 50, y: 50 }, (194, 200), &[]),
            None
        );
        let areas = [Area {
            x: 10,
            y: 20,
            width: 100,
            height: 100,
        }];
        assert_eq!(
            visible_position(Point { x: 50, y: 50 }, (194, 200), &areas),
            Some(Point { x: 10, y: 20 })
        );
    }

    #[test]
    fn persists_visibility_and_position_in_a_separate_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("nested/widget-state.json");
        let store = StoredState {
            path: path.clone(),
            state: Mutex::new(WidgetState::default()),
        };
        store.update(|state| {
            state.visible = true;
            state.position = Some(Point { x: -250, y: 80 });
        });
        let restored: WidgetState = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert!(restored.visible);
        assert_eq!(restored.position, Some(Point { x: -250, y: 80 }));
    }
}
