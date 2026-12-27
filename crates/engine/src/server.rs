use std::{io, sync::Arc, time::Duration};

use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use miniaturist_colours::Colour;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    net::TcpListener,
    sync::{Semaphore, oneshot},
    task::{JoinHandle, spawn_blocking},
    time::timeout,
};
use tracing::{info, warn};

use crate::{
    Answer, Caller, Engine,
    door::Door,
    facts::data,
    interface,
    limited::Limited,
    network,
    operations::Operation,
    running::{HELLO, Running},
    secret, web,
    work::lock,
};

const LARGEST_BODY: usize = 1_000_000;

/// Most connections from other computers at a time. macOS lets a program have 256 open files, and whoever sits at this
/// computer needs some of them.
pub(crate) const MOST_GUESTS: usize = 100;

/// What the browser may do with a page: nothing but use the files and the operations of this server. No other page may show
/// it in a frame.
const RULES: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' blob:; \
                     font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Time for the last answers to arrive when the engine ends.
const LAST_ANSWERS: Duration = Duration::from_secs(3);

/// What every request is checked against.
pub(crate) struct Gate {
    pub port: u16,
    /// `None` for other computers in the network. They need the password that counts at this moment.
    pub key: Option<String>,
}

impl Gate {
    fn is_remote(&self) -> bool {
        self.key.is_none()
    }

    /// What a request has to know right now. `None` if nobody may come in any more.
    fn key(&self, engine: &Engine) -> Option<String> {
        self.key.clone().or_else(|| engine.password())
    }
}

/// Answers requests until the sender is dropped.
pub(crate) fn answer_all(
    listener: TcpListener,
    engine: Arc<Engine>,
    gate: Gate,
) -> (oneshot::Sender<()>, JoinHandle<io::Result<()>>) {
    let (close, closing) = oneshot::channel::<()>();
    let most = if gate.is_remote() { MOST_GUESTS } else { Semaphore::MAX_PERMITS };
    let server = axum::serve(Limited::new(listener, most), router(engine, Arc::new(gate)));
    let server = server.with_graceful_shutdown(async { drop(closing.await) });
    (close, tokio::spawn(async { server.await }))
}

/// Serves the engine on `127.0.0.1` until it was asked to stop or nobody has used it for ten minutes. Returns whether a
/// fresh engine should take its place: a page may still be open, and only a new process gives the memory back.
pub async fn serve(engine: Arc<Engine>) -> io::Result<bool> {
    engine.pages.remember(Door::last_page(engine.home()));
    let (listener, key) = Door::open(engine.home()).await?;
    let port = listener.local_addr()?.port();
    let running = Running {
        address: format!("http://127.0.0.1:{port}"),
        key,
        process: std::process::id(),
        version: engine.version.clone(),
    };
    engine.address.get_or_init(|| running.address.clone());
    // Before a client finds the engine and switches the network itself.
    engine.resume_network();
    running.write(engine.home())?;
    info!(address = running.address, version = running.version, "the engine runs");
    let gate = Gate { port, key: Some(running.key.clone()) };
    let (close, server) = answer_all(listener, engine.clone(), gate);
    let needs_another = end(&engine, &running).await;
    drop(close);
    engine.news.end();
    // Without a limit, somebody who never finishes a request could keep the engine alive.
    timeout(LAST_ANSWERS, server).await.unwrap_or(Ok(Ok(())))??;
    Ok(needs_another)
}

/// Waits until the engine should end and its work is over. Returns whether another one should take its place.
async fn end(engine: &Engine, running: &Running) -> bool {
    until_idle(engine, running).await;
    let needs_another = !engine.is_retiring() && engine.has_page();
    engine.retire();
    until_idle(engine, running).await;
    {
        let _nobody_switches_it = lock(&engine.network);
        if let Err(e) = Door::keep_last_page(engine.home(), engine.pages.last()) {
            warn!(%e, "the next engine doesn't know of open pages");
        }
    }
    info!(needs_another, "the engine ends");
    running.remove(engine.home());
    needs_another
}

async fn until_idle(engine: &Engine, running: &Running) {
    loop {
        if !running.is_known(engine.home()) {
            engine.retire();
        }
        let left = engine.time_left();
        if left.is_zero() {
            return;
        }
        let _ = timeout(left.min(Duration::from_secs(1)), engine.retired.notified()).await;
    }
}

