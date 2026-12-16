//! LAN-only display. Only the desktop command can create invitations or approve devices.
use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, Method, StatusCode as Code},
    middleware::{self, Next},
    response::{
        sse::{Event, KeepAlive},
        IntoResponse, Response, Sse,
    },
    routing::{get, post},
    Json, Router,
};
use axum_server::{tls_rustls::RustlsConfig, Handle};
use rand::{rngs::OsRng, Rng};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    convert::Infallible,
    fs,
    net::{Ipv4Addr, SocketAddr, TcpListener},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::Manager;
use tokio::sync::{oneshot, watch};

const PORT: u16 = 8743;
// Source-only choice. A build serves exactly one transport, with no runtime downgrade.
const USE_HTTPS: bool = false;

fn scheme(https: bool) -> &'static str {
    if https {
        "https"
    } else {
        "http"
    }
}
fn cookie_name(https: bool) -> &'static str {
    if https {
        "__Host-display"
    } else {
        "tt-display-http"
    }
}
fn secret() -> String {
    format!("{:032x}", OsRng.gen::<u128>())
}
fn digest(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data))
}
mod activity;
mod network;
use network::{Lan, Preferences};

fn display_dir(app: &tauri::AppHandle) -> anyhow::Result<PathBuf> {
    Ok(app.path().app_config_dir()?.join(if fixture_mode() {
        "display-fixture"
    } else {
        "display"
    }))
}

struct Invite {
    code: String,
    token: String,
    expires: Instant,
    attempts: u8,
}
impl Invite {
    fn new() -> Self {
        Self {
            code: {
                const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
                let mut code = String::with_capacity(9);
                for i in 0..8 {
                    if i == 4 {
                        code.push('-');
                    }
                    code.push(ALPHABET[OsRng.gen_range(0..ALPHABET.len())] as char);
                }
                code
            },
            token: secret(),
            expires: Instant::now() + Duration::from_secs(60),
            attempts: 5,
        }
    }
    fn accept(&mut self, value: &str) -> bool {
        if self.attempts == 0 || Instant::now() >= self.expires {
            return false;
        }
        self.attempts -= 1;
        if value == self.code || value == self.token {
            self.attempts = 0;
            true
        } else {
            false
        }
    }
}
struct Pending {
    id: String,
    peer: SocketAddr,
    reply: oneshot::Sender<String>,
    expires: Instant,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(untagged)]
enum Device {
    Original(String),
    Named { label: String, name: String },
}
impl Device {
    fn label(&self) -> &str {
        match self {
            Self::Original(label) | Self::Named { label, .. } => label,
        }
    }
    fn name(&self) -> Option<&str> {
        match self {
            Self::Original(_) => None,
            Self::Named { name, .. } => Some(name),
        }
    }
}
#[derive(Default)]
struct Access {
    invite: Option<Invite>,
    pending: Option<Pending>,
    devices: BTreeMap<String, Device>,
}
impl Access {
    fn expire(&mut self) {
        if self
            .invite
            .as_ref()
            .is_some_and(|i| i.attempts == 0 || Instant::now() >= i.expires)
        {
            self.invite = None
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.reply.is_closed() || Instant::now() >= p.expires)
        {
            self.pending = None
        }
    }
    fn save(&self, path: &Path) -> std::io::Result<()> {
        Self::save_devices(path, &self.devices)
    }
    fn save_devices(path: &Path, devices: &BTreeMap<String, Device>) -> std::io::Result<()> {
        let mut tmp = tempfile::NamedTempFile::new_in(path)?;
        serde_json::to_writer(&mut tmp, devices)?;
        tmp.persist(path.join("devices.json"))?;
        Ok(())
    }
    fn rename(&mut self, path: &Path, id: &str, name: Option<&str>) -> Result<(), String> {
        let name = name.ok_or("Device name is required.")?.trim();
        let device = self.devices.get(id).ok_or("Device not found.")?;
        let label = device.label().to_owned();
        let mut devices = self.devices.clone();
        devices.insert(
            id.to_owned(),
            if name.is_empty() {
                Device::Original(label)
            } else {
                Device::Named {
                    label,
                    name: name.to_owned(),
                }
            },
        );
        Self::save_devices(path, &devices).map_err(|e| e.to_string())?;
        self.devices = devices;
        Ok(())
    }
}
// Hidden session ids, persisted so a hidden session stays hidden across restarts.
struct Ignored {
    path: PathBuf,
    ids: Mutex<BTreeSet<String>>,
}
impl Ignored {
    fn load(path: PathBuf) -> Self {
        let ids = fs::read(&path)
            .ok()
            .and_then(|d| serde_json::from_slice::<BTreeSet<String>>(&d).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|id| activity::valid_id(id))
            .collect();
        Self {
            path,
            ids: Mutex::new(ids),
        }
    }
    fn save(&self, ids: &BTreeSet<String>) {
        let write = || -> std::io::Result<()> {
            let dir = self.path.parent().unwrap_or(Path::new("."));
            fs::create_dir_all(dir)?;
            let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
            serde_json::to_writer(&mut tmp, ids)?;
            tmp.persist(&self.path)?;
            Ok(())
        };
        let _ = write();
    }
    fn contains(&self, id: &str) -> bool {
        self.ids.lock().unwrap().contains(id)
    }
    fn count(&self) -> usize {
        self.ids.lock().unwrap().len()
    }
    fn insert(&self, id: &str) {
        let mut ids = self.ids.lock().unwrap();
        if ids.insert(id.to_owned()) {
            self.save(&ids);
        }
    }
    fn clear(&self) {
        let mut ids = self.ids.lock().unwrap();
        if !ids.is_empty() {
            ids.clear();
            self.save(&ids);
        }
    }
    // Keep only ids that still have a hook file, so the list cannot grow forever.
    fn prune(&self, present: &BTreeSet<&str>) {
        let mut ids = self.ids.lock().unwrap();
        let before = ids.len();
        ids.retain(|id| present.contains(id.as_str()));
        if ids.len() != before {
            self.save(&ids);
        }
    }
}
fn ignored_path(app: &tauri::AppHandle) -> anyhow::Result<PathBuf> {
    Ok(app.path().app_config_dir()?.join("ignored-activities.json"))
}
struct Server {
    ignored: Ignored,
    interface: (String, Ipv4Addr, Ipv4Addr),
    dir: PathBuf,
    host: String,
    verified: Mutex<std::time::SystemTime>,
    fingerprint: Option<String>,
    handle: Handle<SocketAddr>,
    access: Mutex<Access>,
    data: watch::Sender<Value>,
    stopped: watch::Sender<bool>,
}
type Shared = Arc<Server>;
#[derive(Default)]
pub struct Remote(tokio::sync::Mutex<Session>, pub tokio::sync::Notify);

