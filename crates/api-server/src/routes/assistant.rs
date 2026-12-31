//! D86: the local AI assistant (crate `assistant`). Anyone signed in may chat; only an
//! Administrator on this PC downloads or removes the model. Claude keys cannot reach it.
//! Chats are not stored and their text is never logged.

use crate::body::JsonBody;
use crate::extract::{from_this_pc, Books, CurrentUser};
use crate::state::AppState;
use app_core::time::today_local;
use app_core::{AppError, AppResult};
use assistant::chat::{self, Message};
use assistant::Assistant;
use axum::body::Body;
use axum::http::{header, request::Parts, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio_stream::StreamExt as _;

fn service(s: &AppState) -> AppResult<Arc<Assistant>> {
    let a =
        s.assistant.clone().ok_or_else(|| AppError::bad_request("The assistant is not available on this server"))?;
    Ok(a)
}

const MODEL_KEY: &str = "assistant.model";

/// The books that hold the installation's assistant settings (the model and on / off): the
/// first company's (D95), so every company uses the same model and one choice covers the PC.
fn installation_db(s: &AppState) -> AppResult<database::Db> {
    Ok(s.for_company(None)?.db)
}

fn recommended(s: &AppState) -> &'static str {
    s.data_dir
        .as_deref()
        .map(assistant::pc::check)
        .map_or(assistant::catalog::DEFAULT.id, |pc| assistant::pc::recommended_model(&pc))
}

/// The service, switched to the model this installation uses: the one chosen in Settings → AI;
/// if none was chosen, a model already on the PC (the recommended one first); otherwise the one
/// recommended for this PC.
async fn service_with_model(s: &AppState) -> AppResult<Arc<Assistant>> {
    let a = service(s)?;
    let chosen = database::settings::find_all(&installation_db(s)?).await?.get(MODEL_KEY).cloned();
    let rec = recommended(s);
    let id = match chosen.filter(|id| assistant::catalog::by_id(id).is_some()) {
        Some(id) => id,
        None => std::iter::once(rec)
            .chain(assistant::catalog::ALL.iter().map(|m| m.id))
            .find(|id| a.is_installed(id))
            .unwrap_or(rec)
            .to_string(),
    };
    // Refused only while a download runs; the current model then stays.
    let _ = a.use_model(&id);
    Ok(a)
}

/// Downloading or removing the model: an Administrator at this PC.
fn manager(user: &CurrentUser, parts: &Parts) -> AppResult<()> {
    if !user.user.is_admin() || !from_this_pc(parts) {
        return Err(AppError::Forbidden("The AI model is managed by an Administrator on the main PC".into()));
    }
    Ok(())
}

/// The installation's choice (setting `assistant.enabled`): `Some(true)` on, `Some(false)` off,
/// `None` not asked yet (the app then introduces the assistant to an Administrator).
async fn enabled(s: &AppState) -> AppResult<Option<bool>> {
    Ok(match database::settings::find_all(&installation_db(s)?).await?.get(ENABLED_KEY).map(String::as_str) {
        Some("true") => Some(true),
        Some("false") => Some(false),
        _ => None,
    })
}

const ENABLED_KEY: &str = "assistant.enabled";
const TURNED_OFF: &str = "Ask Tabby is turned off. An administrator can turn it on under Settings → AI.";

async fn require_enabled(s: &AppState) -> AppResult<()> {
    if enabled(s).await? == Some(false) {
        return Err(AppError::bad_request(TURNED_OFF));
    }
    Ok(())
}

pub async fn status(Books(s): Books, user: CurrentUser, parts: Parts) -> AppResult<Json<Value>> {
    let a = service_with_model(&s).await?;
    let mut v = serde_json::to_value(a.status()).map_err(|e| AppError::Internal(e.to_string()))?;
    let pc = s.data_dir.as_deref().map(assistant::pc::check);
    if let Some(o) = v.as_object_mut() {
        o.insert("canManage".into(), json!(user.user.is_admin() && from_this_pc(&parts)));
        o.insert("enabled".into(), json!(enabled(&s).await?));
        o.insert("pc".into(), json!(pc));
        o.insert("recommendedModel".into(), json!(recommended(&s)));
        // How this PC suits each model (D94).
        if let (Some(pc), Some(models)) = (&pc, o.get_mut("models").and_then(Value::as_array_mut)) {
            for m in models {
                let fits =
                    m["id"].as_str().and_then(assistant::catalog::by_id).map(|x| assistant::pc::fits_model(pc, &x));
                m["fits"] = json!(fits);
            }
        }
        o.insert(
            "specs".into(),
            json!({ "minimum": assistant::pc::MINIMUM, "recommended": assistant::pc::RECOMMENDED }),
        );
    }
    Ok(Json(v))
}