fn router(engine: Arc<Engine>, gate: Arc<Gate>) -> Router {
    let routes = Router::new()
        .route("/api/run", post(run))
        .route("/api/what-if", post(what_if))
        .route("/api/now", get(now))
        .route("/api/hello", get(hello))
        .route("/api/answer", post(answer))
        .route("/api/filaments", post(filaments))
        .merge(web::routes());
    // What is about this computer itself is only for whoever sits at it.
    let routes = if gate.is_remote() { routes } else { routes.merge(own_routes()) };
    routes
        .fallback(interface::page)
        .layer(DefaultBodyLimit::max(LARGEST_BODY))
        .layer(Extension(gate.clone()))
        .layer(middleware::from_fn_with_state((engine.clone(), gate), guard))
        .with_state(engine)
}

fn own_routes() -> Router<Arc<Engine>> {
    Router::new()
        .route("/api/settings", post(settings))
        .route("/api/network", post(switch_network))
        .route("/api/stop", post(stop))
        .route("/api/ticket", post(ticket))
        .route("/api/enter", post(enter))
        .route("/api/reveal", post(web::reveal))
}

/// Turns away everybody but the clients of this user and whoever knows the password for the network: other web pages,
/// other names for this computer, and requests without the key.
async fn guard(
    State((engine, gate)): State<(Arc<Engine>, Arc<Gate>)>,
    request: Request,
    next: Next,
) -> Response {
    let mut response = let_in(&engine, &gate, request, next).await;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(RULES));
    // The browser keeps no copies of private pictures, and no old files after an update.
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    // Another page can't find out that Miniaturist runs: neither from one of its pictures nor from a refusal.
    headers.insert("cross-origin-resource-policy", HeaderValue::from_static("same-origin"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

async fn let_in(engine: &Engine, gate: &Gate, request: Request, next: Next) -> Response {
    let headers = request.headers();
    let (is_meant, refusal) = if gate.is_remote() {
        (network::is_meant(headers, gate.port), "Use the address that Miniaturist shows on its own computer.")
    } else {
        (is_meant(headers, gate.port), "The engine only answers programs on this computer.")
    };
    if !is_meant {
        return (StatusCode::FORBIDDEN, refusal).into_response();
    }
    let is_over = || (StatusCode::SERVICE_UNAVAILABLE, "The network is off.").into_response();
    let Some(key) = gate.key(engine) else { return is_over() };
    // A new page can't know the key yet. What it is made of is no secret.
    let path = request.uri().path();
    let is_open = path == "/api/enter" || !path.starts_with("/api/");
    if !is_open && !has_key(headers, &key) {
        let mut refusal = (StatusCode::UNAUTHORIZED, "The key is missing or wrong.").into_response();
        if gate.is_remote() {
            // Because of this header, the page asks for the password.
            refusal.headers_mut().insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        return refusal;
    }
    let response = next.run(request).await;
    // Somebody may have switched the network off meanwhile.
    if gate.key(engine) == Some(key) { response } else { is_over() }
}

/// Whether a request names this computer as its own programs and pages do.
fn is_meant(headers: &HeaderMap, port: u16) -> bool {
    let is_own = |value: &[u8], scheme: &str| {
        ["127.0.0.1", "localhost"].iter().any(|name| format!("{scheme}{name}:{port}").as_bytes() == value)
    };
    headers.get(header::HOST).is_some_and(|host| is_own(host.as_bytes(), ""))
        && headers.get(header::ORIGIN).is_none_or(|origin| is_own(origin.as_bytes(), "http://"))
}

fn has_key(headers: &HeaderMap, key: &str) -> bool {
    let given = headers.get(header::AUTHORIZATION).and_then(|value| value.to_str().ok());
    given.and_then(|value| value.strip_prefix("Bearer ")).is_some_and(|given| secret::same(given, key))
}

#[derive(Deserialize)]
struct Call {
    operation: String,
    #[serde(default)]
    input: Value,
    by: Caller,
    /// In seconds.
    patience: f64,
}

async fn run(
    State(engine): State<Arc<Engine>>,
    Extension(gate): Extension<Arc<Gate>>,
    Json(call): Json<Call>,
) -> Json<Answer> {
    let patience = Duration::try_from_secs_f64(call.patience).unwrap_or_default();
    // An agent's question would open a page on the screen of this computer.
    let by = if gate.is_remote() { Caller::Person } else { call.by };
    let answer = spawn_blocking(move || match Operation::parse(&call.operation, call.input) {
        Ok(operation) => match network::check(&operation, engine.home()) {
            Err(reason) if gate.is_remote() => Answer::failed(reason),
            _ => engine.run(operation, &by, patience),
        },
        Err(reason) => Answer::failed(format!("{}: {reason}.", call.operation)),
    });
    Json(answer.await.unwrap_or_else(|_| Answer::failed("The app made a mistake and could not answer.")))
}

#[derive(Deserialize)]
struct Question {
    operation: String,
    input: Value,
}

/// What "set_base" or "change_settings" would lead to with these values. Nothing changes, so an agent has no use for it.
async fn what_if(State(engine): State<Arc<Engine>>, Json(question): Json<Question>) -> Response {
    engine.used();
    let answer = spawn_blocking(move || {
        let operation = Operation::parse(&question.operation, question.input)?;
        let answer = engine.what_if(&operation);
        answer.ok_or_else(|| format!("{} can't be tried out", question.operation))
    });
    match answer.await {
        Ok(Ok(answer)) => Json(data(answer)).into_response(),
        Ok(Err(reason)) => (StatusCode::BAD_REQUEST, format!("{reason}.")).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
struct Seen {
    seen: u64,
}

/// Waiting for news isn't use. Otherwise an open page would keep the engine alive.
async fn now(
    State(engine): State<Arc<Engine>>,
    Extension(gate): Extension<Arc<Gate>>,
    Query(Seen { seen }): Query<Seen>,
) -> Json<Value> {
    Json(data(engine.now(seen, gate.is_remote()).await))
}

async fn hello(State(engine): State<Arc<Engine>>) -> &'static str {
    engine.used();
    HELLO
}

#[derive(Deserialize)]
struct Settings {
    full_control: bool,
}

async fn settings(State(engine): State<Arc<Engine>>, Json(settings): Json<Settings>) -> Response {
    match engine.set_full_control(settings.full_control) {
        Ok(()) => Json(json!({})).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("The settings could not be saved: {e}"))
            .into_response(),
    }
}

#[derive(Deserialize)]
struct Own {
    filaments: Option<Vec<Colour>>,
}

/// Remembers which filaments the person has.
async fn filaments(State(engine): State<Arc<Engine>>, Json(own): Json<Own>) -> Response {
    match engine.set_filaments(own.filaments) {
        Ok(()) => Json(json!({})).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("The filaments could not be saved: {e}"))
            .into_response(),
    }
}

#[derive(Deserialize)]
struct Switch {
    on: bool,
}

/// Lets other computers in, or signs all of them out. Returns address and password for them.
async fn switch_network(State(engine): State<Arc<Engine>>, Json(switch): Json<Switch>) -> Response {
    match engine.set_network(switch.on) {
        Ok(access) => Json(access).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("The network could not be switched: {e}"))
            .into_response(),
    }
}

#[derive(Deserialize)]
struct Click {
    work: String,
    yes: bool,
}

/// What a person says to a question of an agent.
async fn answer(State(engine): State<Arc<Engine>>, Json(click): Json<Click>) -> Response {
    if engine.works.click(&click.work, click.yes) {
        Json(json!({})).into_response()
    } else {
        (StatusCode::NOT_FOUND, "Nobody asks this any more.").into_response()
    }
}

async fn stop(State(engine): State<Arc<Engine>>) -> Json<Value> {
    engine.retire();
    Json(json!({}))
}

async fn ticket(State(engine): State<Arc<Engine>>) -> Response {
    match engine.new_page() {
        Ok(address) => Json(json!({"address": address})).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("There is no ticket: {e}")).into_response(),
    }
}

#[derive(Deserialize)]
struct Entry {
    ticket: String,
}

/// Tells a new page the key.
async fn enter(
    State(engine): State<Arc<Engine>>,
    Extension(gate): Extension<Arc<Gate>>,
    Json(entry): Json<Entry>,
) -> Response {
    if engine.tickets.take(&entry.ticket, engine.times.tickets) {
        Json(json!({"key": gate.key})).into_response()
    } else {
        (StatusCode::UNAUTHORIZED, "The ticket was used or is too old.").into_response()
    }
}