struct Running {
    lan: Lan,
    server: Shared,
}
impl Drop for Running {
    fn drop(&mut self) {
        self.server.stop();
    }
}

#[derive(Default)]
struct Session {
    preferences: Preferences,
    running: Option<Running>,
    error: Option<String>,
    lans: Vec<Lan>,
}

impl Session {
    async fn reconcile(&mut self, app: &tauri::AppHandle) -> anyhow::Result<()> {
        self.lans = network::available().await;
        if let Some(active) = &self.running {
            if self.lans.contains(&active.lan) && !*active.server.stopped.borrow() {
                *active.server.verified.lock().unwrap() = std::time::SystemTime::now();
                return Ok(());
            }
            self.running = None;
            self.preferences.preferred.clear();
        }
        let Some(lan) = network::select(
            &self.lans,
            &self.preferences.trusted,
            &self.preferences.preferred,
        )
        .cloned() else {
            return Ok(());
        };
        let server = start(app.clone(), &lan).await?;
        self.running = Some(Running { lan, server });
        Ok(())
    }

    async fn refresh(&mut self, app: &tauri::AppHandle) {
        if let Err(e) = self.reconcile(app).await {
            self.running = None;
            self.error = Some(e.to_string());
        }
    }
}

pub fn initialize(app: &tauri::AppHandle) {
    // A missing or unreadable configuration must never start a listener.
    let preferences = display_dir(app)
        .and_then(|dir| Preferences::load(&dir))
        .unwrap_or_default();
    app.manage(Remote(
        tokio::sync::Mutex::new(Session {
            preferences,
            ..Default::default()
        }),
        Default::default(),
    ));
    tauri::async_runtime::spawn(monitor(app.clone()));
}

async fn monitor(app: tauri::AppHandle) {
    let remote = app.state::<Remote>();
    let mut timer = tokio::time::interval(Duration::from_secs(2));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        timer.tick().await;
        let mut session = remote.0.lock().await;
        if session.preferences.enabled {
            if session.error.is_some() {
                let current = network::available().await;
                if session.lans == current {
                    continue;
                }
                session.error = None;
            }
            session.refresh(&app).await;
        }
    }
}

impl Server {
    fn url(&self) -> String {
        format!("{}://{}", scheme(self.fingerprint.is_some()), self.host)
    }
    fn stop(&self) {
        self.stopped.send_replace(true);
        self.handle.shutdown();
    }
    fn verified(&self) -> bool {
        !*self.stopped.borrow()
            && self
                .verified
                .lock()
                .unwrap()
                .elapsed()
                .is_ok_and(|age| age < Duration::from_secs(5))
    }
    fn authorized(&self, key: &str) -> bool {
        self.verified() && self.access.lock().unwrap().devices.contains_key(key)
    }
    fn allows(&self, peer: Ipv4Addr, headers: &HeaderMap, method: &Method) -> bool {
        let (_, ip, mask) = self.interface;
        let header = |k: &str| headers.get(k).and_then(|v| v.to_str().ok());
        let Some(host) = header("host") else {
            return false;
        };
        if host != self.host {
            return false;
        }
        let origin = format!("{}://{host}", scheme(self.fingerprint.is_some()));
        (peer & mask) == (ip & mask)
            && peer.is_private()
            && (header("origin") == Some(&origin)
                || (!headers.contains_key("origin") && method == Method::GET))
            && (method == Method::GET || header("x-display") == Some("1"))
    }
}

