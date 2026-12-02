use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use laravel::db;
use laravel::http::client;
use laravel::model::create;
use laravel::prelude::*;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::Sha256;

use crate::config::workbine::WorkbineConfig;
use crate::models::{ModerationReview, User};
use crate::support::field_error;

const POLICY: &str = "workbine-v1";
const MODEL: &str = "omni-moderation-latest";
const REVIEW_DAYS: i64 = 30;
const REVIEWS_PER_USER: u64 = 20;
const REVIEW_CATEGORIES: &[&str] = &[
    "sexual",
    "sexual/minors",
    "violence/graphic",
    "hate",
    "hate/threatening",
    "harassment/threatening",
    "illicit/violent",
    "self-harm/instructions",
];

#[derive(Deserialize)]
struct OpenAiModerationResponse {
    results: Option<Vec<OpenAiModerationResult>>,
}

#[derive(Deserialize)]
struct OpenAiModerationResult {
    categories: Option<Map<String, Value>>,
}

pub async fn check_text(
    user: Option<&User>,
    fields: &[(&str, &str)],
    context: &str,
    error_field: &str,
    client_ip: Option<&str>,
) -> laravel::Result<()> {
    let mut map = Map::new();
    let mut sorted: Vec<(&str, &str)> = fields.iter().copied().filter(|(_, v)| !v.trim().is_empty()).collect();
    sorted.sort_by_key(|(k, _)| *k);
    for (k, v) in sorted {
        map.insert(k.to_string(), Value::String(v.to_string()));
    }
    check(user, json!({ "text": map }), context, error_field, client_ip).await
}

pub async fn check_image(user: &User, webp_bytes: &[u8], field: &str) -> laravel::Result<()> {
    let b64 = STANDARD.encode(webp_bytes);
    let context = format!("image:{field}");
    check(Some(user), json!({ "image": b64 }), &context, field, None).await
}

async fn check(
    user: Option<&User>,
    payload: Value,
    context: &str,
    field: &str,
    client_ip: Option<&str>,
) -> laravel::Result<()> {
    if user.is_some_and(|u| u.publishing_suspended_at.is_some()) {
        return Err(field_error(
            field,
            "Publishing is suspended for this account. Contact support to request a review.",
        ));
    }

    let config = laravel::config();
    let cfg = config.section::<WorkbineConfig>();
    if !cfg.moderation_enabled {
        return Ok(());
    }

    let user_id = user.map(|u| u.id);
    let app_cfg = laravel::config();
    let key = app_cfg.app.key.as_deref().unwrap_or("");
    let fp_input = serde_json::to_vec(&json!([POLICY, user_id, context, payload]))
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).map_err(|e| laravel::Error::msg(e.to_string()))?;
    mac.update(&fp_input);
    let fingerprint = hex::encode(mac.finalize().into_bytes());

    let cutoff = laravel::now().timestamp() - (REVIEW_DAYS * 24).hours();
    if user_id.is_some()
        && let Some(review) = ModerationReview::first_where(ModerationReview::fingerprint.eq(&fingerprint)).await?
        && review.created_at > cutoff
    {
        if review.status == "approved" {
            return Ok(());
        }
        return Err(held_error(&review, field));
    }

    let limit_key = match user_id {
        Some(id) => format!("moderation:{id}"),
        None => format!("moderation:guest:{}", client_ip.unwrap_or("unknown")),
    };
    let user_hits: u32 = laravel::cache::get(&limit_key).await.ok().flatten().unwrap_or(0);
    let global_hits: u32 = laravel::cache::get("moderation:global")
        .await
        .ok()
        .flatten()
        .unwrap_or(0);
    if user_hits >= 30 || global_hits >= 200 {
        return Err(unavailable_error(field));
    }
    let _ = laravel::cache::put(&limit_key, user_hits + 1, 60.seconds()).await;
    let _ = laravel::cache::put("moderation:global", global_hits + 1, 60.seconds()).await;

    let flagged = classify(cfg.openai_api_key.as_deref(), &payload).await;
    if let Some(ref cats) = flagged
        && cats.is_empty()
    {
        return Ok(());
    }

    let Some(u) = user else {
        if flagged.is_none() {
            return Err(unavailable_error(field));
        }
        return Err(field_error(
            field,
            "Please choose a different public name. If this seems incorrect, contact support.",
        ));
    };

    let categories_json = Value::Array(flagged.unwrap_or_default().into_iter().map(Value::String).collect());

    // Prune expired snapshots.
    let _ = db::query!("DELETE FROM moderation_reviews WHERE created_at <= {cutoff}")
        .delete()
        .await;

    let review =
        if let Some(existing) = ModerationReview::first_where(ModerationReview::fingerprint.eq(&fingerprint)).await? {
            existing
        } else {
            let count = ModerationReview::query()
                .filter(ModerationReview::user_id.eq(u.id))
                .count()
                .await?;
            if count >= REVIEWS_PER_USER {
                return Err(field_error(
                    field,
                    "The limit for held submissions has been reached. Contact support before submitting more.",
                ));
            }
            create!(ModerationReview {
                user_id: u.id,
                fingerprint,
                context: context.to_string(),
                payload: Some(payload),
                categories: categories_json,
            })
            .await?
        };

    if review.status != "approved" {
        return Err(held_error(&review, field));
    }

    Ok(())
}

async fn classify(api_key: Option<&str>, payload: &Value) -> Option<Vec<String>> {
    let key = api_key.map(str::trim).filter(|s| !s.is_empty())?;
    let input = if let Some(img) = payload.get("image").and_then(|v| v.as_str()) {
        json!([{
            "type": "image_url",
            "image_url": { "url": format!("data:image/webp;base64,{img}") }
        }])
    } else {
        let text_json = serde_json::to_string(payload.get("text").unwrap_or(&Value::Null)).ok()?;
        json!([{ "type": "text", "text": text_json }])
    };

    let response = client::post("https://api.openai.com/v1/moderations")
        .token(key)
        .timeout(12_i32.seconds())
        .json(json!({ "model": MODEL, "input": input }))
        .await
        .ok()?;

    if !response.successful() {
        return None;
    }

    let parsed: OpenAiModerationResponse = response.json().ok()?;
    let results = parsed.results?;
    if results.len() != 1 {
        return None;
    }
    let categories = results[0].categories.as_ref()?;

    let mut flagged = Vec::new();
    for &cat in REVIEW_CATEGORIES {
        let val = categories.get(cat).and_then(|v| v.as_bool())?;
        if val {
            flagged.push(cat.to_string());
        }
    }
    Some(flagged)
}

fn held_error(review: &ModerationReview, field: &str) -> laravel::Error {
    let cats_empty = review.categories.as_array().is_some_and(|a| a.is_empty());

    let msg = if review.status == "rejected" {
        format!(
            "This submission was not approved (reference #{}). Edit it or contact support to request another review.",
            review.id
        )
    } else if cats_empty {
        format!(
            "Automatic checking is unavailable. This submission is awaiting manual review (reference #{}) and has not been published. You can retry after approval.",
            review.id
        )
    } else {
        format!(
            "This submission needs a content review (reference #{}) and has not been published. Your form is unchanged. You can edit it or retry after approval.",
            review.id
        )
    };
    field_error(field, msg)
}

fn unavailable_error(field: &str) -> laravel::Error {
    field_error(
        field,
        "Content checking is temporarily unavailable. Your changes have not been published. Please try again shortly.",
    )
}
