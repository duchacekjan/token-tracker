use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{LogicalPosition, Manager, WebviewWindow};

#[derive(Debug, Deserialize, Serialize)]
struct Placement {
    monitor_name: Option<String>,
    monitor_x: f64,
    monitor_y: f64,
    offset_x: f64,
    offset_y: f64,
}

fn path(app: &tauri::AppHandle) -> Option<PathBuf> {
    Some(
        app.path()
            .app_config_dir()
            .ok()?
            .join("dashboard-placement.json"),
    )
}

fn monitor_origin(monitor: &tauri::Monitor) -> (f64, f64) {
    let scale = monitor.scale_factor();
    (
        f64::from(monitor.position().x) / scale,
        f64::from(monitor.position().y) / scale,
    )
}

fn select_monitor<'a>(
    placement: &Placement,
    monitors: &'a [tauri::Monitor],
) -> Option<&'a tauri::Monitor> {
    let same_name = |monitor: &&tauri::Monitor| monitor.name() == placement.monitor_name.as_ref();
    if let Some(monitor) = monitors.iter().filter(same_name).find(|monitor| {
        let (x, y) = monitor_origin(monitor);
        (x - placement.monitor_x).abs() < 1.0 && (y - placement.monitor_y).abs() < 1.0
    }) {
        return Some(monitor);
    }
    // A named monitor can move in the arrangement. Avoid choosing arbitrarily
    // when several displays have the same name or the saved display is absent.
    placement.monitor_name.as_ref()?;
    let mut matching = monitors.iter().filter(same_name);
    let monitor = matching.next()?;
    matching.next().is_none().then_some(monitor)
}

fn visible_coordinate(position: f64, start: f64, available: f64, window_size: f64) -> f64 {
    position.clamp(start, (start + available - window_size).max(start))
}

pub(crate) fn capture(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(false) {
        return;
    }
    let (Ok(Some(monitor)), Ok(position), Ok(scale), Some(path)) = (
        window.current_monitor(),
        window.outer_position(),
        window.scale_factor(),
        path(app),
    ) else {
        return;
    };
    if !scale.is_finite()
        || scale <= 0.0
        || !monitor.scale_factor().is_finite()
        || monitor.scale_factor() <= 0.0
    {
        return;
    }
    let (monitor_x, monitor_y) = monitor_origin(&monitor);
    let placement = Placement {
        monitor_name: monitor.name().cloned(),
        monitor_x,
        monitor_y,
        offset_x: f64::from(position.x) / scale - monitor_x,
        offset_y: f64::from(position.y) / scale - monitor_y,
    };
    let result = (|| -> anyhow::Result<()> {
        let parent = path
            .parent()
            .ok_or_else(|| anyhow::anyhow!("missing state directory"))?;
        std::fs::create_dir_all(parent)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer(&mut temporary, &placement)?;
        temporary.persist(&path)?;
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("Unable to save dashboard placement: {error}");
    }
}

pub(crate) fn restore(window: &WebviewWindow) {
    let Some(path) = path(window.app_handle()) else {
        return;
    };
    let Some(placement) = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Placement>(&bytes).ok())
    else {
        return;
    };
    if ![
        placement.monitor_x,
        placement.monitor_y,
        placement.offset_x,
        placement.offset_y,
    ]
    .iter()
    .all(|n| n.is_finite())
    {
        return;
    }
    let Ok(monitors) = window.available_monitors() else {
        return;
    };
    let Some(monitor) = select_monitor(&placement, &monitors) else {
        return;
    };
    let scale = monitor.scale_factor();
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let (origin_x, origin_y) = monitor_origin(monitor);
    let work = monitor.work_area();
    let left = f64::from(work.position.x) / scale;
    let top = f64::from(work.position.y) / scale;
    let width = f64::from(work.size.width) / scale;
    let height = f64::from(work.size.height) / scale;
    let (window_width, window_height) = window
        .outer_size()
        .ok()
        .zip(window.scale_factor().ok())
        .filter(|(_, s)| s.is_finite() && *s > 0.0)
        .map(|(size, s)| (f64::from(size.width) / s, f64::from(size.height) / s))
        .unwrap_or((0.0, 0.0));
    let x = visible_coordinate(origin_x + placement.offset_x, left, width, window_width);
    let y = visible_coordinate(origin_y + placement.offset_y, top, height, window_height);
    let _ = window.set_position(LogicalPosition::new(x, y));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_position_stays_inside_target_work_area() {
        assert_eq!(visible_coordinate(2100.0, 1920.0, 1440.0, 1100.0), 2100.0);
        assert_eq!(visible_coordinate(3500.0, 1920.0, 1440.0, 1100.0), 2260.0);
        assert_eq!(
            visible_coordinate(-1400.0, -1280.0, 1280.0, 1500.0),
            -1280.0
        );
    }
}