async fn guard(
    State(s): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    req: Request,
    next: Next,
) -> Response {
    let SocketAddr::V4(peer) = addr else {
        return Code::FORBIDDEN.into_response();
    };
    if !s.allows(*peer.ip(), req.headers(), req.method()) || !s.verified() {
        return Code::FORBIDDEN.into_response();
    }
    let mut response = next.run(req).await;
    for (name, value) in [
        ("cache-control", "no-store"),
        ("referrer-policy", "no-referrer"),
        ("x-content-type-options", "nosniff"),
        ("content-security-policy", "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'"),
    ] {
        response.headers_mut().insert(name,value.parse().unwrap());
    }
    response
}
fn key(s: &Server, headers: &HeaderMap) -> Result<String, Code> {
    let prefix = format!("{}=", cookie_name(s.fingerprint.is_some()));
    headers
        .get("cookie")
        .and_then(|h| h.to_str().ok())
        .and_then(|cookies| {
            cookies
                .split(';')
                .find_map(|c| c.trim().strip_prefix(&prefix))
        })
        .map(digest)
        .ok_or(Code::UNAUTHORIZED)
}
async fn pair(
    State(s): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(value): Json<String>,
) -> Result<Response, Code> {
    let (reply, rx) = oneshot::channel();
    {
        let mut a = s.access.lock().unwrap();
        a.expire();
        if !a.invite.as_mut().is_some_and(|i| i.accept(&value)) {
            return Err(Code::FORBIDDEN);
        }
        a.invite = None;
        a.pending = Some(Pending {
            peer,
            id: secret(),
            reply,
            expires: Instant::now() + Duration::from_secs(60),
        });
    }
    let token = tokio::time::timeout(Duration::from_secs(60), rx)
        .await
        .map_err(|_| Code::GONE)?
        .map_err(|_| Code::FORBIDDEN)?;
    Ok((
        [(
            "set-cookie",
            format!(
                "{}={token}; Path=/; Max-Age=31536000{}; HttpOnly; SameSite=Strict",
                cookie_name(s.fingerprint.is_some()),
                if s.fingerprint.is_some() {
                    "; Secure"
                } else {
                    ""
                }
            ),
        )],
        "",
    )
        .into_response())
}
async fn disconnect(State(s): State<Shared>, h: HeaderMap) -> Result<Code, Code> {
    let mut a = s.access.lock().unwrap();
    a.devices.remove(&key(&s, &h)?).ok_or(Code::UNAUTHORIZED)?;
    a.save(&s.dir).map_err(|_| Code::INTERNAL_SERVER_ERROR)?;
    Ok(Code::NO_CONTENT)
}
#[cfg(not(display_assets))]
static FILES: include_dir::Dir = include_dir::Dir::new("", &[]);
#[cfg(display_assets)]
static FILES: include_dir::Dir = include_dir::include_dir!("$CARGO_MANIFEST_DIR/../dist/remote");

// Vite's entry HTML references content-hashed scripts and styles. Include the
// desktop version so an upgrade also refreshes unchanged display assets.
static DISPLAY_BUILD: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let index = FILES
        .get_file("index.html")
        .map(|f| f.contents())
        .unwrap_or_default();
    digest([env!("CARGO_PKG_VERSION").as_bytes(), index].concat())
});

fn client_data(mut value: Value, uri: &axum::http::Uri) -> Value {
    if !uri
        .query()
        .is_some_and(|q| q.split('&').any(|part| part == "activities=1"))
    {
        if let Some(object) = value.as_object_mut() {
            object.remove("activities");
        }
    }
    value
}
async fn snapshot(
    State(s): State<Shared>,
    h: HeaderMap,
    uri: axum::http::Uri,
) -> Result<Response, Code> {
    if !s.authorized(&key(&s, &h)?) {
        return Err(Code::UNAUTHORIZED);
    }
    let value = client_data(s.data.borrow().clone(), &uri);
    Ok(([("x-display-build", DISPLAY_BUILD.as_str())], Json(value)).into_response())
}
async fn ignore_activity(
    State(s): State<Shared>,
    h: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Code, Code> {
    if !s.authorized(&key(&s, &h)?) {
        return Err(Code::UNAUTHORIZED);
    }
    let id = body
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| activity::valid_id(id))
        .ok_or(Code::BAD_REQUEST)?;
    s.ignored.insert(id);
    s.data.send_if_modified(|value| {
        let Some(items) = value.get_mut("activities").and_then(Value::as_array_mut) else {
            return false;
        };
        let before = items.len();
        items.retain(|item| item["id"] != id);
        items.len() != before
    });
    Ok(Code::NO_CONTENT)
}
async fn events(
    State(s): State<Shared>,
    h: HeaderMap,
    uri: axum::http::Uri,
) -> Result<Response, Code> {
    let key = key(&s, &h)?;
    if !s.authorized(&key) {
        return Err(Code::UNAUTHORIZED);
    }
    let mut rx = s.data.subscribe();
    let stream = async_stream::stream! {
    loop{
    if !s.authorized(&key){break}
    let data=client_data(rx.borrow_and_update().clone(), &uri).to_string();
    yield Ok::<_,Infallible>(Event::default().data(data));
    loop{
    tokio::select!{
    _=rx.changed()=>break,
    _=tokio::time::sleep(Duration::from_secs(1))=>if !s.authorized(&key){return}
    }
    }
    }
    };
    Ok(Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response())
}
async fn asset(uri: axum::http::Uri) -> Response {
    let path = match uri.path() {
        "/" => "index.html",
        p => &p[1..],
    };
    let Some(file) = FILES.get_file(path) else {
        return Code::NOT_FOUND.into_response();
    };
    let kind = match path.rsplit('.').next().unwrap() {
        "html" => {
            let Some(html) = file.contents_utf8() else {
                return Code::INTERNAL_SERVER_ERROR.into_response();
            };
            let marker = format!(
                r#"<head><meta name="display-build" content="{}"><meta name="display-version" content="{}">"#,
                DISPLAY_BUILD.as_str(),
                crate::commands::version_label()
            );
            return axum::response::Html(html.replacen("<head>", &marker, 1)).into_response();
        }
        "css" => "text/css",
        "js" => "text/javascript",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "webmanifest" => "application/manifest+json",
        _ => return Code::NOT_FOUND.into_response(),
    };
    ([("content-type", kind)], file.contents()).into_response()
}

