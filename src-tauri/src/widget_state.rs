use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};
#[cfg(target_os = "macos")]
use tauri::LogicalPosition;
use tauri::{Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct WidgetState {
    visible: bool,
    position: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    position_scale: Option<f64>,
    #[serde(default)]
    collapsed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dock_center_y: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dock_scale: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetMode {
    #[default]
    Expanded,
    Collapsed,
    Peek,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Point {
    x: i32,
    y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Area {
    x: i64,
    y: i64,
    width: i64,
    height: i64,
}

impl Area {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x as f64
            && y >= self.y as f64
            && x < (self.x + self.width) as f64
            && y < (self.y + self.height) as f64
    }
}

const PLACEHOLDER_COLLAPSED: (f64, f64) = (30.0, 100.0);
const DEFAULT_EXPANDED: (f64, f64) = (194.0, 100.0);
const POLL_INTERVAL: Duration = Duration::from_millis(100);
const FOLLOW_DEBOUNCE: Duration = Duration::from_millis(300);
const SAVE_INTERVAL: Duration = Duration::from_secs(2);

static FOLLOW_ACTIVE_SCREEN: AtomicBool = AtomicBool::new(true);

pub fn set_follow_active_screen(enabled: bool) {
    FOLLOW_ACTIVE_SCREEN.store(enabled, Ordering::Relaxed);
}

struct StoredState {
    path: PathBuf,
    state: Mutex<WidgetState>,
    mode: Mutex<WidgetMode>,
    // Logical size of the expanded widget, reported by the frontend.
    expanded_size: Mutex<(f64, f64)>,
    dragging: AtomicBool,
}

impl StoredState {
    fn new(path: PathBuf, state: WidgetState) -> Self {
        let mode = if state.collapsed {
            WidgetMode::Collapsed
        } else {
            WidgetMode::Expanded
        };
        Self {
            path,
            state: Mutex::new(state),
            mode: Mutex::new(mode),
            expanded_size: Mutex::new(DEFAULT_EXPANDED),
            dragging: AtomicBool::new(false),
        }
    }

    fn mode(&self) -> WidgetMode {
        self.mode.lock().map(|m| *m).unwrap_or_default()
    }

    fn set_mode(&self, mode: WidgetMode) {
        if let Ok(mut current) = self.mode.lock() {
            *current = mode;
        }
    }

    fn snapshot(&self) -> WidgetState {
        self.state.lock().map(|s| *s).unwrap_or_default()
    }

    fn write(&self, state: &WidgetState) -> anyhow::Result<()> {
        let parent = self
            .path
            .parent()
            .ok_or_else(|| anyhow::anyhow!("missing state directory"))?;
        std::fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer(&mut temp, state)?;
        temp.persist(&self.path)?;
        Ok(())
    }

    // Change in memory only; a later `update` or `persist` writes it out.
    fn update_memory(&self, change: impl FnOnce(&mut WidgetState)) {
        if let Ok(mut state) = self.state.lock() {
            change(&mut state);
        }
    }

    fn persist(&self) {
        let Ok(state) = self.state.lock() else {
            return;
        };
        if let Err(error) = self.write(&state) {
            eprintln!("Unable to save widget state: {error}");
        }
    }

    fn update(&self, change: impl FnOnce(&mut WidgetState)) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let previous = *state;
        change(&mut state);
        if *state == previous {
            return;
        }
        if let Err(error) = self.write(&state) {
            eprintln!("Unable to save widget state: {error}");
            // Retry on the next update if the write failed.
            *state = previous;
        }
    }
}

fn to_i32(value: i64) -> i32 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

// Index of the work area with the largest overlap with `rect`; the nearest one
// when there is no overlap. All coordinates are physical.
fn pick_index(rect: Area, areas: &[Area]) -> Option<usize> {
    let (x, y, width, height) = (rect.x, rect.y, rect.width, rect.height);
    areas
        .iter()
        .enumerate()
        .filter(|(_, a)| a.width > 0 && a.height > 0)
        .max_by_key(|(_, a)| {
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
        })
        .map(|(index, _)| index)
}

fn pick_area(rect: Area, areas: &[Area]) -> Option<Area> {
    pick_index(rect, areas).map(|index| areas[index])
}

// Keep the window inside the work area with the largest overlap. If it is
// entirely off-screen, use the nearest work area.
fn visible_position(position: Point, size: (u32, u32), areas: &[Area]) -> Option<Point> {
    let x = i64::from(position.x);
    let y = i64::from(position.y);
    let width = i64::from(size.0);
    let height = i64::from(size.1);
    let area = pick_area(
        Area {
            x,
            y,
            width,
            height,
        },
        areas,
    )?;
    let right = (area.x + area.width - width).max(area.x);
    let bottom = (area.y + area.height - height).max(area.y);
    Some(Point {
        x: to_i32(x.clamp(area.x, right)),
        y: to_i32(y.clamp(area.y, bottom)),
    })
}

// Vertical window centre, clamped so the docked window stays inside `area`.
fn clamp_center(center_y: i32, size: (u32, u32), area: Area) -> i32 {
    let height = i64::from(size.1);
    let low = area.y + height / 2;
    let high = (area.y + area.height - height + height / 2).max(low);
    to_i32(i64::from(center_y).clamp(low, high))
}

// Flush against the right edge of `area`, vertically centred on `center_y`.
fn docked_position(center_y: i32, size: (u32, u32), area: Area) -> Point {
    let width = i64::from(size.0);
    let height = i64::from(size.1);
    let bottom = (area.y + area.height - height).max(area.y);
    Point {
        x: to_i32(area.x + area.width - width),
        y: to_i32((i64::from(center_y) - height / 2).clamp(area.y, bottom)),
    }
}

// Expanded position after leaving the dock: keep x, centre on the dock centre.
fn restore_position(
    expanded: Point,
    size: (u32, u32),
    center_y: i32,
    areas: &[Area],
) -> Option<Point> {
    visible_position(
        Point {
            x: expanded.x,
            y: to_i32(i64::from(center_y) - i64::from(size.1) / 2),
        },
        size,
        areas,
    )
}

fn fraction(value: i64, origin: i64, span: i64) -> f64 {
    if span <= 0 {
        0.0
    } else {
        (((value - origin) as f64) / span as f64).clamp(0.0, 1.0)
    }
}

// Same relative spot of a window on another work area: the fraction of free
// space left/above the window is kept.
fn map_relative(
    position: Point,
    size: (i64, i64),
    from: Area,
    to: Area,
    new_size: (i64, i64),
) -> Point {
    let fx = fraction(i64::from(position.x), from.x, from.width - size.0);
    let fy = fraction(i64::from(position.y), from.y, from.height - size.1);
    let free_x = (to.width - new_size.0).max(0) as f64;
    let free_y = (to.height - new_size.1).max(0) as f64;
    Point {
        x: to_i32(to.x + (fx * free_x).round() as i64),
        y: to_i32(to.y + (fy * free_y).round() as i64),
    }
}

// Dock centre at the same fraction of the area height.
fn map_center(center_y: i32, from: Area, to: Area) -> i32 {
    let f = fraction(i64::from(center_y), from.y, from.height);
    to_i32(to.y + (f * to.height as f64).round() as i64)
}

fn physical(logical: (f64, f64), scale: f64) -> (u32, u32) {
    (
        (logical.0 * scale).round().max(1.0) as u32,
        (logical.1 * scale).round().max(1.0) as u32,
    )
}

#[derive(Clone, Copy)]
struct MonitorInfo {
    area: Area,
    bounds: Area,
    scale: f64,
}

fn monitor_infos(window: &WebviewWindow) -> Vec<MonitorInfo> {
    window
        .available_monitors()
        .map(|monitors| {
            monitors
                .iter()
                .map(|monitor| {
                    let work = monitor.work_area();
                    let position = monitor.position();
                    let size = monitor.size();
                    let scale = monitor.scale_factor();
                    MonitorInfo {
                        area: Area {
                            x: i64::from(work.position.x),
                            y: i64::from(work.position.y),
                            width: i64::from(work.size.width),
                            height: i64::from(work.size.height),
                        },
                        bounds: Area {
                            x: i64::from(position.x),
                            y: i64::from(position.y),
                            width: i64::from(size.width),
                            height: i64::from(size.height),
                        },
                        scale: if scale.is_finite() && scale > 0.0 {
                            scale
                        } else {
                            1.0
                        },
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn areas_of(infos: &[MonitorInfo]) -> Vec<Area> {
    infos.iter().map(|info| info.area).collect()
}

fn window_rect(window: &WebviewWindow) -> Option<Area> {
    let position = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    Some(Area {
        x: i64::from(position.x),
        y: i64::from(position.y),
        width: i64::from(size.width),
        height: i64::from(size.height),
    })
}

pub fn ensure_visible(window: &WebviewWindow) {
    let (Ok(position), Ok(size)) = (window.outer_position(), window.outer_size()) else {
        return;
    };
    let areas = areas_of(&monitor_infos(window));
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

// Expanded: keep the window on screen. Docked: re-snap flush right, clamp y.
pub fn ensure_placed(window: &WebviewWindow) {
    let store = window.try_state::<StoredState>();
    let mode = store.as_ref().map(|s| s.mode()).unwrap_or_default();
    let Some(store) = store.filter(|_| mode != WidgetMode::Expanded) else {
        ensure_visible(window);
        return;
    };
    let Some(rect) = window_rect(window) else {
        return;
    };
    let areas = areas_of(&monitor_infos(window));
    let Some(area) = pick_area(rect, &areas) else {
        return;
    };
    let size = (rect.width as u32, rect.height as u32);
    let center = store
        .snapshot()
        .dock_center_y
        .unwrap_or_else(|| to_i32(rect.y + rect.height / 2));
    let target = docked_position(clamp_center(center, size, area), size, area);
    if target.x != rect.x as i32 || target.y != rect.y as i32 {
        let _ = window.set_position(PhysicalPosition::new(target.x, target.y));
    }
}

// Legacy states contain only physical coordinates. Select the nearest work area
// to estimate their display scale; mixed-scale display bounds may overlap.
#[cfg(target_os = "macos")]
fn legacy_position_scale(position: Point, monitors: &[tauri::window::Monitor]) -> Option<f64> {
    monitors
        .iter()
        .min_by_key(|monitor| {
            let area = monitor.work_area();
            let x = i64::from(position.x);
            let y = i64::from(position.y);
            let left = i64::from(area.position.x);
            let top = i64::from(area.position.y);
            let right = left + i64::from(area.size.width);
            let bottom = top + i64::from(area.size.height);
            let dx = (left - x).max(0).max(x - right);
            let dy = (top - y).max(0).max(y - bottom);
            dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
        })
        .map(|monitor| monitor.scale_factor())
}

fn widget_position(window: &WebviewWindow) -> Option<(Point, Option<f64>)> {
    let position = window.outer_position().ok()?;
    #[cfg(target_os = "macos")]
    let scale = window
        .scale_factor()
        .ok()
        .filter(|scale| scale.is_finite() && *scale > 0.0);
    #[cfg(not(target_os = "macos"))]
    let scale = None;
    Some((
        Point {
            x: position.x,
            y: position.y,
        },
        scale,
    ))
}

fn current_mode(app: &tauri::AppHandle) -> WidgetMode {
    app.try_state::<StoredState>()
        .map(|store| store.mode())
        .unwrap_or_default()
}

pub fn set_visible(app: &tauri::AppHandle, visible: bool) {
    if let Some(store) = app.try_state::<StoredState>() {
        // The window position is the dock while collapsed; keep the expanded one.
        let position = if store.mode() == WidgetMode::Expanded {
            app.get_webview_window("widget")
                .and_then(|window| widget_position(&window))
        } else {
            None
        };
        store.update(|state| {
            state.visible = visible;
            if let Some((point, scale)) = position {
                state.position = Some(point);
                state.position_scale = scale;
            }
        });
    }
}

pub fn capture(app: &tauri::AppHandle) {
    let background = app
        .path()
        .app_config_dir()
        .ok()
        .map(|dir| crate::discovery::load_settings(&dir).background_mode)
        .unwrap_or(false);
    if !background {
        return;
    }
    if let Some(window) = app.get_webview_window("widget") {
        if let Ok(visible) = window.is_visible() {
            set_visible(app, visible);
        }
    }
}

pub fn apply_background_mode(app: &tauri::AppHandle, enabled: bool) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("widget") else {
        return Ok(());
    };
    if !enabled {
        if window.is_visible()? {
            set_visible(app, true);
            window.hide()?;
        }
    } else if app
        .try_state::<StoredState>()
        .and_then(|store| store.state.lock().ok().map(|state| state.visible))
        .unwrap_or(false)
        && !window.is_visible()?
    {
        ensure_placed(&window);
        window.show()?;
        let _ = window.emit("widget-shown", ());
    }
    Ok(())
}

fn widget_window(app: &tauri::AppHandle) -> Result<WebviewWindow, String> {
    app.get_webview_window("widget")
        .ok_or_else(|| "widget window missing".to_string())
}

fn widget_store<'a>(app: &'a tauri::AppHandle) -> Result<tauri::State<'a, StoredState>, String> {
    app.try_state::<StoredState>()
        .ok_or_else(|| "widget state missing".to_string())
}

// Size and dock the window on the work area it currently overlaps most.
fn apply_docked(window: &WebviewWindow, infos: &[MonitorInfo], logical: (f64, f64), center: i32) {
    let areas = areas_of(infos);
    let rect = window_rect(window);
    let index = rect
        .and_then(|rect| pick_index(rect, &areas))
        .or(if areas.is_empty() { None } else { Some(0) });
    let Some(index) = index else {
        return;
    };
    let info = infos[index];
    let size = physical(logical, info.scale);
    let _ = window.set_size(PhysicalSize::new(size.0, size.1));
    let point = docked_position(clamp_center(center, size, info.area), size, info.area);
    let _ = window.set_position(PhysicalPosition::new(point.x, point.y));
}

#[tauri::command]
pub fn widget_layout(
    app: tauri::AppHandle,
    mode: WidgetMode,
    width: f64,
    height: f64,
) -> Result<(), String> {
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
        return Err("invalid widget size".into());
    }
    let window = widget_window(&app)?;
    let store = widget_store(&app)?;
    let previous = store.mode();
    let infos = monitor_infos(&window);
    let areas = areas_of(&infos);
    let logical = (width, height);
    match mode {
        WidgetMode::Expanded => {
            if let Ok(mut size) = store.expanded_size.lock() {
                *size = logical;
            }
            if previous == WidgetMode::Expanded {
                let scale = window
                    .scale_factor()
                    .ok()
                    .filter(|s| s.is_finite() && *s > 0.0)
                    .unwrap_or(1.0);
                let size = physical(logical, scale);
                window
                    .set_size(PhysicalSize::new(size.0, size.1))
                    .map_err(|e| e.to_string())?;
                return Ok(());
            }
            let state = store.snapshot();
            let rect = window_rect(&window);
            let center = state
                .dock_center_y
                .or_else(|| rect.map(|r| to_i32(r.y + r.height / 2)));
            if let (Some(expanded), Some(center)) = (state.position, center) {
                // Pick the monitor for the restored spot, then size with its scale.
                let guess = window
                    .scale_factor()
                    .ok()
                    .filter(|s| s.is_finite() && *s > 0.0)
                    .unwrap_or(1.0);
                let guess_size = physical(logical, guess);
                let spot = Area {
                    x: i64::from(expanded.x),
                    y: i64::from(center) - i64::from(guess_size.1) / 2,
                    width: i64::from(guess_size.0),
                    height: i64::from(guess_size.1),
                };
                let scale = pick_index(spot, &areas)
                    .map(|i| infos[i].scale)
                    .unwrap_or(guess);
                let size = physical(logical, scale);
                let _ = window.set_size(PhysicalSize::new(size.0, size.1));
                if let Some(point) = restore_position(expanded, size, center, &areas) {
                    let _ = window.set_position(PhysicalPosition::new(point.x, point.y));
                }
            } else {
                let size = physical(logical, guess_scale(&window));
                let _ = window.set_size(PhysicalSize::new(size.0, size.1));
            }
            store.set_mode(WidgetMode::Expanded);
            store.update(|state| state.collapsed = false);
        }
        WidgetMode::Collapsed | WidgetMode::Peek => {
            if previous == WidgetMode::Expanded {
                if mode == WidgetMode::Peek {
                    return Ok(());
                }
                let rect = window_rect(&window).ok_or("widget position unavailable")?;
                let scale = pick_index(rect, &areas)
                    .map(|i| infos[i].scale)
                    .unwrap_or_else(|| guess_scale(&window));
                let center = to_i32(rect.y + rect.height / 2);
                let captured = widget_position(&window);
                store.update(|state| {
                    if let Some((point, position_scale)) = captured {
                        state.position = Some(point);
                        state.position_scale = position_scale;
                    }
                    state.collapsed = true;
                    state.dock_center_y = Some(center);
                    state.dock_scale = Some(scale);
                });
                store.set_mode(WidgetMode::Collapsed);
                apply_docked(&window, &infos, logical, center);
            } else {
                let center = store
                    .snapshot()
                    .dock_center_y
                    .or_else(|| window_rect(&window).map(|r| to_i32(r.y + r.height / 2)));
                let Some(center) = center else {
                    return Ok(());
                };
                store.set_mode(mode);
                if mode == WidgetMode::Collapsed && !store.snapshot().collapsed {
                    store.update(|state| state.collapsed = true);
                }
                apply_docked(&window, &infos, logical, center);
            }
        }
    }
    Ok(())
}

fn guess_scale(window: &WebviewWindow) -> f64 {
    window
        .scale_factor()
        .ok()
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(1.0)
}

#[tauri::command]
pub fn widget_dock_drag(app: tauri::AppHandle, delta_y: f64) -> Result<(), String> {
    if !delta_y.is_finite() {
        return Ok(());
    }
    let window = widget_window(&app)?;
    let store = widget_store(&app)?;
    if store.mode() == WidgetMode::Expanded {
        return Ok(());
    }
    store.dragging.store(true, Ordering::Relaxed);
    let Some(rect) = window_rect(&window) else {
        return Ok(());
    };
    let areas = areas_of(&monitor_infos(&window));
    let Some(index) = pick_index(rect, &areas) else {
        return Ok(());
    };
    let area = areas[index];
    let scale = monitor_infos(&window)[index].scale;
    let size = (rect.width as u32, rect.height as u32);
    let current = store
        .snapshot()
        .dock_center_y
        .unwrap_or_else(|| to_i32(rect.y + rect.height / 2));
    let center = clamp_center(
        to_i32(i64::from(current) + (delta_y * scale).round() as i64),
        size,
        area,
    );
    store.update_memory(|state| {
        state.dock_center_y = Some(center);
        state.dock_scale = Some(scale);
    });
    let point = docked_position(center, size, area);
    let _ = window.set_position(PhysicalPosition::new(point.x, point.y));
    Ok(())
}

#[tauri::command]
pub fn widget_dock_end(app: tauri::AppHandle) -> Result<(), String> {
    let store = widget_store(&app)?;
    store.dragging.store(false, Ordering::Relaxed);
    if store.mode() != WidgetMode::Expanded {
        store.persist();
    }
    Ok(())
}

#[tauri::command]
pub fn widget_mode(app: tauri::AppHandle) -> WidgetMode {
    current_mode(&app)
}

// Move the widget to the same relative spot on `target`, the work area under
// the cursor.
fn follow_to(window: &WebviewWindow, store: &StoredState, infos: &[MonitorInfo], target: usize) {
    let areas = areas_of(infos);
    let Some(rect) = window_rect(window) else {
        return;
    };
    let Some(from_index) = pick_index(rect, &areas) else {
        return;
    };
    let (from, to) = (infos[from_index], infos[target]);
    let ratio = to.scale / from.scale;
    let size = (rect.width, rect.height);
    let new_size = (
        (size.0 as f64 * ratio).round() as i64,
        (size.1 as f64 * ratio).round() as i64,
    );
    let state = store.snapshot();
    let mode = store.mode();
    let expanded_size = store
        .expanded_size
        .lock()
        .map(|s| *s)
        .unwrap_or(DEFAULT_EXPANDED);
    let map_stored = |position: Point, scale: Option<f64>| {
        let stored_scale = scale.unwrap_or(from.scale);
        let phys = physical(expanded_size, stored_scale);
        let phys = (i64::from(phys.0), i64::from(phys.1));
        let source = pick_area(
            Area {
                x: i64::from(position.x),
                y: i64::from(position.y),
                width: phys.0,
                height: phys.1,
            },
            &areas,
        )
        .unwrap_or(from.area);
        let new_phys = physical(expanded_size, to.scale);
        map_relative(
            position,
            phys,
            source,
            to.area,
            (i64::from(new_phys.0), i64::from(new_phys.1)),
        )
    };
    if mode == WidgetMode::Expanded {
        let current = Point {
            x: to_i32(rect.x),
            y: to_i32(rect.y),
        };
        let point = map_relative(current, size, from.area, to.area, new_size);
        let _ = window.set_position(PhysicalPosition::new(point.x, point.y));
        #[cfg(target_os = "macos")]
        let scale = Some(to.scale);
        #[cfg(not(target_os = "macos"))]
        let scale = None;
        store.update(|s| {
            s.position = Some(point);
            s.position_scale = scale;
        });
    } else {
        let center = state
            .dock_center_y
            .unwrap_or_else(|| to_i32(rect.y + rect.height / 2));
        let new_center = map_center(center, from.area, to.area);
        let dock_size = (
            u32::try_from(new_size.0).unwrap_or(1),
            u32::try_from(new_size.1).unwrap_or(1),
        );
        let new_center = clamp_center(new_center, dock_size, to.area);
        let point = docked_position(new_center, dock_size, to.area);
        let _ = window.set_position(PhysicalPosition::new(point.x, point.y));
        let position = state.position.map(|p| map_stored(p, state.position_scale));
        store.update(|s| {
            s.dock_center_y = Some(new_center);
            s.dock_scale = Some(to.scale);
            if let Some(point) = position {
                s.position = Some(point);
                #[cfg(target_os = "macos")]
                {
                    s.position_scale = Some(to.scale);
                }
            }
        });
    }
}

fn poll_cursor(app: &tauri::AppHandle) {
    let mut inside = false;
    let mut candidate: Option<(Area, Instant)> = None;
    loop {
        std::thread::sleep(POLL_INTERVAL);
        let Some(window) = app.get_webview_window("widget") else {
            break;
        };
        let Some(store) = app.try_state::<StoredState>() else {
            continue;
        };
        if !window.is_visible().unwrap_or(false) {
            inside = false;
            candidate = None;
            continue;
        }
        let (Ok(cursor), Some(rect)) = (app.cursor_position(), window_rect(&window)) else {
            continue;
        };
        let over_widget = rect.contains(cursor.x, cursor.y);
        let mode = store.mode();
        if mode == WidgetMode::Expanded {
            inside = false;
        } else if over_widget != inside {
            inside = over_widget;
            let _ = window.emit("widget-hover", serde_json::json!({ "inside": inside }));
        }
        if !FOLLOW_ACTIVE_SCREEN.load(Ordering::Relaxed)
            || store.dragging.load(Ordering::Relaxed)
            || over_widget
        {
            candidate = None;
            continue;
        }
        let infos = monitor_infos(&window);
        let areas = areas_of(&infos);
        let Some(target) = infos
            .iter()
            .position(|info| info.bounds.contains(cursor.x, cursor.y))
        else {
            continue;
        };
        if pick_area(rect, &areas) == Some(infos[target].area) {
            candidate = None;
            continue;
        }
        match candidate {
            Some((area, since)) if area == infos[target].area => {
                if since.elapsed() >= FOLLOW_DEBOUNCE {
                    follow_to(&window, &store, &infos, target);
                    candidate = None;
                }
            }
            _ => candidate = Some((infos[target].area, Instant::now())),
        }
    }
}

pub fn initialize(
    app: &tauri::AppHandle,
    window: &WebviewWindow,
    background: bool,
) -> tauri::Result<()> {
    let path = app.path().app_config_dir()?.join("widget-state.json");
    let state: WidgetState = std::fs::read(&path)
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default();
    app.manage(StoredState::new(path, state));
    if let Ok(dir) = app.path().app_config_dir() {
        set_follow_active_screen(crate::discovery::load_settings(&dir).widget_follow_active_screen);
    }
    if state.collapsed {
        // Placeholder size; the frontend corrects it on mount.
        let infos = monitor_infos(window);
        let areas = areas_of(&infos);
        let scale = state
            .dock_scale
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(1.0);
        let size = physical(PLACEHOLDER_COLLAPSED, scale);
        let anchor = state.position.map(|p| Area {
            x: i64::from(p.x),
            y: i64::from(state.dock_center_y.unwrap_or(p.y)) - i64::from(size.1) / 2,
            width: i64::from(size.0),
            height: i64::from(size.1),
        });
        let index = anchor
            .and_then(|rect| pick_index(rect, &areas))
            .or(if areas.is_empty() { None } else { Some(0) });
        if let (Some(index), Some(center)) = (index, state.dock_center_y) {
            let info = infos[index];
            let size = physical(PLACEHOLDER_COLLAPSED, info.scale);
            let _ = window.set_size(PhysicalSize::new(size.0, size.1));
            let point = docked_position(clamp_center(center, size, info.area), size, info.area);
            let _ = window.set_position(PhysicalPosition::new(point.x, point.y));
        }
    } else if let Some(position) = state.position {
        #[cfg(target_os = "macos")]
        {
            let scale = state
                .position_scale
                .filter(|scale| scale.is_finite() && *scale > 0.0)
                .or_else(|| {
                    window
                        .available_monitors()
                        .ok()
                        .and_then(|monitors| legacy_position_scale(position, &monitors))
                })
                .unwrap_or(1.0);
            let _ = window.set_position(LogicalPosition::new(
                f64::from(position.x) / scale,
                f64::from(position.y) / scale,
            ));
        }
        #[cfg(not(target_os = "macos"))]
        let _ = window.set_position(PhysicalPosition::new(position.x, position.y));
    }
    if background && state.visible {
        ensure_placed(window);
        window.show()?;
        let _ = window.emit("widget-shown", ());
    }
    let saver = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(SAVE_INTERVAL);
        let Some(window) = saver.get_webview_window("widget") else {
            break;
        };
        if window.is_visible().unwrap_or(false) {
            ensure_placed(&window);
            if let Some(store) = saver.try_state::<StoredState>() {
                if store.mode() == WidgetMode::Expanded {
                    if let Some((position, scale)) = widget_position(&window) {
                        store.update(|state| {
                            if state.visible {
                                state.position = Some(position);
                                state.position_scale = scale;
                            }
                        });
                    }
                }
            }
        }
    });
    let poller = app.clone();
    std::thread::spawn(move || poll_cursor(&poller));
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
        let store = StoredState::new(path.clone(), WidgetState::default());
        store.update(|state| {
            state.visible = true;
            state.position = Some(Point { x: -250, y: 80 });
            state.position_scale = Some(2.0);
            state.collapsed = true;
            state.dock_center_y = Some(540);
            state.dock_scale = Some(2.0);
        });
        let restored: WidgetState = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert!(restored.visible);
        assert_eq!(restored.position, Some(Point { x: -250, y: 80 }));
        assert_eq!(restored.position_scale, Some(2.0));
        assert!(restored.collapsed);
        assert_eq!(restored.dock_center_y, Some(540));
        assert_eq!(restored.dock_scale, Some(2.0));
    }

    #[test]
    fn reads_legacy_widget_state_without_scale() {
        let restored: WidgetState =
            serde_json::from_str(r#"{"visible":true,"position":{"x":1200,"y":1800}}"#).unwrap();
        assert_eq!(restored.position, Some(Point { x: 1200, y: 1800 }));
        assert_eq!(restored.position_scale, None);
        assert!(!restored.collapsed);
        assert_eq!(restored.dock_center_y, None);
        assert_eq!(restored.dock_scale, None);
        assert_eq!(
            StoredState::new(PathBuf::new(), restored).mode(),
            WidgetMode::Expanded
        );
    }

    fn area(x: i64, y: i64, width: i64, height: i64) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn docks_flush_right_on_negative_origin_and_clamps_vertically() {
        let a = area(-1920, 30, 1920, 1050);
        assert_eq!(docked_position(500, (30, 100), a), Point { x: -30, y: 450 });
        assert_eq!(docked_position(0, (30, 100), a), Point { x: -30, y: 30 });
        assert_eq!(
            docked_position(5000, (30, 100), a),
            Point { x: -30, y: 980 }
        );
        assert_eq!(clamp_center(0, (30, 100), a), 80);
        assert_eq!(clamp_center(5000, (30, 100), a), 1030);
    }

    #[test]
    fn restore_keeps_x_and_uses_new_centre_clamped() {
        let areas = [area(0, 25, 1440, 850)];
        let expanded = Point { x: 1000, y: 40 };
        assert_eq!(
            restore_position(expanded, (194, 100), 400, &areas),
            Some(Point { x: 1000, y: 350 })
        );
        assert_eq!(
            restore_position(expanded, (194, 100), 5000, &areas),
            Some(Point { x: 1000, y: 775 })
        );
        assert_eq!(restore_position(expanded, (194, 100), 400, &[]), None);
    }

    #[test]
    fn picks_largest_overlap_then_nearest() {
        let areas = [area(0, 0, 1000, 800), area(1000, 0, 1000, 800)];
        let rect = area(900, 100, 300, 100);
        assert_eq!(pick_area(rect, &areas), Some(areas[1]));
        assert_eq!(pick_area(area(940, 100, 100, 100), &areas), Some(areas[0]));
        assert_eq!(pick_area(area(5000, 100, 100, 100), &areas), Some(areas[1]));
        assert_eq!(pick_area(rect, &[]), None);
    }

    #[test]
    fn maps_relative_spot_between_monitors() {
        let from = area(0, 0, 1000, 600);
        let to = area(1000, 100, 2000, 1100);
        // Fraction 0.5 / 0.5 of the free space.
        let point = map_relative(Point { x: 400, y: 250 }, (200, 100), from, to, (400, 200));
        assert_eq!(
            point,
            Point {
                x: 1000 + 800,
                y: 100 + 450
            }
        );
        // Flush bottom-right stays flush bottom-right.
        let corner = map_relative(Point { x: 800, y: 500 }, (200, 100), from, to, (400, 200));
        assert_eq!(corner, Point { x: 2600, y: 1000 });
        // Out-of-range input is clamped.
        let clamped = map_relative(Point { x: -50, y: 9000 }, (200, 100), from, to, (400, 200));
        assert_eq!(clamped, Point { x: 1000, y: 1000 });
        assert_eq!(map_center(300, from, to), 100 + 550);
    }
}
