use laravel::auth::Authenticated;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;

use crate::models::{CommunityNotification, Experience, MediaImage, Method, Topic, User};
use crate::services::{content_moderation, image_uploads};
use crate::support::photos::{self, GalleryTarget, PhotoInput};
use crate::support::{contribution_revision, experience_revision, field_error, rich_text};

#[laravel::query]
pub struct ExperienceIndexQuery {
    pub outcome: Option<String>,
    pub page: Option<u32>,
}

pub async fn index(
    Params((slug, method_id)): Params<(String, i64)>,
    Query(q): Query<ExperienceIndexQuery>,
) -> laravel::Result<Redirect> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };
    let Some(method) =
        Method::first_where(Method::id.eq(method_id) & Method::topic_id.eq(topic.id) & Method::hidden_at.is_null())
            .await?
    else {
        laravel::abort!(404);
    };

    let outcome = match q.outcome.as_deref() {
        Some("worked") => Some("worked"),
        Some("partly") => Some("partly"),
        Some("did_not_work") => Some("did_not_work"),
        _ => None,
    };

    let mut params = Vec::new();
    if let Some(o) = outcome {
        params.push(format!("outcome={o}"));
    }
    if let Some(p) = q.page.filter(|&p| p > 0) {
        params.push(format!("page={p}"));
    }
    let qs = if params.is_empty() {
        String::new()
    } else {
        format!("?{}", params.join("&"))
    };

    Ok(Redirect::to(format!(
        "/topics/{}/methods/{}{qs}",
        topic.slug, method.id
    )))
}