async fn prepare_transport(
    dir: &Path,
    name: &str,
    https: bool,
) -> anyhow::Result<(Option<RustlsConfig>, Option<String>)> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    if https {
        let (tls, fingerprint) = identity(dir, name).await?;
        Ok((Some(tls), Some(fingerprint)))
    } else {
        Ok((None, None))
    }
}

type ServerTask = std::pin::Pin<Box<dyn std::future::Future<Output = std::io::Result<()>> + Send>>;

fn serve(
    listener: TcpListener,
    tls: Option<RustlsConfig>,
    handle: Handle<SocketAddr>,
    router: Router,
) -> std::io::Result<ServerTask> {
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    if let Some(config) = tls {
        let server = axum_server::from_tcp_rustls(listener, config)?.handle(handle);
        Ok(Box::pin(server.serve(service)))
    } else {
        let server = axum_server::from_tcp(listener)?.handle(handle);
        Ok(Box::pin(server.serve(service)))
    }
}

// Discard the CA signing key immediately. Persist only this origin's server key.
async fn identity(dir: &Path, name: &str) -> anyhow::Result<(RustlsConfig, String)> {
    use rcgen::{
        BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair,
        KeyUsagePurpose,
    };
    let file = dir.join("identity.json");
    let (root, cert, key): (Vec<u8>, Vec<u8>, Vec<u8>) =
        if file.exists() && file.metadata()?.modified()?.elapsed()?.as_secs() < 350 * 86400 {
            serde_json::from_slice(&fs::read(&file)?)?
        } else {
            let mut ca = CertificateParams::default();
            ca.distinguished_name
                .push(DnType::CommonName, format!("Token Tracker {name}"));
            ca.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
            ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
            let now = time::OffsetDateTime::now_utc();
            ca.not_before = now - time::Duration::days(1);
            ca.not_after = now + time::Duration::days(365);
            let signer = KeyPair::generate()?;
            let root = ca.self_signed(&signer)?;
            let mut leaf = CertificateParams::new(vec![name.to_owned()])?;
            leaf.not_before = now - time::Duration::days(1);
            leaf.not_after = now + time::Duration::days(364);
            leaf.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
            let key = KeyPair::generate()?;
            let cert = leaf.signed_by(&key, &root, &signer)?;
            let bundle = (
                root.der().to_vec(),
                cert.der().to_vec(),
                key.serialize_der(),
            );
            let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
            serde_json::to_writer(&mut tmp, &bundle)?;
            tmp.persist(file)?;
            bundle
        };
    fs::write(dir.join("TokenTracker.cer"), &root)?;
    let _ = rustls::crypto::ring::default_provider().install_default();
    Ok((RustlsConfig::from_der(vec![cert], key).await?, digest(root)))
}

fn fixture_mode() -> bool {
    cfg!(debug_assertions) && std::env::var("TOKEN_TRACKER_DISPLAY_FIXTURE").as_deref() == Ok("1")
}

// Exercise the normal transport, approval, asset and SSE paths without publishing desktop data.
#[cfg(debug_assertions)]
async fn stream_fixture(s: Shared) {
    use crate::{
        model::Source,
        quota::{QuotaResponse, QuotaWindow},
    };
    let mut stop = s.stopped.subscribe();
    let mut percent = 35;
    while !*stop.borrow() {
        if s.data.receiver_count() > 0 {
            let now = chrono::Utc::now();
            let q = QuotaResponse {
                windows: ["Session", "Weekly"]
                    .map(|label| QuotaWindow {
                        harness: Source::Claude,
                        label: label.into(),
                        detail: None,
                        used_percent: if label == "Weekly" {
                            78.
                        } else {
                            percent as f64
                        },
                        resets_at: Some(now + chrono::Duration::hours(2)),
                    })
                    .to_vec(),
                auth_required: vec![],
                credentials_found: vec![],
                refreshable_auth: vec![],
                antigravity_cli_available: true,
                claude_desktop_only: false,
            };
            s.data.send_replace(crate::snapshot::build(
                &Default::default(),
                &q,
                now,
                Some(&[]),
                &Value::Null,
                now,
            ));
            percent = (percent + 1) % 101;
        }
        tokio::select! {
            _=stop.changed()=>break,
            _=tokio::time::sleep(Duration::from_secs(5))=>{}
        }
    }
}