/// `PUT /api/assistant/model/choose` `{"id": "tallycheck-trained" | "tabrix-precise"}`: the model this installation
/// uses (an Administrator on the main PC). A model not yet on the PC is downloaded separately.
pub async fn choose_model(Books(s): Books, user: CurrentUser, parts: Parts, body: JsonBody) -> AppResult<Json<Value>> {
    manager(&user, &parts)?;
    let id = body.0.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
    let Some(model) = assistant::catalog::by_id(&id) else {
        return Err(AppError::bad_request("Choose one of the offered AI models"));
    };
    let a = service(&s)?;
    a.use_model(&id).map_err(|e| AppError::bad_request(e.to_string()))?;
    let mut tx = installation_db(&s)?.begin().await?;
    database::settings::upsert(&mut tx, MODEL_KEY, &id).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "name": format!("Chose the AI model {}", model.name) })))
}

/// `PUT /api/assistant/preference` `{"enabled": true | false}`: turns the assistant on or off for
/// this installation (an Administrator on the main PC). Off hides it in the app and refuses chats;
/// the downloaded model is kept unless removed.
pub async fn preference(Books(s): Books, user: CurrentUser, parts: Parts, body: JsonBody) -> AppResult<Json<Value>> {
    manager(&user, &parts)?;
    let Some(on) = body.0.get("enabled").and_then(Value::as_bool) else {
        return Err(AppError::bad_request("enabled must be true or false"));
    };
    let mut tx = installation_db(&s)?.begin().await?;
    database::settings::upsert(&mut tx, ENABLED_KEY, if on { "true" } else { "false" }).await?;
    tx.commit().await?;
    Ok(Json(json!({
        "enabled": on,
        "name": if on { "Turned Ask Tabby on" } else { "Turned Ask Tabby off" },
    })))
}

/// Body `{"source": "huggingface" | "cloudflare"}` (optional; Hugging Face when left out): where
/// the person chose to download the model from.
pub async fn download(
    Books(s): Books,
    user: CurrentUser,
    parts: Parts,
    body: JsonBody,
) -> AppResult<impl IntoResponse> {
    manager(&user, &parts)?;
    let source = match body.0.get("source") {
        None | Some(Value::Null) => assistant::catalog::Source::default(),
        Some(v) => v
            .as_str()
            .and_then(assistant::catalog::Source::from_id)
            .ok_or_else(|| AppError::bad_request("source must be huggingface or cloudflare"))?,
    };
    require_enabled(&s).await?;
    let a = service_with_model(&s).await?;
    let model = a.current_model();
    if !model.on(source) {
        return Err(AppError::bad_request(format!(
            "{} can't be downloaded from Cloudflare yet. Choose Hugging Face.",
            model.name
        )));
    }
    a.start_download(source);
    Ok((StatusCode::ACCEPTED, Json(json!({ "name": "Started the AI model download" }))))
}

pub async fn cancel(Books(s): Books, user: CurrentUser, parts: Parts) -> AppResult<Json<Value>> {
    manager(&user, &parts)?;
    service(&s)?.cancel_download();
    Ok(Json(json!({ "name": "Cancelled the AI model download" })))
}

pub async fn remove(Books(s): Books, user: CurrentUser, parts: Parts) -> AppResult<Json<Value>> {
    manager(&user, &parts)?;
    let a = service_with_model(&s).await?;
    tokio::task::spawn_blocking(move || a.remove())
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .map_err(|e| AppError::bad_request(e.to_string()))?;
    Ok(Json(json!({ "name": "Removed the AI model" })))
}

async fn system_prompt(s: &AppState) -> AppResult<String> {
    let settings = database::settings::find_all(&s.db).await?;
    let company = settings.get("company.name").cloned().unwrap_or_default();
    let currency = settings.get("region.currency").cloned().unwrap_or_default();
    Ok(chat::system_prompt(&company, &today_local().to_string(), &currency, &crate::assistant_tools::specs()))
}

/// The chat pane was opened: get the model ready in the background (202, nothing to wait for).
pub async fn warm(Books(s): Books, _user: CurrentUser) -> AppResult<impl IntoResponse> {
    if enabled(&s).await? == Some(false) {
        return Ok(StatusCode::ACCEPTED);
    }
    let a = service_with_model(&s).await?;
    a.warm(system_prompt(&s).await?);
    Ok(StatusCode::ACCEPTED)
}

