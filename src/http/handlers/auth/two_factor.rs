use laravel::auth::{Auth, Authenticated};
use laravel::crypt;
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use rand::Rng;
use totp_rs::{Algorithm, Secret, TOTP};

use crate::models::User;
use crate::support::field_error;

#[laravel::input]
#[validate(anyone)]
pub struct TwoFactorChallengeInput {
    pub code: Option<String>,
    pub recovery_code: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmTwoFactorInput {
    pub code: String,
}

pub async fn challenge_create() -> Page {
    inertia::render("auth/two-factor-challenge", props! {})
}

pub async fn challenge_store(auth: Auth<User>, session: Session, request: Request) -> laravel::Result<Redirect> {
    let form: TwoFactorChallengeInput = request.parse()?;
    let user_id = session.get::<i64>("login.id");
    let remember = session.get::<bool>("login.remember").unwrap_or(false);

    let Some(user_id) = user_id else {
        return Ok(Redirect::to("/login"));
    };
    let Some(mut user) = User::find(user_id).await? else {
        return Ok(Redirect::to("/login"));
    };

    if let Some(code) = form.code.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let Some(enc_secret) = user.two_factor_secret.as_deref() else {
            return Err(field_error("code", "Two-factor authentication is not configured."));
        };
        let secret_b32 = decrypt_or_raw(enc_secret);
        let totp = build_totp(&user.email, &secret_b32)?;
        if !totp.check_current(code).unwrap_or(false) {
            return Err(field_error(
                "code",
                "The provided two factor authentication code was invalid.",
            ));
        }
    } else if let Some(recovery) = form.recovery_code.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let mut codes = load_recovery_codes(&user);
        let Some(pos) = codes.iter().position(|c| c == recovery) else {
            return Err(field_error(
                "recovery_code",
                "The provided two factor recovery code was invalid.",
            ));
        };
        codes.remove(pos);
        let json_str = serde_json::to_string(&codes).map_err(|e| laravel::Error::msg(e.to_string()))?;
        let encrypted = crypt::encrypt_string(&json_str)?;
        update!(user {
            two_factor_recovery_codes: Some(encrypted)
        })
        .await?;
    } else {
        return Err(field_error("code", "Please enter an authentication or recovery code."));
    }

    session.forget("login.id");
    session.forget("login.remember");
    auth.login(&user).remember(remember).await?;

    Ok(Redirect::to("/topics"))
}

pub async fn enable(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect> {
    let secret = Secret::generate_secret();
    let secret_b32 = secret.to_encoded().to_string();
    let enc_secret = crypt::encrypt_string(&secret_b32)?;

    let codes = generate_recovery_codes();
    let codes_json = serde_json::to_string(&codes).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let enc_codes = crypt::encrypt_string(&codes_json)?;

    update!(user {
        two_factor_secret: Some(enc_secret),
        two_factor_recovery_codes: Some(enc_codes),
        two_factor_confirmed_at: None::<laravel::time::Timestamp>,
    })
    .await?;

    Ok(Redirect::back())
}

pub async fn disable(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect> {
    update!(user {
        two_factor_secret: None::<String>,
        two_factor_recovery_codes: None::<String>,
        two_factor_confirmed_at: None::<laravel::time::Timestamp>,
    })
    .await?;

    Ok(Redirect::back())
}

pub async fn confirm(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
    let form: ConfirmTwoFactorInput = request.parse()?;
    let Some(enc_secret) = user.two_factor_secret.as_deref() else {
        return Err(field_error("code", "Two-factor authentication has not been enabled."));
    };

    let secret_b32 = decrypt_or_raw(enc_secret);
    let totp = build_totp(&user.email, &secret_b32)?;
    if !totp.check_current(form.code.trim()).unwrap_or(false) {
        return Err(field_error(
            "code",
            "The provided two factor authentication code was invalid.",
        ));
    }

    update!(user {
        two_factor_confirmed_at: Some(laravel::now())
    })
    .await?;

    Ok(Redirect::back())
}

pub async fn qr_code(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<serde_json::Value>> {
    let Some(enc_secret) = user.two_factor_secret.as_deref() else {
        laravel::abort!(404);
    };
    let secret_b32 = decrypt_or_raw(enc_secret);
    let totp = build_totp(&user.email, &secret_b32)?;
    let url = totp.get_url();
    let svg = totp_qr_svg(&url)?;

    Ok(Json(serde_json::json!({
        "svg": svg,
        "url": url,
    })))
}

pub async fn secret_key(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<serde_json::Value>> {
    let Some(enc_secret) = user.two_factor_secret.as_deref() else {
        laravel::abort!(404);
    };
    let secret_b32 = decrypt_or_raw(enc_secret);

    Ok(Json(serde_json::json!({
        "secretKey": secret_b32,
    })))
}

pub async fn recovery_codes(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Vec<String>>> {
    let codes = load_recovery_codes(&user);
    Ok(Json(codes))
}

pub async fn regenerate_recovery_codes(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect> {
    let codes = generate_recovery_codes();
    let codes_json = serde_json::to_string(&codes).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let enc_codes = crypt::encrypt_string(&codes_json)?;
    update!(user {
        two_factor_recovery_codes: Some(enc_codes)
    })
    .await?;

    Ok(Redirect::back())
}

fn build_totp(email: &str, secret_b32: &str) -> laravel::Result<TOTP> {
    let secret = Secret::Encoded(secret_b32.to_string())
        .to_bytes()
        .map_err(|e| laravel::Error::msg(e.to_string()))?;

    TOTP::new(
        Algorithm::SHA1,
        6,
        1,
        30,
        secret,
        Some(laravel::config().app.name.clone()),
        email.to_string(),
    )
    .map_err(|e| laravel::Error::msg(e.to_string()))
}

fn totp_qr_svg(url: &str) -> laravel::Result<String> {
    use qrcodegen::{QrCode, QrCodeEcc};
    let qr = QrCode::encode_text(url, QrCodeEcc::Medium).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let size = qr.size();
    let mut path = String::new();
    for y in 0..size {
        for x in 0..size {
            if qr.get_module(x, y) {
                path.push_str(&format!("M{x},{y}h1v1h-1z"));
            }
        }
    }
    Ok(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="#ffffff"/><path d="{path}" fill="#000000"/></svg>"##
    ))
}

fn decrypt_or_raw(value: &str) -> String {
    crypt::decrypt_string(value).unwrap_or_else(|_| value.to_string())
}

fn load_recovery_codes(user: &User) -> Vec<String> {
    let Some(raw) = user.two_factor_recovery_codes.as_deref() else {
        return Vec::new();
    };
    let decrypted = decrypt_or_raw(raw);
    serde_json::from_str(&decrypted).unwrap_or_default()
}

fn generate_recovery_codes() -> Vec<String> {
    let mut rng = rand::thread_rng();
    (0..8)
        .map(|_| {
            let a: String = (0..10)
                .map(|_| {
                    let idx = rng.gen_range(0..36);
                    b"0123456789abcdefghijklmnopqrstuvwxyz"[idx] as char
                })
                .collect();
            let b: String = (0..10)
                .map(|_| {
                    let idx = rng.gen_range(0..36);
                    b"0123456789abcdefghijklmnopqrstuvwxyz"[idx] as char
                })
                .collect();
            format!("{a}-{b}")
        })
        .collect()
}
