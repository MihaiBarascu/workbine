use laravel::http::client;
use laravel::prelude::*;
use serde::Deserialize;

use crate::config::workbine::WorkbineConfig;

#[derive(Deserialize)]
struct SiteVerifyResponse {
    success: bool,
    action: Option<String>,
    hostname: Option<String>,
}

pub fn enabled() -> bool {
    laravel::config().section::<WorkbineConfig>().turnstile_enabled
}

pub fn site_key() -> Option<String> {
    let config = laravel::config();
    let cfg = config.section::<WorkbineConfig>();
    if cfg.turnstile_enabled {
        cfg.turnstile_site_key.clone()
    } else {
        None
    }
}

pub async fn validate(token: &str) -> Result<(), (&'static str, &'static str)> {
    let unavailable = (
        "cf-turnstile-response",
        "Verification is temporarily unavailable. Please try again.",
    );
    let config = laravel::config();
    let cfg = config.section::<WorkbineConfig>();
    let secret = cfg.turnstile_secret_key.as_deref().unwrap_or("");
    let site_key = cfg.turnstile_site_key.as_deref().unwrap_or("");
    let app_url = &laravel::config().app.url;
    let hostname = url::Url::parse(app_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string));

    let Some(expected_host) = hostname else {
        return Err(unavailable);
    };
    if secret.is_empty() || site_key.is_empty() {
        return Err(unavailable);
    }

    let response = client::post("https://challenges.cloudflare.com/turnstile/v0/siteverify")
        .timeout(8_i32.seconds())
        .form([("secret", secret), ("response", token)])
        .await
        .map_err(|_| unavailable)?;

    if !response.successful() {
        return Err(unavailable);
    }

    let body: SiteVerifyResponse = response.json().map_err(|_| unavailable)?;
    if !body.success
        || body.action.as_deref() != Some("register")
        || body.hostname.as_deref() != Some(expected_host.as_str())
    {
        return Err((
            "cf-turnstile-response",
            "Please complete the verification again, then create your account.",
        ));
    }

    Ok(())
}
