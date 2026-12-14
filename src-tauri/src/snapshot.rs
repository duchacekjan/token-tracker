use crate::{
    discovery::Settings,
    model::{SessionSummary, Source},
    quota::QuotaResponse,
};
use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, Utc};
use serde_json::{json, Value};

fn bounds(today: NaiveDate, anchor: u32) -> [(&'static str, NaiveDate, NaiveDate); 4] {
    let month = today.with_day(1).unwrap();
    let week = today - Days::new(today.weekday().num_days_from_monday() as u64);
    let start = |m: NaiveDate| {
        m.with_day(anchor)
            .unwrap_or_else(|| (m + Months::new(1)).pred_opt().unwrap())
    };
    let cycle = if today < start(month) {
        month - Months::new(1)
    } else {
        month
    };
    [
        ("Today", today, today),
        ("Week", week, week + Days::new(6)),
        ("Month", month, (month + Months::new(1)).pred_opt().unwrap()),
        (
            "Billing",
            start(cycle),
            start(cycle + Months::new(1)).pred_opt().unwrap(),
        ),
    ]
}

fn usage(
    sessions: Option<&[SessionSummary]>,
    id: Source,
    now: DateTime<Utc>,
    anchor: u32,
) -> Value {
    let mut periods = json!({});
    for (name, from, to) in bounds(now.with_timezone(&Local).date_naive(), anchor) {
        let mut tokens = 0;
        let mut cost = 0.;
        let mut missing = false;
        let mut known = false;
        if let Some(rows) = sessions {
            for row in rows.iter().filter(|r| {
                r.source == id
                    && r.started_at
                        .is_some_and(|t| t <= now && t.with_timezone(&Local).date_naive() >= from)
            }) {
                tokens += row.usage.total();
                if let Some(price) = row.cost_usd {
                    known = true;
                    cost += price;
                }
                missing |= row.cost_usd.is_none() || !row.unpriced_models.is_empty();
            }
        }
        let coverage = match (sessions.is_some(), missing, known) {
            (false, _, _) | (_, true, false) => "unknown",
            (_, true, true) => "partial",
            _ => "full",
        };
        periods[name] = json!({"from":from,"to":to,"tokens":sessions.map(|_|tokens),"cost":(coverage!="unknown").then_some(cost),"coverage":coverage});
    }
    periods
}

pub fn build(
    settings: &Settings,
    q: &QuotaResponse,
    observed: DateTime<Utc>,
    sessions: Option<&[SessionSummary]>,
    previous: &Value,
    now: DateTime<Utc>,
) -> Value {
    let mut rows = vec![];
    for &id in &settings.widget_harnesses {
        let mut windows: Vec<_> = q
            .windows
            .iter()
            .filter(|w| w.harness == id && matches!(w.label.as_str(), "Weekly" | "Session"))
            .map(|w| json!({"label":w.label,"usedPercent":w.used_percent,"resetsAt":w.resets_at}))
            .collect();
        let old = previous["rows"]
            .as_array()
            .and_then(|rows| rows.iter().find(|r| r["id"] == json!(id)));
        let mut last = json!(observed);
        let mut status = "live";
        if windows.is_empty() {
            let auth = q.auth_required.contains(&id);
            // Match Widget.hasContent on first display, retaining previous values on failure.
            let desktop_auth = id == Source::Claude
                && auth
                && (q.claude_desktop_only || q.refreshable_auth.contains(&id));
            if !desktop_auth
                && !q.credentials_found.contains(&id)
                && !(id == Source::Antigravity && !q.antigravity_cli_available)
                && old.is_none()
            {
                continue;
            }
            last = old.map(|r| r["last"].clone()).unwrap_or_default();
            windows = old
                .and_then(|r| r["windows"].as_array())
                .cloned()
                .unwrap_or_default();
            status = if auth {
                "auth"
            } else if windows.is_empty() {
                "empty"
            } else {
                "stale"
            };
        }
        let a = &settings.billing_cycle_starts;
        let anchor = match id {
            Source::Claude => a.claude,
            Source::Codex => a.codex,
            Source::Gemini => a.gemini,
            Source::Antigravity => a.antigravity,
        };
        rows.push(json!({"id":id,"windows":windows,"last":last,"status":status,"usage":usage(sessions,id,now,anchor.map_or(1,|d|d.day()))}));
    }
    json!({"version":1,"updated":now,"remaining":settings.widget_show_remaining,"thresholds":settings.widget_thresholds,"rows":rows})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inclusive_dates() {
        let date = |s: &str| s.parse::<NaiveDate>().unwrap();
        let b = bounds(date("2026-12-13"), 9);
        assert_eq!(b[3], ("Billing", date("2026-12-09"), date("2027-01-08")));
        assert_eq!(b[1], ("Week", date("2026-12-07"), date("2026-12-13")));
        assert_eq!(
            bounds(date("2024-02-29"), 31)[3],
            ("Billing", date("2024-02-29"), date("2024-03-30"))
        );
    }
    #[test]
    fn local_rollovers_use_calendar_days() {
        use chrono::TimeZone;
        for (year, month, day) in [(2026, 3, 8), (2026, 11, 1), (2026, 6, 1)] {
            let midnight = Local
                .with_ymd_and_hms(year, month, day, 0, 0, 0)
                .single()
                .unwrap();
            let yesterday = (midnight - chrono::Duration::seconds(1)).date_naive();
            let today = midnight.date_naive();
            assert_eq!(
                bounds(yesterday, 1)[0].2.succ_opt(),
                Some(bounds(today, 1)[0].1)
            );
            let week = bounds(today, 1)[1];
            assert_eq!((week.2 - week.1).num_days(), 6);
            if day == 1 {
                assert_eq!(bounds(today, 1)[2].1, today);
            }
        }
    }

    #[test]
    fn absent_is_not_zero() {
        let now = Utc::now();
        assert_eq!(
            usage(Some(&[]), Source::Claude, now, 1)["Today"]["tokens"],
            0
        );
        assert!(usage(None, Source::Claude, now, 1)["Today"]["tokens"].is_null());
    }

    #[test]
    fn visibility_failures_and_sanitization() {
        use crate::quota::QuotaWindow;
        let now = Utc::now();
        let mut settings = Settings {
            widget_harnesses: vec![Source::Claude, Source::Codex],
            ..Default::default()
        };
        let mut q = QuotaResponse {
            windows: [Source::Claude, Source::Codex]
                .map(|harness| QuotaWindow {
                    harness,
                    label: "Session".to_string(),
                    detail: Some("private".to_string()),
                    used_percent: 44.,
                    resets_at: None,
                })
                .to_vec(),
            auth_required: vec![],
            credentials_found: vec![],
            refreshable_auth: vec![],
            antigravity_cli_available: false,
            claude_desktop_only: false,
        };
        let first = build(&settings, &q, now, None, &Value::Null, now);
        assert!(!first.to_string().contains("private"));
        assert!(first["rows"][0]["windows"][0]["resetsAt"].is_null());
        q.windows.remove(0);
        let later = now + chrono::Duration::minutes(1);
        let next = build(&settings, &q, later, None, &first, later);
        assert_eq!(next["rows"][0]["status"], "stale");
        assert_eq!(next["rows"][0]["last"], json!(now));
        assert_eq!(next["rows"][1]["last"], json!(later));
        q.auth_required.push(Source::Claude);
        let fresh = build(&settings, &q, later, None, &Value::Null, later);
        assert_eq!(fresh["rows"][0]["id"], "codex");
        q.claude_desktop_only = true;
        let desktop = build(&settings, &q, later, None, &Value::Null, later);
        assert_eq!(desktop["rows"][0]["status"], "auth");
        settings.widget_harnesses.pop();
        let auth = build(&settings, &q, later, None, &next, later);
        assert_eq!(auth["rows"][0]["status"], "auth");
        assert_eq!(auth["rows"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn mixed_prices_and_future_sessions() {
        let now = Utc::now();
        let row:SessionSummary=serde_json::from_value(json!({
            "source":"claude","id":"private","filePath":"private","models":[],"startedAt":now,
            "usage":{"input":1,"output":2,"cacheRead":3,"cacheCreation":4,"reasoning":2},
            "costUsd":1.25,"unpricedModels":[],"turnCount":1,"subagentCount":0,"logDeleted":false,"transcripts":[]
        })).unwrap();
        let mut missing = row.clone();
        missing.cost_usd = None;
        let mut future = row.clone();
        future.started_at = Some(now + chrono::Duration::seconds(1));
        let totals = usage(Some(&[row, missing, future]), Source::Claude, now, 1);
        assert_eq!(totals["Today"]["tokens"], 20);
        assert_eq!(totals["Today"]["cost"], 1.25);
        assert_eq!(totals["Today"]["coverage"], "partial");
        assert_eq!(totals["Month"], totals["Billing"]);
    }
}