/// Body `{"messages": [{"role": "user" | "assistant", "content": "…"}, …]}`. Answers with
/// newline-delimited JSON events (`assistant::Event`) as the answer is written.
pub async fn chat(Books(s): Books, user: CurrentUser, body: JsonBody) -> AppResult<Response> {
    let a = service_with_model(&s).await?;
    let messages: Vec<Message> = body
        .0
        .get("messages")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|_| AppError::bad_request("messages must be a list of {role, content}"))?
        .unwrap_or_default();
    chat::check(&messages).map_err(AppError::bad_request)?;
    require_enabled(&s).await?;
    let status = a.status();
    if status.download.is_some() {
        return Err(AppError::bad_request(assistant::Error::Downloading.to_string()));
    }
    if !status.installed {
        return Err(AppError::bad_request(assistant::Error::NotInstalled.to_string()));
    }
    let system = system_prompt(&s).await?;

    let (tx, rx) = tokio::sync::mpsc::channel::<assistant::Event>(64);
    // Lookups run as the person asking, with their permissions.
    // The person's own words, oldest first: a follow-up ("add it for me") reuses the details of
    // an earlier message, and a card's name / phone must be words the person typed.
    let asked: Vec<String> =
        messages.iter().filter(|m| m.role == assistant::chat::Role::User).map(|m| m.content.clone()).collect();
    let tools: Arc<dyn assistant::Tools> =
        Arc::new(crate::assistant_tools::BookTools { state: s.clone(), user: user.user, asked: asked.clone() });
    // Common questions go straight to their lookup; the rest are left to the model.
    // ACCOUNTING_AI_NO_ROUTER=1 (evaluation only) lets the model choose every lookup itself.
    let first = if std::env::var_os("ACCOUNTING_AI_NO_ROUTER").is_some() {
        None
    } else {
        crate::assistant_router::route_conversation(&asked.iter().map(String::as_str).collect::<Vec<_>>())
    };
    // The answer is worked out in its own task, with the company's rounding for its figures.
    let rounding = app_core::money::request_rounding();
    tokio::spawn(app_core::money::with_request_rounding(rounding, async move {
        a.answer(system, messages, tools, first, tx).await
    }));
    let lines = tokio_stream::wrappers::ReceiverStream::new(rx).map(|event| {
        let mut line = serde_json::to_vec(&event).unwrap_or_default();
        line.push(b'\n');
        Ok::<_, std::convert::Infallible>(line)
    });
    Response::builder()
        .header(header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .header("X-Accel-Buffering", "no")
        .body(Body::from_stream(lines))
        .map_err(|e| AppError::Internal(e.to_string()))
}

fn feedback_file(s: &AppState) -> AppResult<std::path::PathBuf> {
    let dir = s.data_dir.as_ref().ok_or_else(|| AppError::bad_request("No data folder"))?.join("assistant");
    Ok(dir.join("feedback.jsonl"))
}

/// `POST /api/assistant/feedback` `{rating: "up" | "down", question, answer, lookups: [..]}`: a
/// thumbs up / down on an answer, kept only on this PC (`<data>/assistant/feedback.jsonl`) to find
/// what to improve. No user name is stored; nothing leaves the PC unless an administrator exports it.
pub async fn feedback(Books(s): Books, _user: CurrentUser, body: JsonBody) -> AppResult<impl IntoResponse> {
    let o = body.object();
    let rating = match o.get("rating").and_then(Value::as_str) {
        Some(r @ ("up" | "down")) => r.to_string(),
        _ => return Err(AppError::bad_request("rating must be up or down")),
    };
    let cut = |k: &str, max: usize| -> String {
        o.get(k).and_then(Value::as_str).unwrap_or_default().chars().take(max).collect()
    };
    let lookups: Vec<String> = o
        .get("lookups")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).take(5).map(|t| t.chars().take(80).collect()).collect())
        .unwrap_or_default();
    let line = json!({
        "at": app_core::time::now_iso(),
        "rating": rating,
        "question": cut("question", 4000),
        "answer": cut("answer", 8000),
        "lookups": lookups,
    });
    let path = feedback_file(&s)?;
    tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        use std::io::Write;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
        writeln!(f, "{line}")
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
    .map_err(|e| AppError::Internal(format!("feedback file: {e}")))?;
    Ok(StatusCode::CREATED)
}

/// `GET /api/assistant/feedback` (an Administrator on the main PC): every saved rating, newest
/// last, for exporting.
pub async fn feedback_list(Books(s): Books, user: CurrentUser, parts: Parts) -> AppResult<Json<Value>> {
    manager(&user, &parts)?;
    let path = feedback_file(&s)?;
    let text = tokio::fs::read_to_string(&path).await.unwrap_or_default();
    let items: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    Ok(Json(json!({ "count": items.len(), "items": items })))
}