async fn refresh(s: Shared, app: tauri::AppHandle) {
    #[cfg(debug_assertions)]
    if fixture_mode() {
        return stream_fixture(s).await;
    }
    let mut last = None;
    let mut activity_last: Option<Instant> = None;
    let mut day = chrono::Local::now().date_naive();
    let changes = app.state::<Remote>();
    let cache = app.state::<crate::quota::Refresh>();
    let mut stop = s.stopped.subscribe();
    loop {
        if *stop.borrow() {
            break;
        }
        let today = chrono::Local::now().date_naive();
        if day != today {
            day = today;
            last = None;
        }
        let active = s.data.receiver_count() > 0;
        cache
            .active
            .store(active, std::sync::atomic::Ordering::Relaxed);
        if !active {
            last = None;
            activity_last = None;
            s.data.send_replace(Value::Null);
        } else if last.is_none_or(|t: Instant| t.elapsed().as_secs() >= 60) {
            last = Some(Instant::now());
            let ((observed, q), sessions) = tokio::join!(
                crate::quota::shared_windows(&app),
                crate::commands::refresh(&app)
            );
            let Ok(dir) = app.path().app_config_dir() else {
                break;
            };
            let settings = crate::discovery::load_settings(&dir);
            let previous = s.data.borrow().clone();
            let mut value = crate::snapshot::build(
                &settings,
                &q,
                observed,
                sessions.as_deref().ok(),
                &previous,
                chrono::Utc::now(),
            );
            if let Some(activities) = previous.get("activities").and_then(Value::as_array) {
                let visible: Vec<Value> = activities
                    .iter()
                    .filter(|item| !item["id"].as_str().is_some_and(|id| s.ignored.contains(id)))
                    .filter(|item| {
                        value["rows"]
                            .as_array()
                            .is_some_and(|rows| rows.iter().any(|row| row["id"] == item["source"]))
                    })
                    .cloned()
                    .collect();
                value["activities"] = json!(visible);
            }
            s.data.send_replace(value);
            activity_last = None;
        }
        if active && activity_last.is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) {
            activity_last = Some(Instant::now());
            if let Ok((activities, stems)) = tokio::task::spawn_blocking(activity::collect).await {
                if let Some(stems) = stems {
                    s.ignored.prune(&stems.iter().map(String::as_str).collect());
                }
                let activities: Vec<_> = activities
                    .into_iter()
                    .filter(|a| !s.ignored.contains(a.id()))
                    .collect();
                let mut value = s.data.borrow().clone();
                if let Some(rows) = value.get("rows").and_then(Value::as_array) {
                    let activities = serde_json::to_value(activities).unwrap_or_default();
                    let visible: Vec<Value> = activities
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|item| rows.iter().any(|row| row["id"] == item["source"]))
                        .cloned()
                        .collect();
                    if value["activities"] != json!(visible) {
                        value["activities"] = json!(visible);
                        s.data.send_replace(value);
                    }
                }
            }
        }
        tokio::select! {
            _=stop.changed()=>break,
            _=changes.1.notified()=>last=None,
            _=tokio::time::sleep(Duration::from_secs(1))=>{}
        }
    }
    cache
        .active
        .store(false, std::sync::atomic::Ordering::Relaxed);
}
async fn start(app: tauri::AppHandle, lan: &Lan) -> anyhow::Result<Shared> {
    let ip = lan.ip;
    let name = ip.to_string();
    let interface = (lan.interface.clone(), ip, lan.mask);
    let dir = display_dir(&app)?.join(if USE_HTTPS {
        format!("origin-{name}")
    } else {
        format!("http-{name}")
    });
    let (tls, fingerprint) = prepare_transport(&dir, &name, USE_HTTPS).await?;
    let listener = TcpListener::bind((ip, PORT))?;
    listener.set_nonblocking(true)?;
    let devices = fs::read(dir.join("devices.json"))
        .ok()
        .and_then(|d| serde_json::from_slice(&d).ok())
        .unwrap_or_default();
    let s = Arc::new(Server {
        ignored: Ignored::load(ignored_path(&app)?),
        interface,
        dir,
        host: format!("{name}:{PORT}"),
        verified: Mutex::new(std::time::SystemTime::now()),
        fingerprint,
        handle: Handle::new(),
        access: Mutex::new(Access {
            devices,
            ..Default::default()
        }),
        data: watch::channel(Value::Null).0,
        stopped: watch::channel(false).0,
    });
    let router = routes(&s);
    let run = serve(listener, tls, s.handle.clone(), router)?;
    let task = s.clone();
    tauri::async_runtime::spawn(async move {
        let _ = run.await;
        task.stop();
    });
    tauri::async_runtime::spawn(refresh(s.clone(), app));
    Ok(s)
}

fn routes(s: &Shared) -> Router {
    Router::new()
        .route("/pair", post(pair))
        .route("/disconnect", post(disconnect))
        .route("/snapshot", get(snapshot))
        .route("/events", get(events))
        .route("/activities/ignore", post(ignore_activity))
        .fallback(get(asset))
        .layer(axum::extract::DefaultBodyLimit::max(256))
        .layer(middleware::from_fn_with_state(s.clone(), guard))
        .with_state(s.clone())
}

// Count of hidden sessions, and a way to show them again. Works with sharing off.
#[tauri::command]
pub async fn ignored_activities(
    app: tauri::AppHandle,
    state: tauri::State<'_, Remote>,
    restore: bool,
) -> Result<usize, String> {
    let session = state.0.lock().await;
    let fallback;
    let ignored = match &session.running {
        Some(active) => &active.server.ignored,
        None => {
            fallback = Ignored::load(ignored_path(&app).map_err(|e| e.to_string())?);
            &fallback
        }
    };
    if restore {
        ignored.clear();
    }
    Ok(ignored.count())
}

