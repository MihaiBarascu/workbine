use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::auth::{Auth, Authenticated};
use laravel::model::{create, update};
use laravel::prelude::*;
use serde::Deserialize;
use webauthn_rs::prelude::*;

use crate::models::{Passkey, User};
use crate::support::field_error;

#[derive(Deserialize)]
struct RegisterPasskeyInput {
    name: String,
    credential: RegisterPublicKeyCredential,
}

#[derive(Deserialize)]
struct VerifyPasskeyInput {
    credential: PublicKeyCredential,
}

fn build_webauthn() -> laravel::Result<Webauthn> {
    let app_url = &laravel::config().app.url;
    let parsed = Url::parse(app_url).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let rp_id = parsed.host_str().unwrap_or("localhost").to_string();
    let builder = WebauthnBuilder::new(&rp_id, &parsed).map_err(|e| laravel::Error::msg(e.to_string()))?;
    builder
        .rp_name(&laravel::config().app.name)
        .build()
        .map_err(|e| laravel::Error::msg(e.to_string()))
}

fn user_uuid(user_id: i64) -> Uuid {
    let mut bytes = [0u8; 16];
    bytes[8..16].copy_from_slice(&user_id.to_be_bytes());
    Uuid::from_bytes(bytes)
}

pub async fn register_options(
    Authenticated(user): Authenticated<User>,
    session: Session,
) -> laravel::Result<Json<serde_json::Value>> {
    let webauthn = build_webauthn()?;
    let existing = Passkey::query().filter(Passkey::user_id.eq(user.id)).get().await?;

    let exclude: Vec<CredentialID> = existing
        .iter()
        .filter_map(|p| {
            serde_json::from_value::<webauthn_rs::prelude::Passkey>(p.credential.clone())
                .ok()
                .map(|pk| pk.cred_id().clone())
        })
        .collect();

    let (ccr, reg_state) = webauthn
        .start_passkey_registration(
            user_uuid(user.id),
            &user.email,
            &user.name,
            if exclude.is_empty() { None } else { Some(exclude) },
        )
        .map_err(|e| laravel::Error::msg(e.to_string()))?;

    let state_json = serde_json::to_string(&reg_state).map_err(|e| laravel::Error::msg(e.to_string()))?;
    session.put("passkeys.registration_state", state_json);

    Ok(Json(serde_json::json!({
        "options": ccr.public_key,
    })))
}

pub async fn register_store(
    Authenticated(user): Authenticated<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let body_val: serde_json::Value = request.parse()?;
    let input: RegisterPasskeyInput =
        serde_json::from_value(body_val).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 255 {
        return Err(field_error("name", "Please provide a valid passkey name."));
    }

    let Some(state_json) = session.get::<String>("passkeys.registration_state") else {
        laravel::abort!(422, "Passkey registration session expired.");
    };
    session.forget("passkeys.registration_state");

    let reg_state: PasskeyRegistration =
        serde_json::from_str(&state_json).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let webauthn = build_webauthn()?;
    let passkey = webauthn
        .finish_passkey_registration(&input.credential, &reg_state)
        .map_err(|_| laravel::Error::msg("Passkey verification failed."))?;

    let cred_id = URL_SAFE_NO_PAD.encode(passkey.cred_id().as_slice());
    let cred_json = serde_json::to_value(&passkey).map_err(|e| laravel::Error::msg(e.to_string()))?;

    create!(Passkey {
        user_id: user.id,
        name: name.to_string(),
        credential_id: cred_id,
        credential: cred_json,
    })
    .await?;

    Ok(Json(serde_json::json!({
        "ok": true,
    })))
}

pub async fn register_destroy(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    let Some(passkey) = Passkey::find(id).await? else {
        laravel::abort!(404);
    };
    if passkey.user_id != user.id {
        laravel::abort!(403);
    }

    passkey.delete().await?;
    Ok(Redirect::back())
}

pub async fn auth_options(session: Session) -> laravel::Result<Json<serde_json::Value>> {
    let webauthn = build_webauthn()?;
    let (rcr, auth_state) = webauthn
        .start_discoverable_authentication()
        .map_err(|e| laravel::Error::msg(e.to_string()))?;

    let state_json = serde_json::to_string(&auth_state).map_err(|e| laravel::Error::msg(e.to_string()))?;
    session.put("passkeys.authentication_state", state_json);

    Ok(Json(serde_json::json!({
        "options": rcr.public_key,
    })))
}

