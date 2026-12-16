use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use tauri::{LogicalPosition, LogicalSize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct WidgetState {
    visible: bool,
    position: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    position_scale: Option<f64>,
    #[serde(default)]
    collapsed: bool,
    // Legacy pixel centre of the collapsed widget. Read only when `dock_fraction`
    // is absent; written by nothing new.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dock_center_y: Option<i32>,
    // Collapsed widget centre as a fraction of the work area height, counted from
    // the bottom edge and snapped to `DOCK_STEP`. Survives screen changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dock_fraction: Option<f64>,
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

const PLACEHOLDER_COLLAPSED: (f64, f64) = (30.0, 100.0);
const DEFAULT_EXPANDED: (f64, f64) = (204.0, 100.0);
const POLL_INTERVAL: Duration = Duration::from_millis(100);
const FOLLOW_DEBOUNCE: Duration = Duration::from_millis(300);
const SAVE_INTERVAL: Duration = Duration::from_secs(2);
const HIDDEN_POLL_INTERVAL: Duration = Duration::from_millis(500);
const MONITOR_CACHE_TTL: Duration = Duration::from_secs(1);
// A dock drag with no update for this long is treated as finished.
const DRAG_STALE: Duration = Duration::from_secs(1);
// The collapsed widget sticks to marks every 5% of the work area height.
const DOCK_STEP: f64 = 0.05;
// Used when no dock position is known at all: the middle of the screen.
const DEFAULT_DOCK_FRACTION: f64 = 0.5;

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
    // Logical size of the collapsed tab, reported by the frontend.
    collapsed_size: Mutex<(f64, f64)>,
    // Time of the last dock-drag update; `None` when no drag is active.
    drag_at: Mutex<Option<Instant>>,
    // Unsnapped dock fraction while dragging, retained until the drag ends.
    drag_fraction: Mutex<Option<f64>>,
    // Serialises every step that reads the mode and moves the window. Commands
    // and worker threads block on it; main-thread callers must only `try_lock`
    // because window calls from a lock holder wait on the main thread.
    layout: Mutex<()>,
}

thread_local! {
    // True while this thread holds a `LayoutGuard`.
    static LAYOUT_HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct LayoutGuard<'a> {
    _guard: MutexGuard<'a, ()>,
}

impl Drop for LayoutGuard<'_> {
    fn drop(&mut self) {
        LAYOUT_HELD.with(|h| h.set(false));
    }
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
            collapsed_size: Mutex::new(PLACEHOLDER_COLLAPSED),
            drag_at: Mutex::new(None),
            drag_fraction: Mutex::new(None),
            layout: Mutex::new(()),
        }
    }

    // Never call from the main thread (commands are async for this reason): a
    // holder waits on the main thread for window calls, so blocking it deadlocks.
    // Panics in debug builds when this thread already holds the lock.
    fn lock_layout(&self) -> LayoutGuard<'_> {
        assert!(
            !LAYOUT_HELD.with(|h| h.get()),
            "layout lock re-entered on the same thread"
        );
        let guard = self.layout.lock().unwrap_or_else(|e| e.into_inner());
        LAYOUT_HELD.with(|h| h.set(true));
        LayoutGuard { _guard: guard }
    }

    fn try_lock_layout(&self) -> Option<LayoutGuard<'_>> {
        let guard = match self.layout.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        };
        LAYOUT_HELD.with(|h| h.set(true));
        Some(LayoutGuard { _guard: guard })
    }

    fn mark_dragging(&self) {
        if let Ok(mut at) = self.drag_at.lock() {
            *at = Some(Instant::now());
        }
    }

    fn clear_dragging(&self) {
        if let Ok(mut at) = self.drag_at.lock() {
            *at = None;
        }
        if let Ok(mut raw) = self.drag_fraction.lock() {
            if let Some(fraction) = raw.take() {
                self.update_memory(|state| state.dock_fraction = Some(snap_fraction(fraction)));
            }
        }
    }

    fn drag_fraction(&self) -> Option<f64> {
        self.drag_fraction.lock().ok().and_then(|raw| *raw)
    }

    fn set_drag_fraction(&self, value: f64) {
        if let Ok(mut raw) = self.drag_fraction.lock() {
            *raw = Some(value);
        }
    }

    fn is_dragging(&self) -> bool {
        self.drag_at
            .lock()
            .map(|at| at.is_some_and(|t| t.elapsed() < DRAG_STALE))
            .unwrap_or(false)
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
        // Memory is the source of truth: keep the change if the write fails.
        if let Err(error) = self.write(&state) {
            eprintln!("Unable to save widget state: {error}");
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

// Snap a dock fraction to the nearest mark.
fn snap_fraction(value: f64) -> f64 {
    ((value / DOCK_STEP).round() * DOCK_STEP).clamp(0.0, 1.0)
}

// Fraction of the work area height above its bottom edge, for a centre pixel.
fn fraction_of_center(center_y: i64, area: Area) -> f64 {
    fraction(area.y + area.height - center_y, 0, area.height)
}

// Centre pixel for a fraction counted from the bottom of the work area.
fn center_of_fraction(value: f64, area: Area) -> i32 {
    to_i32(area.y + area.height - (value.clamp(0.0, 1.0) * area.height as f64).round() as i64)
}

// Dock fraction on `area`: the stored one, else the legacy pixel centre, else the
// window centre `rect`.
fn dock_fraction(state: &WidgetState, area: Area, rect: Option<Area>) -> f64 {
    state
        .dock_fraction
        .or_else(|| {
            state
                .dock_center_y
                .map(|center| fraction_of_center(i64::from(center), area))
        })
        .or_else(|| rect.map(|r| fraction_of_center(r.y + r.height / 2, area)))
        .unwrap_or(DEFAULT_DOCK_FRACTION)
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

fn dock_area(info: MonitorInfo, macos: bool) -> Area {
    let mut area = info.area;
    if macos {
        area.height = (info.bounds.y + info.bounds.height - area.y).max(area.height);
    }
    area
}

fn dock_areas(infos: &[MonitorInfo]) -> Vec<Area> {
    infos
        .iter()
        .map(|info| dock_area(*info, LOGICAL_SPACE))
        .collect()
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

// macOS: tao reports the cursor as logical * primary scale, monitor positions
// as logical origin * that monitor's own scale, and window positions as
// logical * the window's current scale. Nothing shares a physical space, so
// picking happens in logical points there (`logical == true`). Elsewhere the
// virtual desktop is physical and consistent.
const LOGICAL_SPACE: bool = cfg!(target_os = "macos");

fn scaled(area: Area, scale: f64, logical: bool) -> (f64, f64, f64, f64) {
    let k = if logical { 1.0 / scale } else { 1.0 };
    (
        area.x as f64 * k,
        area.y as f64 * k,
        area.width as f64 * k,
        area.height as f64 * k,
    )
}

fn cursor_in_space(cursor: (f64, f64), cursor_scale: f64, logical: bool) -> (f64, f64) {
    if logical {
        (cursor.0 / cursor_scale, cursor.1 / cursor_scale)
    } else {
        cursor
    }
}

// Monitor under the cursor; the nearest one when it is in a gap.
fn monitor_at(
    cursor: (f64, f64),
    cursor_scale: f64,
    infos: &[MonitorInfo],
    logical: bool,
) -> Option<usize> {
    let (x, y) = cursor_in_space(cursor, cursor_scale, logical);
    infos
        .iter()
        .enumerate()
        .filter(|(_, info)| info.bounds.width > 0 && info.bounds.height > 0)
        .min_by(|(_, a), (_, b)| {
            let rank = |info: &MonitorInfo| {
                let (bx, by, bw, bh) = scaled(info.bounds, info.scale, logical);
                let dx = (bx - x).max(0.0).max(x - (bx + bw));
                let dy = (by - y).max(0.0).max(y - (by + bh));
                let cx = x - (bx + bw / 2.0);
                let cy = y - (by + bh / 2.0);
                let inside = x >= bx && y >= by && x < bx + bw && y < by + bh;
                (!inside, dx * dx + dy * dy, cx * cx + cy * cy)
            };
            let (ra, rb) = (rank(a), rank(b));
            ra.0.cmp(&rb.0)
                .then(ra.1.total_cmp(&rb.1))
                .then(ra.2.total_cmp(&rb.2))
        })
        .map(|(index, _)| index)
}

// Work area the window overlaps most, comparing in the right space.
fn window_monitor(
    rect: Area,
    window_scale: f64,
    infos: &[MonitorInfo],
    logical: bool,
) -> Option<usize> {
    if !logical {
        return pick_index(rect, &areas_of(infos));
    }
    let round = |(x, y, w, h): (f64, f64, f64, f64)| Area {
        x: x.round() as i64,
        y: y.round() as i64,
        width: w.round() as i64,
        height: h.round() as i64,
    };
    let rect = round(scaled(rect, window_scale, true));
    let areas: Vec<Area> = infos
        .iter()
        .map(|i| round(scaled(i.area, i.scale, true)))
        .collect();
    pick_index(rect, &areas)
}

// Place the window at a physical point of the monitor with `scale`. tao
// converts a physical position with the window's *current* scale (the source
// monitor), so on macOS send a logical point instead.
fn set_position_on(window: &WebviewWindow, point: Point, scale: f64) {
    if LOGICAL_SPACE {
        let _ = window.set_position(LogicalPosition::new(
            f64::from(point.x) / scale,
            f64::from(point.y) / scale,
        ));
    } else {
        let _ = window.set_position(PhysicalPosition::new(point.x, point.y));
    }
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
// Takes the layout lock without blocking (callers include the main thread); a
// busy lock means a layout change is already placing the window.
pub fn ensure_placed(window: &WebviewWindow) {
    let store = window.try_state::<StoredState>();
    let _guard = store.as_ref().map(|s| s.try_lock_layout());
    if matches!(_guard, Some(None)) {
        return;
    }
    place_locked(window, store.as_deref());
}

// Caller holds the layout lock (or has no store).
fn place_locked(window: &WebviewWindow, store: Option<&StoredState>) {
    let mode = store.map(|s| s.mode()).unwrap_or_default();
    let Some(store) = store.filter(|_| mode != WidgetMode::Expanded) else {
        ensure_visible(window);
        return;
    };
    let Some(rect) = window_rect(window) else {
        return;
    };
    let areas = dock_areas(&monitor_infos(window));
    let Some(area) = pick_area(rect, &areas) else {
        return;
    };
    let size = (rect.width as u32, rect.height as u32);
    let fraction = store
        .drag_fraction()
        .unwrap_or_else(|| dock_fraction(&store.snapshot(), area, Some(rect)));
    let center = center_of_fraction(fraction, area);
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

fn mode_name(mode: WidgetMode) -> &'static str {
    match mode {
        WidgetMode::Expanded => "expanded",
        WidgetMode::Collapsed => "collapsed",
        WidgetMode::Peek => "peek",
    }
}

// Tell the widget the backend's current mode (after a backend-side change or a
// show).
pub fn emit_mode(app: &tauri::AppHandle) {
    let _ = app.emit_to("widget", "widget-mode", mode_name(current_mode(app)));
}

pub fn set_visible(app: &tauri::AppHandle, visible: bool) {
    if let Some(store) = app.try_state::<StoredState>() {
        // Callers run on the main thread: never block on the layout lock.
        let guard = store.try_lock_layout();
        let mode = store.mode();
        if !visible {
            store.clear_dragging();
        }
        if mode == WidgetMode::Peek {
            // The pointer state is unknown across hide/show: fall back to the
            // collapsed tab so the frontend never sticks in peek.
            if guard.is_some() {
                store.set_mode(WidgetMode::Collapsed);
                if let Some(window) = app.get_webview_window("widget") {
                    let logical = store
                        .collapsed_size
                        .lock()
                        .map(|s| *s)
                        .unwrap_or(PLACEHOLDER_COLLAPSED);
                    apply_docked(&window, &monitor_infos(&window), logical, &store.snapshot());
                }
                emit_mode(app);
            }
            let _ = app.emit_to(
                "widget",
                "widget-hover",
                serde_json::json!({ "inside": false }),
            );
        }
        // The window position is the dock while collapsed; keep the expanded one.
        let position = if guard.is_some() && mode == WidgetMode::Expanded {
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
    #[cfg(target_os = "macos")]
    if !visible {
        if let Some(window) = app.get_webview_window("widget") {
            crate::widget_cursor::set_enabled(&window, false);
        }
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
    } else if !window.is_visible()? {
        set_visible(app, true);
        ensure_placed(&window);
        window.show()?;
        let _ = app.emit_to("widget", "widget-shown", ());
        emit_mode(app);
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
fn apply_docked(
    window: &WebviewWindow,
    infos: &[MonitorInfo],
    logical: (f64, f64),
    state: &WidgetState,
) {
    let areas = areas_of(infos);
    let rect = window_rect(window);
    let index = rect
        .and_then(|rect| pick_index(rect, &areas))
        .or(if areas.is_empty() { None } else { Some(0) });
    let Some(index) = index else {
        return;
    };
    let fraction = dock_fraction(state, dock_area(infos[index], LOGICAL_SPACE), rect);
    dock_on(window, infos[index], logical, fraction);
}

// Size the window logically (the OS applies the scale of the monitor it is on,
// so a physical size would be scaled by the wrong factor when the window still
// sits on another monitor), then dock flush right with the size it really has.
fn dock_on(window: &WebviewWindow, info: MonitorInfo, logical: (f64, f64), fraction: f64) {
    let requested = physical(logical, info.scale);
    let _ = window.set_size(LogicalSize::new(logical.0, logical.1));
    let place = |size: (u32, u32)| {
        let area = dock_area(info, LOGICAL_SPACE);
        let center = center_of_fraction(fraction, area);
        let point = docked_position(clamp_center(center, size, area), size, area);
        set_position_on(window, point, info.scale);
    };
    let size = actual_size(requested, window.outer_size().ok());
    place(size);
    // Moving may change the window's monitor and so its size: dock again.
    let moved = actual_size(requested, window.outer_size().ok());
    if moved != size {
        place(moved);
    }
}

// Size to dock with: what the window reports, else what was requested.
fn actual_size(requested: (u32, u32), reported: Option<PhysicalSize<u32>>) -> (u32, u32) {
    match reported {
        Some(size) if size.width > 0 && size.height > 0 => (size.width, size.height),
        _ => requested,
    }
}

// What a layout request does, given the current and requested mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transition {
    // Expanded -> Expanded: only resize.
    Resize,
    // Docked -> Expanded: restore the expanded position.
    Restore,
    // Expanded -> Collapsed: capture the expanded spot and dock.
    Collapse,
    // Collapsed/Peek -> Collapsed/Peek: resize and re-dock.
    Redock,
    // Expanded -> Peek is not allowed.
    Ignore,
}

fn transition(previous: WidgetMode, requested: WidgetMode) -> Transition {
    match (previous, requested) {
        (WidgetMode::Expanded, WidgetMode::Expanded) => Transition::Resize,
        (_, WidgetMode::Expanded) => Transition::Restore,
        (WidgetMode::Expanded, WidgetMode::Collapsed) => Transition::Collapse,
        (WidgetMode::Expanded, WidgetMode::Peek) => Transition::Ignore,
        (_, _) => Transition::Redock,
    }
}

// Commands are `async`: sync commands run on the main thread, where blocking on
// the layout lock deadlocks against a worker that holds it and waits for the
// main thread to run a window call.
#[tauri::command]
pub async fn widget_layout(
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
    let _layout = store.lock_layout();
    // A layout change ends any dock drag.
    store.clear_dragging();
    let previous = store.mode();
    let infos = monitor_infos(&window);
    let areas = areas_of(&infos);
    let logical = (width, height);
    if mode == WidgetMode::Expanded {
        if let Ok(mut size) = store.expanded_size.lock() {
            *size = logical;
        }
    } else if mode == WidgetMode::Collapsed {
        // Peek is wider than the tab: it must not overwrite the tab size.
        if let Ok(mut size) = store.collapsed_size.lock() {
            *size = logical;
        }
    }
    match transition(previous, mode) {
        Transition::Ignore => {}
        Transition::Resize => {
            let size = physical(logical, guess_scale(&window));
            window
                .set_size(PhysicalSize::new(size.0, size.1))
                .map_err(|e| e.to_string())?;
        }
        Transition::Restore => {
            let state = store.snapshot();
            let rect = window_rect(&window);
            // Dock centre on the work area the docked window is on.
            let center = rect.and_then(|r| {
                pick_index(r, &areas).map(|i| {
                    let area = dock_area(infos[i], LOGICAL_SPACE);
                    center_of_fraction(dock_fraction(&state, area, Some(r)), area)
                })
            });
            if let (Some(expanded), Some(center)) = (state.position, center) {
                // Pick the monitor for the restored spot, then size with its scale.
                let guess = guess_scale(&window);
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
                // No stored spot: keep the resized window on screen.
                ensure_visible(&window);
            }
            store.set_mode(WidgetMode::Expanded);
            store.update(|state| state.collapsed = false);
        }
        Transition::Collapse => {
            let rect = window_rect(&window).ok_or("widget position unavailable")?;
            let index = pick_index(rect, &areas);
            let scale = index
                .map(|i| infos[i].scale)
                .unwrap_or_else(|| guess_scale(&window));
            // The tab starts on the nearest mark of the screen the window is on.
            let fraction = index
                .map(|i| {
                    snap_fraction(fraction_of_center(
                        rect.y + rect.height / 2,
                        dock_area(infos[i], LOGICAL_SPACE),
                    ))
                })
                .unwrap_or(DEFAULT_DOCK_FRACTION);
            let captured = widget_position(&window);
            store.update(|state| {
                if let Some((point, position_scale)) = captured {
                    state.position = Some(point);
                    state.position_scale = position_scale;
                }
                state.collapsed = true;
                state.dock_fraction = Some(fraction);
                state.dock_scale = Some(scale);
            });
            store.set_mode(WidgetMode::Collapsed);
            apply_docked(&window, &infos, logical, &store.snapshot());
        }
        Transition::Redock => {
            store.set_mode(mode);
            if mode == WidgetMode::Collapsed && !store.snapshot().collapsed {
                store.update(|state| state.collapsed = true);
            }
            apply_docked(&window, &infos, logical, &store.snapshot());
        }
    }
    #[cfg(target_os = "macos")]
    crate::widget_cursor::set_enabled(
        &window,
        store.mode() == WidgetMode::Peek && store.snapshot().visible,
    );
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
pub async fn widget_dock_drag(app: tauri::AppHandle, delta_y: f64) -> Result<(), String> {
    if !delta_y.is_finite() {
        return Ok(());
    }
    let window = widget_window(&app)?;
    let store = widget_store(&app)?;
    let _layout = store.lock_layout();
    if store.mode() == WidgetMode::Expanded {
        return Ok(());
    }
    store.mark_dragging();
    let Some(rect) = window_rect(&window) else {
        return Ok(());
    };
    let infos = monitor_infos(&window);
    let areas = areas_of(&infos);
    let Some(index) = pick_index(rect, &areas) else {
        return Ok(());
    };
    let area = dock_area(infos[index], LOGICAL_SPACE);
    let scale = infos[index].scale;
    let size = (rect.width as u32, rect.height as u32);
    // Track and display the unsnapped fraction until the drag finishes.
    let raw = store
        .drag_fraction()
        .unwrap_or_else(|| dock_fraction(&store.snapshot(), area, Some(rect)));
    let raw = (raw - delta_y * scale / area.height as f64).clamp(0.0, 1.0);
    store.set_drag_fraction(raw);
    store.update_memory(|state| {
        state.dock_scale = Some(scale);
    });
    let center = clamp_center(center_of_fraction(raw, area), size, area);
    let point = docked_position(center, size, area);
    let _ = window.set_position(PhysicalPosition::new(point.x, point.y));
    Ok(())
}

#[tauri::command]
pub async fn widget_dock_end(app: tauri::AppHandle) -> Result<(), String> {
    let store = widget_store(&app)?;
    let _layout = store.lock_layout();
    store.clear_dragging();
    if store.mode() != WidgetMode::Expanded {
        if let Some(window) = app.get_webview_window("widget") {
            place_locked(&window, Some(&store));
        }
        store.persist();
    }
    Ok(())
}

#[tauri::command]
pub async fn widget_mode(app: tauri::AppHandle) -> WidgetMode {
    current_mode(&app)
}

// Move the widget to the same relative spot on `target`, the work area under
// the cursor.
fn follow_to(window: &WebviewWindow, store: &StoredState, infos: &[MonitorInfo], target: usize) {
    let _layout = store.lock_layout();
    // Re-check under the lock: a layout change or drag may have started.
    if store.is_dragging() {
        return;
    }
    let areas = areas_of(infos);
    let Some(rect) = window_rect(window) else {
        return;
    };
    let Some(from_index) = window_monitor(rect, guess_scale(window), infos, LOGICAL_SPACE) else {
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
        // Size with the target scale first, then map using the actual size.
        let _ = window.set_size(LogicalSize::new(expanded_size.0, expanded_size.1));
        let new_size = window
            .outer_size()
            .ok()
            .filter(|s| s.width > 0 && s.height > 0)
            .map(|s| (i64::from(s.width), i64::from(s.height)))
            .unwrap_or(new_size);
        let point = map_relative(current, size, from.area, to.area, new_size);
        set_position_on(window, point, to.scale);
        // The OS may adjust the spot; store what the window actually got.
        let point = window_rect(window)
            .map(|r| Point {
                x: to_i32(r.x),
                y: to_i32(r.y),
            })
            .unwrap_or(point);
        #[cfg(target_os = "macos")]
        let scale = Some(to.scale);
        #[cfg(not(target_os = "macos"))]
        let scale = None;
        store.update(|s| {
            s.position = Some(point);
            s.position_scale = scale;
        });
    } else {
        // Keep the same mark of the screen height on the target work area.
        let fraction = dock_fraction(&state, dock_area(from, LOGICAL_SPACE), Some(rect));
        // Size with the target scale, then dock with the size actually applied.
        let logical = if mode == WidgetMode::Collapsed {
            store
                .collapsed_size
                .lock()
                .map(|s| *s)
                .unwrap_or(PLACEHOLDER_COLLAPSED)
        } else {
            // Peek: keep the current logical size.
            (
                rect.width as f64 / from.scale,
                rect.height as f64 / from.scale,
            )
        };
        dock_on(window, to, logical, fraction);
        let position = state.position.map(|p| map_stored(p, state.position_scale));
        store.update(|s| {
            s.dock_fraction = Some(fraction);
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
    let mut cache: Option<(Vec<MonitorInfo>, Instant)> = None;
    let mut interval = POLL_INTERVAL;
    loop {
        std::thread::sleep(interval);
        let Some(window) = app.get_webview_window("widget") else {
            break;
        };
        let Some(store) = app.try_state::<StoredState>() else {
            continue;
        };
        if !window.is_visible().unwrap_or(false) {
            inside = false;
            candidate = None;
            interval = HIDDEN_POLL_INTERVAL;
            continue;
        }
        interval = POLL_INTERVAL;
        let (Ok(cursor), Some(rect)) = (app.cursor_position(), window_rect(&window)) else {
            continue;
        };
        // Enumerating monitors is costly: reuse the list for a while.
        if cache
            .as_ref()
            .is_none_or(|(_, at)| at.elapsed() >= MONITOR_CACHE_TTL)
        {
            cache = Some((monitor_infos(&window), Instant::now()));
        }
        let Some((infos, _)) = cache.as_ref() else {
            continue;
        };
        let cursor_scale = if LOGICAL_SPACE {
            app.primary_monitor()
                .ok()
                .flatten()
                .map(|m| m.scale_factor())
                .filter(|s| s.is_finite() && *s > 0.0)
                .unwrap_or(1.0)
        } else {
            1.0
        };
        let window_scale = guess_scale(&window);
        let (cx, cy) = cursor_in_space((cursor.x, cursor.y), cursor_scale, LOGICAL_SPACE);
        let (rx, ry, rw, rh) = scaled(rect, window_scale, LOGICAL_SPACE);
        let over_widget = cx >= rx && cy >= ry && cx < rx + rw && cy < ry + rh;
        let mode = store.mode();
        if mode == WidgetMode::Expanded {
            inside = false;
        } else if over_widget != inside {
            inside = over_widget;
            let _ = app.emit_to(
                "widget",
                "widget-hover",
                serde_json::json!({ "inside": inside }),
            );
        }
        if !FOLLOW_ACTIVE_SCREEN.load(Ordering::Relaxed) || store.is_dragging() || over_widget {
            candidate = None;
            continue;
        }
        let current = window_monitor(rect, window_scale, infos, LOGICAL_SPACE);
        let Some(target) = monitor_at((cursor.x, cursor.y), cursor_scale, infos, LOGICAL_SPACE)
        else {
            continue;
        };
        if current == Some(target) {
            candidate = None;
            continue;
        }
        match candidate {
            Some((area, since)) if area == infos[target].area => {
                if since.elapsed() >= FOLLOW_DEBOUNCE {
                    let infos = infos.clone();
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
            y: i64::from(p.y),
            width: i64::from(size.0),
            height: i64::from(size.1),
        });
        let index = anchor
            .and_then(|rect| pick_index(rect, &areas))
            .or(if areas.is_empty() { None } else { Some(0) });
        let has_dock = state.dock_fraction.is_some() || state.dock_center_y.is_some();
        if let (Some(index), true) = (index, has_dock) {
            let info = infos[index];
            dock_on(
                window,
                info,
                PLACEHOLDER_COLLAPSED,
                dock_fraction(&state, dock_area(info, LOGICAL_SPACE), None),
            );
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
    if background {
        set_visible(app, true);
        ensure_placed(window);
        window.show()?;
        let _ = app.emit_to("widget", "widget-shown", ());
    }
    let saver = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(SAVE_INTERVAL);
        let Some(window) = saver.get_webview_window("widget") else {
            break;
        };
        let Some(store) = saver.try_state::<StoredState>() else {
            continue;
        };
        // One tick under the layout lock: the mode cannot change between the
        // placement and the position save.
        let _layout = store.lock_layout();
        if !window.is_visible().unwrap_or(false) {
            continue;
        }
        place_locked(&window, Some(&store));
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
    fn mac_docked_area_reaches_screen_bottom_and_clamps() {
        let info = MonitorInfo {
            area: area(0, 25, 1440, 775),
            bounds: area(0, 0, 1440, 900),
            scale: 1.0,
        };
        let dock = dock_area(info, true);
        assert_eq!(dock, area(0, 25, 1440, 875));
        assert_eq!(dock_area(info, false), info.area);
        assert_eq!(
            docked_position(center_of_fraction(0.1, dock), (30, 100), dock).y,
            762
        );
        assert_eq!(
            docked_position(center_of_fraction(0.0, dock), (30, 100), dock).y,
            800
        );
        assert_eq!(
            docked_position(center_of_fraction(1.0, dock), (30, 100), dock).y,
            25
        );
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
            restore_position(expanded, (194, 100), 1000, &areas),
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
    }

    #[test]
    fn physical_rounds_and_has_minimum_one() {
        assert_eq!(physical((30.0, 100.0), 1.5), (45, 150));
        assert_eq!(physical((10.4, 10.5), 1.0), (10, 11));
        assert_eq!(physical((0.0, 0.1), 1.0), (1, 1));
    }

    #[test]
    fn docks_tab_flush_right_on_retina() {
        // 30x62 logical tab at scale 2 on a 2880 px wide work area.
        let size = physical((30.0, 62.0), 2.0);
        assert_eq!(size, (60, 124));
        let a = area(0, 50, 2880, 1700);
        assert_eq!(docked_position(900, size, a), Point { x: 2820, y: 838 });
        // A window wider than requested still ends at the right edge.
        let wide = actual_size(size, Some(PhysicalSize::new(388, 124)));
        assert_eq!(wide, (388, 124));
        assert_eq!(docked_position(900, wide, a).x, 2880 - 388);
        assert_eq!(actual_size(size, None), size);
        assert_eq!(actual_size(size, Some(PhysicalSize::new(0, 0))), size);
    }

    #[test]
    fn peek_docks_flush_right_with_strip_and_clamps_drag() {
        // Peek is 204 logical wide (card 194 + 10 px strip); at scale 2 that is 408.
        let size = physical((204.0, 100.0), 2.0);
        assert_eq!(size, (408, 200));
        let a = area(0, 50, 2880, 1700);
        assert_eq!(docked_position(900, size, a), Point { x: 2472, y: 800 });
        // Dragging past either edge keeps the window inside the work area.
        assert_eq!(clamp_center(-9999, size, a), 150);
        assert_eq!(clamp_center(9999, size, a), 1650);
        // Peek drags move the dock centre exactly like collapsed ones.
        assert_ne!(
            transition(WidgetMode::Peek, WidgetMode::Peek),
            Transition::Ignore
        );
        assert_eq!(
            transition(WidgetMode::Peek, WidgetMode::Peek),
            Transition::Redock
        );
    }

    #[test]
    fn fraction_handles_empty_span_and_clamps() {
        assert_eq!(fraction(50, 0, 0), 0.0);
        assert_eq!(fraction(50, 0, -10), 0.0);
        assert_eq!(fraction(-5, 0, 100), 0.0);
        assert_eq!(fraction(500, 0, 100), 1.0);
        assert_eq!(fraction(25, 0, 100), 0.25);
    }

    #[test]
    fn clamp_center_taller_than_area_and_odd_heights() {
        let small = area(0, 10, 100, 50);
        // Window taller than the area: low bound wins, no panic.
        assert_eq!(clamp_center(0, (30, 200), small), 110);
        assert_eq!(clamp_center(9999, (30, 200), small), 110);
        // Odd height: centre = top + height / 2 (integer division).
        let a = area(0, 0, 100, 200);
        assert_eq!(clamp_center(0, (30, 51), a), 25);
        assert_eq!(clamp_center(9999, (30, 51), a), 174);
    }

    #[test]
    fn snaps_dock_fraction_to_five_percent_marks() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(close(snap_fraction(0.0), 0.0));
        assert!(close(snap_fraction(0.23), 0.25));
        assert!(close(snap_fraction(0.37), 0.35));
        assert!(close(snap_fraction(0.2), 0.2));
        assert_eq!(snap_fraction(-0.1), 0.0);
        assert_eq!(snap_fraction(1.2), 1.0);
    }

    #[test]
    fn dock_drag_keeps_fraction_continuous_until_end() {
        let dir = tempfile::tempdir().unwrap();
        let store = StoredState::new(dir.path().join("w.json"), WidgetState::default());
        store.mark_dragging();
        store.set_drag_fraction(0.23);
        let area = area(0, 0, 1000, 1000);
        assert_eq!(
            center_of_fraction(store.drag_fraction().unwrap(), area),
            770
        );
        assert_eq!(store.snapshot().dock_fraction, None);

        store.clear_dragging();
        store.persist();
        assert_eq!(store.drag_fraction(), None);
        assert_eq!(store.snapshot().dock_fraction, Some(0.25));
        let saved: WidgetState =
            serde_json::from_slice(&std::fs::read(&store.path).unwrap()).unwrap();
        assert_eq!(saved.dock_fraction, Some(0.25));
    }

    #[test]
    fn dock_fraction_counts_from_bottom_of_work_area() {
        let a = area(0, 100, 1000, 800);
        // 20% from the bottom of an 800 px high area starting at y = 100.
        assert_eq!(center_of_fraction(0.2, a), 100 + 800 - 160);
        assert_eq!(center_of_fraction(0.0, a), 900);
        assert_eq!(center_of_fraction(1.0, a), 100);
        assert_eq!(fraction_of_center(740, a), 0.2);
        // Out-of-range input clamps.
        assert_eq!(center_of_fraction(2.0, a), 100);
        assert_eq!(fraction_of_center(5000, a), 0.0);
    }

    #[test]
    fn same_fraction_lands_at_same_height_on_every_screen() {
        let small = area(0, 0, 1000, 1000);
        let big = area(-1920, 40, 1920, 1500);
        // The mark is the same share of each screen, not the same pixel row.
        assert_eq!(center_of_fraction(0.2, small), 800);
        assert_eq!(center_of_fraction(0.2, big), 40 + 1500 - 300);
    }

    #[test]
    fn dock_fraction_falls_back_to_legacy_pixel_centre_then_window() {
        let a = area(0, 0, 1000, 1000);
        let mut state = WidgetState::default();
        assert_eq!(dock_fraction(&state, a, None), DEFAULT_DOCK_FRACTION);
        state.dock_center_y = Some(800);
        assert_eq!(dock_fraction(&state, a, None), 0.2);
        // A stored fraction wins over the legacy pixel value.
        state.dock_fraction = Some(0.6);
        assert_eq!(dock_fraction(&state, a, None), 0.6);
    }

    #[test]
    fn pick_index_zero_overlap_ties_are_deterministic() {
        let areas = [area(0, 0, 100, 100), area(300, 0, 100, 100)];
        // Equidistant (100 px from each): the last one wins.
        assert_eq!(pick_index(area(200, 0, 0, 100), &areas), Some(1));
        // Strictly nearer wins.
        assert_eq!(pick_index(area(150, 0, 10, 100), &areas), Some(0));
        // Empty areas are ignored.
        assert_eq!(pick_index(area(0, 0, 10, 10), &[area(0, 0, 0, 0)]), None);
    }

    #[test]
    fn restore_position_with_mixed_scale_areas() {
        // Retina (physical 2x) left, 1x right.
        let areas = [area(0, 0, 2880, 1800), area(2880, 0, 1920, 1080)];
        let expanded = Point { x: 3000, y: 100 };
        // 1x size on the 1x monitor, centre near the bottom stays inside it.
        assert_eq!(
            restore_position(expanded, (194, 100), 1000, &areas),
            Some(Point { x: 3000, y: 950 })
        );
        // 2x size at the same spot stays on the 1x monitor (largest overlap).
        assert_eq!(
            restore_position(expanded, (388, 200), 200, &areas),
            Some(Point { x: 3000, y: 100 })
        );
    }

    #[test]
    fn update_memory_changes_state_without_writing() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("widget-state.json");
        let store = StoredState::new(path.clone(), WidgetState::default());
        store.update_memory(|state| state.dock_center_y = Some(42));
        assert_eq!(store.snapshot().dock_center_y, Some(42));
        assert!(!path.exists());
        store.persist();
        assert!(path.exists());
    }

    #[test]
    fn failed_write_keeps_memory_state() {
        let directory = tempfile::tempdir().unwrap();
        let blocker = directory.path().join("file");
        std::fs::write(&blocker, b"x").unwrap();
        // Parent is a file, so the write fails.
        let store = StoredState::new(blocker.join("state.json"), WidgetState::default());
        store.update(|state| state.visible = true);
        assert!(store.snapshot().visible);
    }

    #[test]
    fn legacy_collapsed_state_without_dock_center() {
        let restored: WidgetState =
            serde_json::from_str(r#"{"visible":true,"collapsed":true,"position":{"x":10,"y":20}}"#)
                .unwrap();
        assert!(restored.collapsed);
        assert_eq!(restored.dock_center_y, None);
        let store = StoredState::new(PathBuf::new(), restored);
        assert_eq!(store.mode(), WidgetMode::Collapsed);
        assert_eq!(store.snapshot().dock_center_y, None);
    }

    fn mac_layout() -> Vec<MonitorInfo> {
        let m = |bounds, area, scale| MonitorInfo {
            area,
            bounds,
            scale,
        };
        vec![
            m(area(0, 0, 3600, 2338), area(0, 78, 3600, 2260), 2.0),
            m(
                area(-2560, -546, 2560, 1440),
                area(-2560, -516, 2560, 1410),
                1.0,
            ),
            m(
                area(-4000, -1063, 1440, 2560),
                area(-4000, -1033, 1440, 2530),
                1.0,
            ),
        ]
    }

    // tao macOS cursor: logical point * primary (2.0) scale.
    fn mac_cursor(lx: f64, ly: f64) -> (f64, f64) {
        (lx * 2.0, ly * 2.0)
    }

    #[test]
    fn monitor_at_mixed_dpi_macos_layout() {
        let infos = mac_layout();
        let at = |lx, ly| monitor_at(mac_cursor(lx, ly), 2.0, &infos, true);
        assert_eq!(at(900.0, 500.0), Some(0));
        assert_eq!(at(0.0, 0.0), Some(0));
        assert_eq!(at(1799.0, 1168.0), Some(0));
        // On B; physical compare would say C (-3000) or A.
        assert_eq!(at(-1500.0, -200.0), Some(1));
        assert_eq!(at(-2500.0, 100.0), Some(1));
        assert_eq!(at(-1.0, 100.0), Some(1));
        assert_eq!(at(-2560.0, 100.0), Some(1));
        assert_eq!(at(-2561.0, 100.0), Some(2));
        assert_eq!(at(-3000.0, 500.0), Some(2));
        assert_eq!(at(-4000.0, -1063.0), Some(2));
        // Gap below B, right of C: nearest wins.
        assert_eq!(at(-2000.0, 1200.0), Some(1));
        assert_eq!(at(-9000.0, 0.0), Some(2));
        assert_eq!(monitor_at((0.0, 0.0), 2.0, &[], true), None);
    }

    #[test]
    fn monitor_at_physical_space_is_unscaled() {
        let infos = vec![
            MonitorInfo {
                area: area(0, 0, 1000, 1000),
                bounds: area(0, 0, 1000, 1000),
                scale: 1.0,
            },
            MonitorInfo {
                area: area(1000, 0, 1000, 1000),
                bounds: area(1000, 0, 1000, 1000),
                scale: 2.0,
            },
        ];
        assert_eq!(monitor_at((999.0, 5.0), 1.0, &infos, false), Some(0));
        assert_eq!(monitor_at((1000.0, 5.0), 1.0, &infos, false), Some(1));
        assert_eq!(monitor_at((9000.0, 5.0), 1.0, &infos, false), Some(1));
    }

    #[test]
    fn window_monitor_uses_window_scale_on_macos() {
        let infos = mac_layout();
        // Widget on A: physical = logical * 2.
        assert_eq!(
            window_monitor(area(3000, 500, 60, 200), 2.0, &infos, true),
            Some(0)
        );
        // Widget on B (scale 1): physical = logical.
        assert_eq!(
            window_monitor(area(-300, 100, 194, 100), 1.0, &infos, true),
            Some(1)
        );
        // Widget on C.
        assert_eq!(
            window_monitor(area(-2700, 100, 194, 100), 1.0, &infos, true),
            Some(2)
        );
    }

    #[test]
    fn transitions_cover_collapse_peek_expand_restore() {
        use WidgetMode::*;
        assert_eq!(transition(Expanded, Expanded), Transition::Resize);
        assert_eq!(transition(Expanded, Collapsed), Transition::Collapse);
        assert_eq!(transition(Expanded, Peek), Transition::Ignore);
        assert_eq!(transition(Collapsed, Peek), Transition::Redock);
        assert_eq!(transition(Peek, Collapsed), Transition::Redock);
        assert_eq!(transition(Collapsed, Collapsed), Transition::Redock);
        assert_eq!(transition(Collapsed, Expanded), Transition::Restore);
        assert_eq!(transition(Peek, Expanded), Transition::Restore);
    }

    #[test]
    fn layout_lock_releases_and_blocks_reentry() {
        let dir = tempfile::tempdir().unwrap();
        let store = StoredState::new(dir.path().join("w.json"), WidgetState::default());
        drop(store.lock_layout());
        let first = store.lock_layout();
        assert!(store.try_lock_layout().is_none());
        let again = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = store.lock_layout();
        }));
        assert!(again.is_err(), "re-entrant lock must panic, not deadlock");
        drop(first);
        assert!(store.try_lock_layout().is_some());
    }

    #[test]
    fn drag_flag_goes_stale() {
        let store = StoredState::new(PathBuf::new(), WidgetState::default());
        assert!(!store.is_dragging());
        store.mark_dragging();
        assert!(store.is_dragging());
        store.clear_dragging();
        assert!(!store.is_dragging());
        *store.drag_at.lock().unwrap() =
            Some(Instant::now() - DRAG_STALE - Duration::from_millis(1));
        assert!(!store.is_dragging());
    }
}
