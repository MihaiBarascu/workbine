use laravel::auth::Authenticated;
use laravel::hash::{self, Password};
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use serde::Serialize;

use crate::models::{Passkey, User};
use crate::support::field_error;

#[derive(Serialize)]
struct PasskeyView {
    id: i64,
    name: String,
    authenticator: Option<String>,
    created_at_diff: String,
    last_used_at_diff: Option<String>,
}

pub async fn edit(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<Response> {
    let confirmed_at = session.get::<i64>("auth.password_confirmed_at");
    let now_ts = laravel::now().timestamp().as_second();
    if confirmed_at.is_none_or(|ts| now_ts - ts > 10800) {
        session.put("url.intended", "/settings/security");
        return Ok(Redirect::to("/user/confirm-password").into_response());
    }

    let passkeys: Vec<PasskeyView> = Passkey::query()
        .filter(Passkey::user_id.eq(user.id))
        .order_by(Passkey::created_at.desc())
        .get()
        .await?
        .into_iter()
        .map(|p| PasskeyView {
            id: p.id,
            name: p.name,
            authenticator: None,
            created_at_diff: p.created_at.to_string(),
            last_used_at_diff: p.last_used_at.map(|t| t.to_string()),
        })
        .collect();

    Ok(inertia::render(
        "settings/security",
        props! {
            canManageTwoFactor => true,
            canManagePasskeys => true,
            passkeys => passkeys,
            passwordRules => "min:8",
            twoFactorEnabled => user.has_two_factor_enabled(),
            requiresConfirmation => true,
        },
    )
    .into_response())
}

pub async fn update(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
    let payload: serde_json::Value = request.parse()?;
    let current = payload.get("current_password").and_then(|v| v.as_str()).unwrap_or("");
    let password = payload.get("password").and_then(|v| v.as_str()).unwrap_or("");
    let confirmation = payload
        .get("password_confirmation")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    if current.is_empty() || !hash::check(&Password::from(current.to_string()), &user.password).await {
        return Err(field_error(
            "current_password",
            "The provided password does not match your current password.",
        ));
    }
    if password.len() < 8 {
        return Err(field_error("password", "Password must be at least 8 characters."));
    }
    if confirmation != password {
        return Err(field_error(
            "password_confirmation",
            "The password confirmation does not match.",
        ));
    }

    let new_pw = Password::from(password.to_string());
    update!(user { password: &new_pw }).await?;

    inertia::flash(
        "toast",
        serde_json::json!({ "type": "success", "message": "Password updated." }),
    )?;

    Ok(Redirect::back())
}

pub async fn appearance() -> Page {
    inertia::render("settings/appearance", props! {})
}