pub async fn auth_store(
    auth: Auth<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let body_val: serde_json::Value = request.parse()?;
    let input: VerifyPasskeyInput = serde_json::from_value(body_val).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let Some(state_json) = session.get::<String>("passkeys.authentication_state") else {
        laravel::abort!(422, "Passkey authentication session expired.");
    };
    session.forget("passkeys.authentication_state");

    let auth_state = serde_json::from_str(&state_json).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let webauthn = build_webauthn()?;

    let (_user_uid, cred_id) = webauthn
        .identify_discoverable_authentication(&input.credential)
        .map_err(|_| laravel::Error::msg("Invalid passkey credential."))?;
    let cred_id_b64 = URL_SAFE_NO_PAD.encode(cred_id);

    let Some(mut stored) = Passkey::first_where(Passkey::credential_id.eq(&cred_id_b64)).await? else {
        laravel::abort!(422, "Passkey not recognized.");
    };
    let pk: webauthn_rs::prelude::Passkey =
        serde_json::from_value(stored.credential.clone()).map_err(|e| laravel::Error::msg(e.to_string()))?;

    let auth_result = webauthn
        .finish_discoverable_authentication(&input.credential, auth_state, &[(&pk).into()])
        .map_err(|_| laravel::Error::msg("Passkey authentication failed."))?;

    let mut updated_pk = pk;
    updated_pk.update_credential(&auth_result);
    let updated_json = serde_json::to_value(&updated_pk).map_err(|e| laravel::Error::msg(e.to_string()))?;

    update!(stored {
        credential: updated_json,
        last_used_at: Some(laravel::now()),
    })
    .await?;

    let Some(user) = User::find(stored.user_id).await? else {
        laravel::abort!(404);
    };
    auth.login(&user).remember(true).await?;

    Ok(Json(serde_json::json!({
        "redirect": "/topics",
    })))
}

pub async fn confirm_options(
    Authenticated(user): Authenticated<User>,
    session: Session,
) -> laravel::Result<Json<serde_json::Value>> {
    let webauthn = build_webauthn()?;
    let existing = Passkey::query().filter(Passkey::user_id.eq(user.id)).get().await?;

    let creds: Vec<webauthn_rs::prelude::Passkey> = existing
        .iter()
        .filter_map(|p| serde_json::from_value(p.credential.clone()).ok())
        .collect();

    if creds.is_empty() {
        laravel::abort!(422, "No passkeys registered for this account.");
    }

    let (rcr, auth_state) = webauthn
        .start_passkey_authentication(&creds)
        .map_err(|e| laravel::Error::msg(e.to_string()))?;

    let state_json = serde_json::to_string(&auth_state).map_err(|e| laravel::Error::msg(e.to_string()))?;
    session.put("passkeys.confirmation_state", state_json);

    Ok(Json(serde_json::json!({
        "options": rcr.public_key,
    })))
}

pub async fn confirm_store(
    Authenticated(user): Authenticated<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let body_val: serde_json::Value = request.parse()?;
    let input: VerifyPasskeyInput = serde_json::from_value(body_val).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let Some(state_json) = session.get::<String>("passkeys.confirmation_state") else {
        laravel::abort!(422, "Passkey confirmation session expired.");
    };
    session.forget("passkeys.confirmation_state");

    let auth_state: PasskeyAuthentication =
        serde_json::from_str(&state_json).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let webauthn = build_webauthn()?;

    let auth_result = webauthn
        .finish_passkey_authentication(&input.credential, &auth_state)
        .map_err(|_| laravel::Error::msg("Passkey confirmation failed."))?;

    let cred_id_b64 = URL_SAFE_NO_PAD.encode(auth_result.cred_id().as_slice());
    if let Some(mut stored) =
        Passkey::first_where(Passkey::user_id.eq(user.id) & Passkey::credential_id.eq(&cred_id_b64)).await?
        && let Ok(mut pk) = serde_json::from_value::<webauthn_rs::prelude::Passkey>(stored.credential.clone())
    {
        pk.update_credential(&auth_result);
        if let Ok(updated_json) = serde_json::to_value(&pk) {
            let _ = update!(stored {
                credential: updated_json,
                last_used_at: Some(laravel::now()),
            })
            .await;
        }
    }

    session.put("auth.password_confirmed_at", laravel::now().timestamp().as_second());
    let redirect = session
        .get::<String>("url.intended")
        .unwrap_or_else(|| "/settings/security".to_string());

    Ok(Json(serde_json::json!({
        "redirect": redirect,
    })))
}

pub async fn well_known() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "enroll": "/settings/security",
        "manage": "/settings/security",
    }))
}
