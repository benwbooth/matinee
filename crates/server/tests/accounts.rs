//! The accounts API end to end, against a throwaway database.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn first_run_setup_happens_once() {
    let app = app().await;
    let (_, state, _) = app.call("GET", "/api/setup", None, None).await;
    assert_eq!(state["needs_setup"], true);
    setup_owner(&app).await;
    let (_, state, _) = app.call("GET", "/api/setup", None, None).await;
    assert_eq!(state["needs_setup"], false);
    let (s, _, _) = app
        .call("POST", "/api/setup", None, Some(json!({"username": "evil", "display_name": "E", "password": "longpassword"})))
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn login_logout_and_throttle() {
    let app = app().await;
    setup_owner(&app).await;
    let (s, _, _) = app.call("GET", "/api/me", None, None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    let (s, me, cookie) =
        app.call("POST", "/api/login", None, Some(json!({"username": "BEN", "password": "longpassword"}))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(me["username"], "ben");
    let cookie = cookie.unwrap();
    let (s, _, _) = app.call("GET", "/api/me", Some(&cookie), None).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = app.call("POST", "/api/logout", Some(&cookie), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _, _) = app.call("GET", "/api/me", Some(&cookie), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    for _ in 0..5 {
        let (s, _, _) = app.call("POST", "/api/login", None, Some(json!({"username": "ben", "password": "wrong"}))).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
    }
    let (s, _, _) =
        app.call("POST", "/api/login", None, Some(json!({"username": "ben", "password": "longpassword"}))).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn owner_manages_accounts_and_kids_switch_freely() {
    let app = app().await;
    let owner = setup_owner(&app).await;

    // Adults need a password; kids don't.
    let (s, _, _) = app
        .call("POST", "/api/users", Some(&owner), Some(json!({"username": "mom", "display_name": "Mom", "role": "adult"})))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, kid, _) = app
        .call("POST", "/api/users", Some(&owner), Some(json!({"username": "ryan", "display_name": "Ryan", "role": "kid", "avatar": "dino"})))
        .await;
    assert_eq!(s, StatusCode::OK);
    let kid_id = kid["id"].as_i64().unwrap();
    let (s, _, _) = app
        .call("POST", "/api/users", Some(&owner), Some(json!({"username": "ryan", "display_name": "R2", "role": "kid"})))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // The owner's device switches to the kid without a PIN...
    let (s, me, _) = app.call("POST", "/api/switch", Some(&owner), Some(json!({"id": kid_id}))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(me["role"], "kid");
    // ...and the kid can't manage accounts or get back without the owner's secret.
    let (s, _, _) = app.call("GET", "/api/users", Some(&owner), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (_, profiles, _) = app.call("GET", "/api/profiles", Some(&owner), None).await;
    let owner_id = profiles.as_array().unwrap().iter().find(|p| p["role"] == "owner").unwrap()["id"].as_i64().unwrap();
    assert_eq!(profiles.as_array().unwrap().iter().find(|p| p["id"] == owner_id).unwrap()["locked"], true);
    let (s, _, _) = app.call("POST", "/api/switch", Some(&owner), Some(json!({"id": owner_id, "secret": "nope"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = app.call("POST", "/api/switch", Some(&owner), Some(json!({"id": owner_id, "secret": "longpassword"}))).await;
    assert_eq!(s, StatusCode::OK);

    // A PIN takes over from the password for switching.
    let (s, _, _) = app.call("POST", "/api/me/pin", Some(&owner), Some(json!({"pin": "2468"}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    app.call("POST", "/api/switch", Some(&owner), Some(json!({"id": kid_id}))).await;
    let (s, _, _) = app.call("POST", "/api/switch", Some(&owner), Some(json!({"id": owner_id, "secret": "longpassword"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = app.call("POST", "/api/switch", Some(&owner), Some(json!({"id": owner_id, "secret": "2468"}))).await;
    assert_eq!(s, StatusCode::OK);

    // The last owner can't be demoted, disabled or deleted.
    let (s, _, _) = app.call("PATCH", &format!("/api/users/{owner_id}"), Some(&owner), Some(json!({"role": "adult"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = app.call("PATCH", &format!("/api/users/{owner_id}"), Some(&owner), Some(json!({"disabled": true}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = app.call("DELETE", &format!("/api/users/{owner_id}"), Some(&owner), None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Disabled kids vanish from the picker.
    let (s, row, _) = app.call("PATCH", &format!("/api/users/{kid_id}"), Some(&owner), Some(json!({"disabled": true}))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(row["disabled"], true);
    let (_, profiles, _) = app.call("GET", "/api/profiles", Some(&owner), None).await;
    assert_eq!(profiles.as_array().unwrap().len(), 1);
    let (s, _, _) = app.call("DELETE", &format!("/api/users/{kid_id}"), Some(&owner), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn password_change_signs_out_other_devices() {
    let app = app().await;
    let first = setup_owner(&app).await;
    let (_, _, second) =
        app.call("POST", "/api/login", None, Some(json!({"username": "ben", "password": "longpassword", "device": "Phone"}))).await;
    let second = second.unwrap();
    let (_, sessions, _) = app.call("GET", "/api/me/sessions", Some(&first), None).await;
    assert_eq!(sessions.as_array().unwrap().len(), 2);
    let (s, _, _) = app
        .call("POST", "/api/me/password", Some(&first), Some(json!({"current": "wrong", "new": "anotherpassword"})))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = app
        .call("POST", "/api/me/password", Some(&first), Some(json!({"current": "longpassword", "new": "anotherpassword"})))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _, _) = app.call("GET", "/api/me", Some(&first), None).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = app.call("GET", "/api/me", Some(&second), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn unknown_api_paths_are_404() {
    let app = app().await;
    let (s, _, _) = app.call("GET", "/api/nope", None, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}
