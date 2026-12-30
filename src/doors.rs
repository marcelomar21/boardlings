//! The doors of the areas and of the agents with a name. They pass the same `guard` as the others, in `http.rs`; what only the person
//! does is refused here, next to what it is about.
use crate::access::MAIN;
use crate::http::{App, Input, Scope};
use crate::store::{Actor, Fail, Res};
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use std::sync::Arc;

type In = Extension<Scope>;
type Who = Extension<Actor>;

fn person(who: &Actor) -> Res<()> {
    if *who == Actor::You {
        return Ok(());
    }
    Err(Fail(403, "person_only", "Only the person can do this, on the board.".into()))
}

// ---- areas ----
async fn areas(Extension(scope): In) -> Res<Json<Value>> {
    Ok(Json(json!({ "areas": scope.one()?.store.areas()? })))
}
async fn new_area(Extension(scope): In, Extension(who): Who, Input(b): Input) -> Res<Response> {
    person(&who)?;
    Ok((StatusCode::CREATED, Json(json!(scope.one()?.store.new_area(&who, &b)?))).into_response())
}
async fn change_area(Extension(scope): In, Extension(who): Who, Path(id): Path<String>, Input(b): Input) -> Res<Json<Value>> {
    Ok(Json(json!(scope.one()?.store.change_area(&who, &id, &b)?)))
}
async fn order_areas(Extension(scope): In, Extension(who): Who, Input(b): Input) -> Res<Json<Value>> {
    person(&who)?;
    Ok(Json(json!({ "areas": scope.one()?.store.order_areas(&b["order"])? })))
}

// ---- agents with a name ----
/// Also the keys of this space, for the person to choose one.
async fn agents(State(a): State<Arc<App>>, Extension(scope): In, Extension(who): Who) -> Res<Json<Value>> {
    person(&who)?;
    let s = scope.one()?;
    let keys: Vec<String> = a.access.keys()?.into_iter().filter(|k| k.space == s.id).map(|k| k.name).collect();
    Ok(Json(json!({ "agents": s.store.crew()?, "keys": keys })))
}
/// A key that does not exist and one of another space get the same answer.
fn key_is_here(a: &App, space: &str, b: &Value) -> Res<()> {
    match b["key"].as_str().map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) if !a.access.keys()?.iter().any(|x| x.name == k && x.space == space) => Err(Fail(422, "unknown_key", "This space has no agent key with this name.".into())),
        _ => Ok(()),
    }
}
async fn new_agent(State(a): State<Arc<App>>, Extension(scope): In, Extension(who): Who, Input(b): Input) -> Res<Response> {
    person(&who)?;
    let s = scope.one()?;
    key_is_here(&a, &s.id, &b)?;
    Ok((StatusCode::CREATED, Json(s.store.new_member(&b)?)).into_response())
}
async fn change_agent(State(a): State<Arc<App>>, Extension(scope): In, Extension(who): Who, Path(id): Path<String>, Input(b): Input) -> Res<Json<Value>> {
    let s = scope.one()?;
    if let (Actor::Agent(key), "me") = (&who, id.as_str()) {
        return s.store.rename_self(key, &b).map(Json);
    }
    person(&who)?;
    key_is_here(&a, &s.id, &b)?;
    s.store.change_member(&id, &b).map(Json)
}
async fn drop_agent(Extension(scope): In, Extension(who): Who, Path(id): Path<String>) -> Res<Json<Value>> {
    person(&who)?;
    scope.one()?.store.drop_member(&id)?;
    Ok(Json(json!({ "ok": true })))
}

// ---- the area of a T3 Code project. The guard keeps `/api/t3` for the person ----
/// The projects with the area each one goes to, in the space where it is.
pub fn projects(a: &App) -> Res<Value> {
    let mut v = a.t3.projects()?;
    let mut rules = std::collections::HashMap::new();
    for s in a.spaces.all()?.0 {
        rules.insert(s.id.clone(), s.store.area_projects()?);
    }
    for p in v["projects"].as_array_mut().into_iter().flatten() {
        if let Some(area) = rules.get(p["space"].as_str().unwrap_or(MAIN)).and_then(|r| r.get(p["id"].as_str()?)) {
            p["area"] = json!(area);
        }
    }
    Ok(v)
}
async fn send_to_area(State(a): State<Arc<App>>, Input(b): Input) -> Res<Json<Value>> {
    let known = a.t3.projects()?;
    let project = known["projects"].as_array().into_iter().flatten().find(|p| p["id"].is_string() && p["id"] == b["id"]);
    let Some(p) = project else { return Err(Fail(404, "not_found", "T3 Code has no project with this id.".into())) };
    let s = a.spaces.get(p["space"].as_str().unwrap_or(MAIN))?;
    if let Some(home) = a.access.home()? {
        s.store.areas_follow_home(&home)?;
    }
    s.store.send_to_area(p["id"].as_str().unwrap_or(""), &b["area"])?;
    projects(&a).map(Json)
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/areas", get(areas).post(new_area).put(order_areas))
        .route("/api/areas/{id}", patch(change_area))
        .route("/api/agents", get(agents).post(new_agent))
        .route("/api/agents/{id}", patch(change_agent).delete(drop_agent))
        .route("/api/t3/area", post(send_to_area))
}