pub async fn create(Params((slug, method_id)): Params<(String, i64)>) -> laravel::Result<Redirect> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };
    let Some(method) =
        Method::first_where(Method::id.eq(method_id) & Method::topic_id.eq(topic.id) & Method::hidden_at.is_null())
            .await?
    else {
        laravel::abort!(404);
    };

    Ok(Redirect::to(format!(
        "/topics/{}/methods/{}#share",
        topic.slug, method.id
    )))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params((slug, method_id)): Params<(String, i64)>,
    request: Request,
) -> laravel::Result<Redirect> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };
    let Some(mut method) =
        Method::first_where(Method::id.eq(method_id) & Method::topic_id.eq(topic.id) & Method::hidden_at.is_null())
            .await?
    else {
        laravel::abort!(404);
    };

    let payload: serde_json::Value = request.parse()?;
    let outcome = payload
        .get("outcome")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if !matches!(outcome.as_str(), "worked" | "partly" | "did_not_work") {
        return Err(field_error("outcome", "Please select an outcome."));
    }

    let raw_doc = payload.get("body_document").and_then(|v| v.as_str());
    let (body_doc, body) = if let Some((doc, plain)) = rich_text::prepare(raw_doc, "body")? {
        (Some(doc), plain)
    } else {
        (
            None,
            payload
                .get("body")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
        )
    };
    if body.is_empty() || body.chars().count() > 5000 {
        return Err(field_error(
            "body",
            "Please share your experience (up to 5000 characters).",
        ));
    }

    let evidence_url = payload
        .get("evidence_url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref u) = evidence_url
        && (!rich_text::valid_link(u) || u.starts_with("mailto:"))
    {
        return Err(field_error(
            "evidence_url",
            "Please enter a valid http:// or https:// URL.",
        ));
    }

    let tried_on: Option<Date> = payload
        .get("tried_on")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<Date>())
        .transpose()
        .map_err(|_| field_error("tried_on", "Please enter a valid date."))?;

    let method_revision = payload.get("method_revision").and_then(|v| v.as_str()).unwrap_or("");
    let exp_revision = payload
        .get("experience_revision")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let photos_present = payload
        .get("photos_present")
        .and_then(|v| v.as_bool().or_else(|| v.as_str().map(|s| s == "1" || s == "true")))
        .unwrap_or(false);
    let mut exp_photos: Vec<PhotoInput> = Vec::new();
    if let Some(arr) = payload.get("photos").and_then(|v| v.as_array()) {
        for item in arr {
            if let Ok(p) = serde_json::from_value::<PhotoInput>(item.clone()) {
                exp_photos.push(p);
            }
        }
        photos::validate_inputs(&exp_photos, "photos")?;
    }

    let existing =
        Experience::first_where(Experience::method_id.eq(method.id) & Experience::user_id.eq(user.id)).await?;
    if existing.as_ref().is_some_and(|e| e.hidden_at.is_some()) {
        laravel::abort!(403);
    }

    experience_revision::assert_matches(existing.as_ref(), exp_revision).await?;

    let captions_joined = photos::captions_text(&exp_photos);
    content_moderation::check_text(
        Some(&user),
        &[
            ("body", &body),
            ("evidence_url", evidence_url.as_deref().unwrap_or("")),
            ("photo_captions", &captions_joined),
        ],
        &format!("experience:{}", method.id),
        "body",
        None,
    )
    .await?;

    let current_method_rev = contribution_revision::method_token(&method).await?;
    if current_method_rev != method_revision {
        return Err(field_error(
            "method_revision",
            "The method changed while you were writing. Review the method before sharing your result.",
        ));
    }

    let (saved_exp, was_created) = if let Some(mut exp) = existing {
        update!(exp {
            outcome: outcome,
            body: body,
            body_document: body_doc,
            evidence_url: evidence_url,
            tried_on: tried_on,
        })
        .await?;
        (exp, false)
    } else {
        let exp = create!(Experience {
            method_id: method.id,
            user_id: user.id,
            outcome,
            body,
            body_document: body_doc,
            evidence_url,
            tried_on,
        })
        .await?;
        (exp, true)
    };

    if photos_present {
        photos::sync(GalleryTarget::Experience(saved_exp.id), user.id, &exp_photos, "photos").await?;
    }

    if was_created && method.user_id != user.id && method.protected_at.is_none() {
        let _ = update!(method {
            protected_at: Some(laravel::now().timestamp())
        })
        .await;
    }

    if was_created && saved_exp.user_id != method.user_id {
        let _ = create!(CommunityNotification {
            user_id: method.user_id,
            actor_id: saved_exp.user_id,
            method_id: method.id,
            experience_id: Some(saved_exp.id),
        })
        .await;
    }

    inertia::flash(
        "toast",
        serde_json::json!({ "type": "success", "message": "Your response has been saved." }),
    )?;

    Ok(Redirect::to(format!(
        "/topics/{}/methods/{}#experiences",
        topic.slug, method.id
    )))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params((slug, method_id)): Params<(String, i64)>,
    request: Request,
) -> laravel::Result<Redirect> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };
    let Some(method) =
        Method::first_where(Method::id.eq(method_id) & Method::topic_id.eq(topic.id) & Method::hidden_at.is_null())
            .await?
    else {
        laravel::abort!(404);
    };

    let payload: serde_json::Value = request.parse()?;
    let exp_revision = payload
        .get("experience_revision")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if exp_revision.is_empty() || exp_revision.len() > 64 {
        return Err(field_error("experience_revision", "Invalid revision."));
    }

    let existing =
        Experience::first_where(Experience::method_id.eq(method.id) & Experience::user_id.eq(user.id)).await?;
    experience_revision::assert_matches(existing.as_ref(), exp_revision).await?;

    if let Some(exp) = existing {
        let photos = MediaImage::query()
            .filter(MediaImage::gallery_experience_id.eq(exp.id))
            .get()
            .await?;
        for mut photo in photos {
            let _ = update!(photo {
                gallery_experience_id: None::<i64>,
                pending_deletion: true,
            })
            .await;
            image_uploads::discard(Some(photo)).await;
        }
        exp.delete().await?;
    }

    inertia::flash(
        "toast",
        serde_json::json!({ "type": "success", "message": "Your response has been removed." }),
    )?;

    Ok(Redirect::to(format!(
        "/topics/{}/methods/{}#experiences",
        topic.slug, method.id
    )))
}