#[tauri::command]
pub async fn remote_display(
    app: tauri::AppHandle,
    state: tauri::State<'_, Remote>,
    action: String,
    value: String,
    name: Option<String>,
) -> Result<Value, String> {
    let mut session = state.0.lock().await;
    let dir = display_dir(&app).map_err(|e| e.to_string())?;
    if action == "disable" || action == "forget" {
        session.running = None;
        session.error = None;
        session.preferences.enabled = false;
        if action == "forget" {
            session.preferences.trusted.clear();
            session.preferences.preferred.clear();
        }
        session.preferences.save(&dir).map_err(|e| e.to_string())?;
    }
    if !session.preferences.enabled {
        let mut prefs = Preferences::load(&dir).map_err(|e| e.to_string())?;
        if action == "enable" {
            prefs.enabled = true;
            prefs.preferred = value.clone();
            prefs.save(&dir).map_err(|e| e.to_string())?;
            session.preferences = prefs;
            session.refresh(&app).await;
        } else {
            session.lans = network::available().await;
        }
    } else if action == "trust" && session.running.is_none() {
        let lans = network::available().await;
        if !lans.iter().any(|lan| lan.id == value) {
            return Err("Network changed. Check the current network and try again.".into());
        }
        let mut prefs = Preferences::load(&dir).map_err(|e| e.to_string())?;
        prefs.trusted.insert(value.clone());
        prefs.preferred = value.clone();
        prefs.save(&dir).map_err(|e| e.to_string())?;
        session.preferences = prefs;
        session.error = None;
        session.refresh(&app).await;
    }
    let Some(active) = &session.running else {
        if action == "rename" {
            return Err("Device not found.".into());
        }
        return Ok(json!({
            "interfaces":session.lans, "https":USE_HTTPS, "enabled":session.preferences.enabled,
            "trusted":session.preferences.trusted, "networkError":session.error,
        }));
    };
    let s = &active.server;
    let mut a = s.access.lock().unwrap();
    a.expire();
    match action.as_str() {
        "invite" | "cancel" => {
            a.pending = None;
            a.invite = (action == "invite").then(Invite::new);
        }
        "approve" | "decline" if a.pending.as_ref().is_some_and(|p| p.id == value) => {
            let p = a.pending.take().unwrap();
            if action == "approve" {
                let token = secret();
                let hash = digest(&token);
                a.devices.insert(
                    hash.clone(),
                    Device::Original(format!("{} · {}", p.peer.ip(), &p.id[..6])),
                );
                if let Err(e) = a.save(&s.dir) {
                    a.devices.remove(&hash);
                    return Err(e.to_string());
                }
                if p.reply.send(token).is_err() {
                    a.devices.remove(&hash);
                    a.save(&s.dir).map_err(|e| e.to_string())?;
                }
            }
        }
        "revoke" => {
            a.devices.remove(&value);
            a.save(&s.dir).map_err(|e| e.to_string())?;
        }
        "rename" => a.rename(&s.dir, &value, name.as_deref())?,
        _ => {}
    }
    let url = s.url();
    let invitation = a.invite.as_ref().map(|i| {
        let qr = qrcode::QrCode::new(format!("{url}/#{}", i.token))
            .unwrap()
            .render::<qrcode::render::svg::Color>()
            .build();
        json!({
            "code": i.code,
            "qr": qr,
            "left": i.expires.saturating_duration_since(Instant::now()).as_millis().div_ceil(1000)
        })
    });
    Ok(json!({
        "url": url,
        "enabled": true,
        "trusted": session.preferences.trusted,
        "https": s.fingerprint.is_some(),
        "cert": s.fingerprint.as_ref().map(|_| s.dir.join("TokenTracker.cer")),
        "fingerprint": s.fingerprint,
        "invite": invitation,
        "pending": a.pending.as_ref().map(|p|json!({"id":p.id,"ip":p.peer.ip()})),
        "devices": a.devices.iter().map(|(id, device)| (id, device.label())).collect::<BTreeMap<_, _>>(),
        "deviceNames": a.devices.iter().filter_map(|(id, device)| device.name().map(|name| (id, name))).collect::<BTreeMap<_, _>>()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prune_keeps_ids_with_files() {
        let temp = tempfile::tempdir().unwrap();
        let ignored = Ignored::load(temp.path().join("ignored.json"));
        let (kept, gone) = ("a".repeat(64), "b".repeat(64));
        ignored.insert(&kept);
        ignored.insert(&gone);
        ignored.prune(&BTreeSet::from([kept.as_str()]));
        assert!(ignored.contains(&kept));
        assert!(!ignored.contains(&gone));
    }
    #[test]
    fn activity_requires_explicit_client_opt_in() {
        let value = json!({"version":1,"activities":[{"project":"private"}]});
        for path in ["/snapshot", "/events", "/events?activities=0"] {
            assert!(client_data(value.clone(), &path.parse().unwrap())
                .get("activities")
                .is_none());
        }
        for path in ["/snapshot?activities=1", "/events?activities=1"] {
            assert_eq!(
                client_data(value.clone(), &path.parse().unwrap())["activities"],
                value["activities"]
            );
        }
    }
    #[test]
    fn device_names_preserve_existing_pairings() {
        let temp = tempfile::tempdir().unwrap();
        let devices = serde_json::from_str(r#"{"hash":"192.168.1.2 · abc123"}"#).unwrap();
        let mut access = Access {
            devices,
            ..Default::default()
        };
        assert!(access.rename(temp.path(), "hash", None).is_err());
        assert!(access
            .rename(temp.path(), "unknown", Some("Tablet"))
            .is_err());
        assert!(access
            .rename(&temp.path().join("missing"), "hash", Some("Tablet"))
            .is_err());
        assert_eq!(access.devices["hash"].name(), None);
        access
            .rename(temp.path(), "hash", Some("  Tablet  "))
            .unwrap();
        let saved: BTreeMap<String, Device> =
            serde_json::from_slice(&fs::read(temp.path().join("devices.json")).unwrap()).unwrap();
        assert_eq!(saved["hash"].label(), "192.168.1.2 · abc123");
        assert_eq!(saved["hash"].name(), Some("Tablet"));
        access.devices = saved;
        access.rename(temp.path(), "hash", Some("  ")).unwrap();
        let saved: BTreeMap<String, Device> =
            serde_json::from_slice(&fs::read(temp.path().join("devices.json")).unwrap()).unwrap();
        assert_eq!(saved["hash"].label(), "192.168.1.2 · abc123");
        assert_eq!(saved["hash"].name(), None);
    }
    #[test]
    fn single_use_both_ways() {
        for manual in [true, false] {
            let mut i = Invite::new();
            let (code, qr) = (i.code.clone(), i.token.clone());
            assert_eq!(code.len(), 9);
            assert_eq!(&code[4..5], "-");
            assert!(code.split('-').all(|part| part.len() == 4
                && part
                    .bytes()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())));
            assert!(i.accept(if manual { &code } else { &qr }));
            assert!(!i.accept(&code));
            assert!(!i.accept(&qr));
        }
    }
    #[test]
    fn attempt_and_time_limits() {
        let start = Instant::now();
        let mut i = Invite::new();
        assert!(i.expires >= start + Duration::from_secs(60));
        assert!(i.expires <= Instant::now() + Duration::from_secs(60));
        for _ in 0..5 {
            assert!(!i.accept("bad"))
        }
        assert!(!i.accept(&i.token.clone()));
        let mut i = Invite::new();
        i.expires = Instant::now();
        assert!(!i.accept(&i.code.clone()));
    }

    #[tokio::test]
    async fn tls_pairing_stream_and_revocation() {
        pairing_stream_and_revocation(true).await;
    }

    #[tokio::test]
    async fn http_pairing_stream_and_revocation() {
        pairing_stream_and_revocation(false).await;
    }

    async fn pairing_stream_and_revocation(https: bool) {
        let temp = tempfile::tempdir().unwrap();
        let ip = Ipv4Addr::LOCALHOST;
        let (tls, fingerprint) = prepare_transport(temp.path(), "127.0.0.1", https)
            .await
            .unwrap();
        let mut client = reqwest::Client::builder().no_proxy();
        if https {
            let (_, again) = identity(temp.path(), "127.0.0.1").await.unwrap();
            assert_eq!(fingerprint.as_ref(), Some(&again));
            let root = reqwest::Certificate::from_der(
                &fs::read(temp.path().join("TokenTracker.cer")).unwrap(),
            )
            .unwrap();
            client = client.add_root_certificate(root);
        } else {
            assert!(fingerprint.is_none());
            assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
        }
        let listener = TcpListener::bind((ip, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let url = format!("{}://{host}", scheme(https));
        let peer: SocketAddr = "192.168.10.8:1234".parse().unwrap();
        let invite = Invite::new();
        let code = invite.code.clone();
        let qr = invite.token.clone();
        let s = Arc::new(Server {
            ignored: Ignored::load(temp.path().join("ignored-activities.json")),
            interface: (
                "wifi".into(),
                "192.168.10.5".parse().unwrap(),
                "255.255.255.0".parse().unwrap(),
            ),
            dir: temp.path().into(),
            host: host.clone(),
            verified: Mutex::new(std::time::SystemTime::now()),
            fingerprint,
            handle: Handle::new(),
            access: Mutex::new(Access {
                invite: Some(invite),
                ..Default::default()
            }),
            data: watch::channel(json!({"version":1})).0,
            stopped: watch::channel(false).0,
        });
        let mut headers = HeaderMap::new();
        headers.insert("host", host.parse().unwrap());
        assert!(!s.allows("192.168.11.8".parse().unwrap(), &headers, &Method::GET));
        assert!(!s.allows("192.168.10.8".parse().unwrap(), &headers, &Method::POST));
        headers.insert("x-display", "1".parse().unwrap());
        headers.insert(
            "origin",
            format!("{}://{host}", scheme(!https)).parse().unwrap(),
        );
        assert!(!s.allows("192.168.10.8".parse().unwrap(), &headers, &Method::POST));
        let client_ip = "192.168.10.8".parse().unwrap();
        headers.insert("host", "token-tracker.local:8743".parse().unwrap());
        headers.insert(
            "origin",
            format!("{}://token-tracker.local:8743", scheme(https))
                .parse()
                .unwrap(),
        );
        assert!(!s.allows(client_ip, &headers, &Method::GET));
        headers.insert("origin", url.parse().unwrap());
        assert!(!s.allows(client_ip, &headers, &Method::POST));
        headers.insert("host", "192.168.10.6:8743".parse().unwrap());
        assert!(!s.allows(client_ip, &headers, &Method::GET));
        let router = routes(&s).layer(axum::Extension(ConnectInfo(peer)));
        assert_eq!(s.url(), url);
        let task = tokio::spawn(serve(listener, tls, s.handle.clone(), router).unwrap());
        let client = client.timeout(Duration::from_secs(6)).build().unwrap();
        #[cfg(display_assets)]
        for path in ["", "display.webmanifest", "icon.png"] {
            let asset = client.get(format!("{url}/{path}")).send().await.unwrap();
            assert_eq!(asset.status(), 200);
            assert_eq!(asset.headers()["cache-control"], "no-store");
        }
        for path in ["snapshot", "events"] {
            assert_eq!(
                client
                    .get(format!("{url}/{path}"))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                401
            );
        }
        let pair = |value: &str| {
            client
                .post(format!("{url}/pair"))
                .header("origin", &url)
                .header("x-display", "1")
                .json(value)
        };
        assert_eq!(
            pair(&code)
                .header("host", "wrong")
                .send()
                .await
                .unwrap()
                .status(),
            403
        );
        assert_eq!(
            client
                .post(format!("{url}/pair"))
                .header("origin", "https://example.org")
                .header("x-display", "1")
                .json(&code)
                .send()
                .await
                .unwrap()
                .status(),
            403
        );
        let approve = async {
            loop {
                if let Some(p) = s.access.lock().unwrap().pending.take() {
                    p.reply.send("cookie".into()).unwrap();
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let (a, b, _) = tokio::join!(
            pair(&code).send(),
            pair(&qr).send(),
            tokio::time::timeout(Duration::from_secs(3), approve)
        );
        let mut responses = [a.unwrap(), b.unwrap()];
        responses.sort_by_key(|r| r.status());
        assert_eq!(responses[0].status(), 200);
        assert_eq!(responses[1].status(), 403);
        let cookie = responses[0].headers()["set-cookie"].to_str().unwrap();
        assert!(cookie.contains("HttpOnly; SameSite=Strict"));
        assert_eq!(cookie.contains("; Secure;"), https);
        assert!(cookie.starts_with(if https {
            "__Host-display="
        } else {
            "tt-display-http="
        }));
        let hash = digest("cookie");
        s.access
            .lock()
            .unwrap()
            .devices
            .insert(hash.clone(), Device::Original("device".into()));
        let snapshot = client
            .get(format!("{url}/snapshot"))
            .header("cookie", cookie.split(';').next().unwrap())
            .send()
            .await
            .unwrap();
        assert_eq!(snapshot.status(), 200);
        let build = snapshot.headers()["x-display-build"].to_str().unwrap();
        assert_eq!(build, DISPLAY_BUILD.as_str());
        #[cfg(display_assets)]
        {
            let html = client.get(&url).send().await.unwrap().text().await.unwrap();
            let script = html
                .split("src=\"/")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap();
            let response = client.get(format!("{url}/{script}")).send().await.unwrap();
            assert_eq!(response.status(), 200);
            assert_eq!(
                response.bytes().await.unwrap().as_ref(),
                fs::read(
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../dist/remote")
                        .join(script)
                )
                .unwrap()
            );
            assert!(html.contains(&format!(r#"<meta name="display-build" content="{build}">"#)));
            assert!(html.contains(&format!(
                r#"<meta name="display-version" content="{}">"#,
                crate::commands::version_label()
            )));
        }
        let id = "b".repeat(64);
        let activity = json!({"id":id,"source":"codex","project":"example","title":"Working","state":"running","since":"2026-12-15T00:00:00Z"});
        s.data
            .send_replace(json!({"version":1,"activities":[activity.clone()]}));
        let auth = cookie.split(';').next().unwrap();
        for path in ["snapshot", "snapshot?activities=1"] {
            let value: Value = client
                .get(format!("{url}/{path}"))
                .header("cookie", auth)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if path.contains('?') {
                assert_eq!(value["activities"], json!([activity]));
            } else {
                assert!(value.get("activities").is_none());
            }
        }
        let mut opted_stream = client
            .get(format!("{url}/events?activities=1"))
            .header("cookie", auth)
            .send()
            .await
            .unwrap();
        let opted = opted_stream.chunk().await.unwrap().unwrap();
        assert!(String::from_utf8_lossy(&opted).contains("\"activities\""));
        let mut stream = client
            .get(format!("{url}/events"))
            .header("cookie", cookie.split(';').next().unwrap())
            .send()
            .await
            .unwrap();
        assert_eq!(stream.headers()["cache-control"], "no-store");
        let default_chunk = stream.chunk().await.unwrap().unwrap();
        assert!(String::from_utf8_lossy(&default_chunk).contains("version"));
        assert!(!String::from_utf8_lossy(&default_chunk).contains("activities"));
        let ignore = |auth: Option<&str>, body: Value| {
            let mut request = client
                .post(format!("{url}/activities/ignore"))
                .header("origin", &url)
                .header("x-display", "1")
                .json(&body);
            if let Some(auth) = auth {
                request = request.header("cookie", auth);
            }
            request.send()
        };
        assert_eq!(ignore(None, json!({"id":id})).await.unwrap().status(), 401);
        assert_eq!(s.ignored.count(), 0);
        for bad in [
            json!({"id":"short"}),
            json!({"id":"B".repeat(64)}),
            json!({"id":7}),
            json!({}),
        ] {
            assert_eq!(ignore(Some(auth), bad).await.unwrap().status(), 400);
        }
        assert_eq!(
            ignore(Some(auth), json!({"id":id})).await.unwrap().status(),
            204
        );
        assert!(s.ignored.contains(&id));
        let pushed =
            String::from_utf8_lossy(&opted_stream.chunk().await.unwrap().unwrap()).into_owned();
        assert!(pushed.contains("\"activities\":[]"), "{pushed}");
        let after: Value = client
            .get(format!("{url}/snapshot?activities=1"))
            .header("cookie", auth)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(after["activities"], json!([]));
        assert!(stream.chunk().await.unwrap().is_some());
        s.ignored.prune(&BTreeSet::new());
        assert_eq!(s.ignored.count(), 0);
        s.access.lock().unwrap().devices.remove(&hash);
        assert!(stream.chunk().await.unwrap().is_none());
        assert!(opted_stream.chunk().await.unwrap().is_none());
        s.stop();
        task.await.unwrap().unwrap();
    }
}
