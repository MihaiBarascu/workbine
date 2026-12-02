use std::collections::HashMap;

use laravel::auth::{Auth, Authenticated};
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage;
use laravel::str::Uuid;
use serde::Serialize;

use crate::models::{CommunityNotification, Experience, MediaImage, Method, MethodUpdate, Topic, User};
use crate::services::content_moderation;
use crate::support::photos::{self, GalleryTarget, PhotoInput};
use crate::support::{contribution_revision, experience_revision, field_error, rich_text};

#[laravel::query]
pub struct MethodShowQuery {
    pub outcome: Option<String>,
    #[default = 1]
    #[validate(min_value(1))]
    pub page: u32,
}

#[derive(Serialize)]
struct MemberRef {
    id: i64,
    name: String,
    username: Option<String>,
    avatar_url: Option<String>,
}

#[derive(Serialize)]
struct MethodUpdateItem {
    id: i64,
    body: String,
    created_at: String,
}

#[derive(Serialize)]
struct ExperienceItem {
    id: i64,
    outcome: String,
    body: String,
    body_document: Option<serde_json::Value>,
    evidence_url: Option<String>,
    photos: Vec<photos::GalleryPhoto>,
    tried_on: Option<String>,
    created_at: String,
    updated_at: String,
    user: MemberRef,
}

pub async fn redirect_update(Params((slug, update_id)): Params<(String, i64)>) -> laravel::Result<Redirect> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };
    let Some(mu) = MethodUpdate::find(update_id).await? else {
        laravel::abort!(404);
    };
    let Some(method) =
        Method::first_where(Method::id.eq(mu.method_id) & Method::topic_id.eq(topic.id) & Method::hidden_at.is_null())
            .await?
    else {
        laravel::abort!(404);
    };

    Ok(Redirect::to(format!(
        "/topics/{}/methods/{}#method-update-{}",
        topic.slug, method.id, mu.id
    )))
}

pub async fn show(
    auth: Auth<User>,
    Params((slug, method_id)): Params<(String, i64)>,
    Query(q): Query<MethodShowQuery>,
) -> laravel::Result<Page> {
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
        Some("worked") => "worked",
        Some("partly") => "partly",
        Some("did_not_work") => "did_not_work",
        _ => "all",
    };

    let mut exp_query =
        Experience::query().filter(Experience::method_id.eq(method.id) & Experience::hidden_at.is_null());
    if outcome != "all" {
        exp_query = exp_query.filter(Experience::outcome.eq(outcome));
    }
    let exp_page = exp_query
        .order_by(Experience::updated_at.desc())
        .order_by(Experience::id.desc())
        .paginate(10)
        .await?;

    let serialized_exps = serialize_experiences(exp_page.items()).await?;
    let mut exp_iter = serialized_exps.into_iter();
    let experiences = exp_page.map(|_| exp_iter.next().expect("aligned experiences"));

    let worked_count = Experience::query()
        .filter(
            Experience::method_id.eq(method.id) & Experience::hidden_at.is_null() & Experience::outcome.eq("worked"),
        )
        .count()
        .await? as i64;
    let partly_count = Experience::query()
        .filter(
            Experience::method_id.eq(method.id) & Experience::hidden_at.is_null() & Experience::outcome.eq("partly"),
        )
        .count()
        .await? as i64;
    let did_not_work_count = Experience::query()
        .filter(
            Experience::method_id.eq(method.id)
                & Experience::hidden_at.is_null()
                & Experience::outcome.eq("did_not_work"),
        )
        .count()
        .await? as i64;

    let viewer_id = auth.user().await?.map(|u| u.id);
    let own = if let Some(uid) = viewer_id {
        Experience::first_where(
            Experience::method_id.eq(method.id) & Experience::user_id.eq(uid) & Experience::hidden_at.is_null(),
        )
        .await?
    } else {
        None
    };

    let own_hidden = if let Some(uid) = viewer_id
        && own.is_none()
    {
        Experience::first_where(
            Experience::method_id.eq(method.id) & Experience::user_id.eq(uid) & Experience::hidden_at.is_not_null(),
        )
        .await?
    } else {
        None
    };

    let own_experience_val = if let Some(ref o) = own {
        let mut item = serialize_experiences(std::slice::from_ref(o)).await?.pop().unwrap();
        let raw_photos = MediaImage::query()
            .filter(MediaImage::gallery_experience_id.eq(o.id))
            .order_by(MediaImage::position.asc())
            .order_by(MediaImage::id.asc())
            .get()
            .await?;
        item.photos = photos::serialize(&raw_photos, true).await;
        let rev = experience_revision::token(Some(o)).await?;
        let mut val = serde_json::to_value(item).unwrap();
        val.as_object_mut()
            .unwrap()
            .insert("revision".to_string(), serde_json::Value::String(rev));
        Some(val)
    } else {
        None
    };

    let own_hidden_rev = if let Some(ref h) = own_hidden {
        Some(experience_revision::token(Some(h)).await?)
    } else {
        None
    };

    let method_author = User::find(method.user_id).await?;
    let method_avatar = resolve_avatar(method_author.as_ref().and_then(|u| u.avatar_image_id)).await;
    let method_photos_raw = MediaImage::query()
        .filter(MediaImage::gallery_method_id.eq(method.id))
        .order_by(MediaImage::position.asc())
        .order_by(MediaImage::id.asc())
        .get()
        .await?;
    let method_photos = photos::serialize(&method_photos_raw, false).await;
    let updates: Vec<MethodUpdateItem> = MethodUpdate::query()
        .filter(MethodUpdate::method_id.eq(method.id))
        .order_by(MethodUpdate::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|u| MethodUpdateItem {
            id: u.id,
            body: u.body,
            created_at: u.created_at.to_string(),
        })
        .collect();
    let method_rev = contribution_revision::method_token(&method).await?;
    let app_cfg = laravel::config();
    let base_url = app_cfg.app.url.trim_end_matches('/');
    let canonical_url = format!("{base_url}/topics/{}/methods/{}", topic.slug, method.id);

    Ok(inertia::render(
        "topics/method-show",
        props! {
            topic => serde_json::json!({
                "id": topic.id,
                "title": topic.title,
                "slug": topic.slug,
            }),
            method => serde_json::json!({
                "id": method.id,
                "title": method.title,
                "body": method.body,
                "body_document": method.body_document,
                "photos": method_photos,
                "protected_at": method.protected_at.map(|t| t.to_string()),
                "updates": updates,
                "source_url": method.source_url,
                "created_at": method.created_at.to_string(),
                "updated_at": method.updated_at.to_string(),
                "revision": method_rev,
                "experiences_count": worked_count + partly_count + did_not_work_count,
                "worked_count": worked_count,
                "partly_count": partly_count,
                "user": {
                    "id": method.user_id,
                    "name": method_author.as_ref().map(|u| u.name.clone()).unwrap_or_default(),
                    "username": method_author.as_ref().and_then(|u| u.username.clone()),
                    "avatar_url": method_avatar,
                },
            }),
            canonicalUrl => canonical_url,
            experiences => experiences,
            outcome => outcome,
            ownExperience => own_experience_val,
            ownExperienceHidden => own_hidden.is_some(),
            ownExperienceHiddenRevision => own_hidden_rev,
            summary => serde_json::json!({
                "worked": worked_count,
                "partly": partly_count,
                "did_not_work": did_not_work_count,
            }),
        },
    ))
}

pub async fn create(Params(slug): Params<String>) -> laravel::Result<Page> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };

    Ok(inertia::render(
        "topics/method-create",
        props! {
            topic => serde_json::json!({
                "id": topic.id,
                "title": topic.title,
                "slug": topic.slug,
            }),
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(slug): Params<String>,
    request: Request,
) -> laravel::Result<Redirect> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };

    let payload: serde_json::Value = request.parse()?;
    let title = payload
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if title.is_empty() || title.chars().count() > 160 {
        return Err(field_error(
            "title",
            "Please enter a method title (up to 160 characters).",
        ));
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
    if body.is_empty() || body.chars().count() > 10000 {
        return Err(field_error(
            "body",
            "Please describe the method (up to 10000 characters).",
        ));
    }

    let source_url = payload
        .get("source_url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref u) = source_url
        && (!rich_text::valid_link(u) || u.starts_with("mailto:"))
    {
        return Err(field_error(
            "source_url",
            "Please enter a valid http:// or https:// URL.",
        ));
    }

    let mut method_photos: Vec<PhotoInput> = Vec::new();
    if let Some(arr) = payload.get("photos").and_then(|v| v.as_array()) {
        for item in arr {
            if let Ok(p) = serde_json::from_value::<PhotoInput>(item.clone()) {
                method_photos.push(p);
            }
        }
        photos::validate_inputs(&method_photos, "photos")?;
    }

    let captions_joined = photos::captions_text(&method_photos);
    content_moderation::check_text(
        Some(&user),
        &[
            ("title", &title),
            ("body", &body),
            ("source_url", source_url.as_deref().unwrap_or("")),
            ("photo_captions", &captions_joined),
        ],
        &format!("method:new:{}", topic.id),
        "body",
        None,
    )
    .await?;

    let method = create!(Method {
        topic_id: topic.id,
        user_id: user.id,
        title,
        body,
        body_document: body_doc,
        source_url,
    })
    .await?;

    photos::sync(GalleryTarget::Method(method.id), user.id, &method_photos, "photos").await?;

    if method.user_id != topic.user_id {
        let _ = create!(CommunityNotification {
            user_id: topic.user_id,
            actor_id: method.user_id,
            method_id: method.id,
        })
        .await;
    }

    inertia::flash(
        "toast",
        serde_json::json!({ "type": "success", "message": "Method created." }),
    )?;

    Ok(Redirect::to(format!("/topics/{}/methods/{}", topic.slug, method.id)))
}

pub async fn edit(
    Authenticated(user): Authenticated<User>,
    Params((slug, method_id)): Params<(String, i64)>,
) -> laravel::Result<Page> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };
    let Some(method) =
        Method::first_where(Method::id.eq(method_id) & Method::topic_id.eq(topic.id) & Method::hidden_at.is_null())
            .await?
    else {
        laravel::abort!(404);
    };
    if user.id != method.user_id {
        laravel::abort!(403);
    }

    let raw_photos = MediaImage::query()
        .filter(MediaImage::gallery_method_id.eq(method.id))
        .order_by(MediaImage::position.asc())
        .order_by(MediaImage::id.asc())
        .get()
        .await?;
    let serialized_photos = photos::serialize(&raw_photos, true).await;
    let revision = contribution_revision::method_token(&method).await?;

    Ok(inertia::render(
        "topics/method-edit",
        props! {
            topic => serde_json::json!({
                "id": topic.id,
                "title": topic.title,
                "slug": topic.slug,
            }),
            method => serde_json::json!({
                "id": method.id,
                "title": method.title,
                "body": method.body,
                "body_document": method.body_document,
                "source_url": method.source_url,
                "protected_at": method.protected_at.map(|t| t.to_string()),
                "photos": serialized_photos,
            }),
            submissionId => Uuid::new_v4().to_string(),
            revision => revision,
        },
    ))
}

pub async fn update(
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
    if user.id != method.user_id {
        laravel::abort!(403);
    }

    let payload: serde_json::Value = request.parse()?;
    let title = payload
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if title.is_empty() || title.chars().count() > 160 {
        return Err(field_error(
            "title",
            "Please enter a method title (up to 160 characters).",
        ));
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
    if body.is_empty() || body.chars().count() > 10000 {
        return Err(field_error(
            "body",
            "Please describe the method (up to 10000 characters).",
        ));
    }

    let source_url = payload
        .get("source_url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let revision = payload.get("revision").and_then(|v| v.as_str()).unwrap_or("");
    let photos_present = payload
        .get("photos_present")
        .and_then(|v| v.as_bool().or_else(|| v.as_str().map(|s| s == "1" || s == "true")))
        .unwrap_or(false);
    let mut method_photos: Vec<PhotoInput> = Vec::new();
    if let Some(arr) = payload.get("photos").and_then(|v| v.as_array()) {
        for item in arr {
            if let Ok(p) = serde_json::from_value::<PhotoInput>(item.clone()) {
                method_photos.push(p);
            }
        }
        photos::validate_inputs(&method_photos, "photos")?;
    }

    let captions_joined = photos::captions_text(&method_photos);
    content_moderation::check_text(
        Some(&user),
        &[
            ("title", &title),
            ("body", &body),
            ("source_url", source_url.as_deref().unwrap_or("")),
            ("photo_captions", &captions_joined),
        ],
        &format!("method:{}", method.id),
        "body",
        None,
    )
    .await?;

    if method.protected_at.is_some() {
        return Err(field_error(
            "revision",
            "Someone has tried this method. The original is preserved; add a dated update instead.",
        ));
    }

    let current_rev = contribution_revision::method_token(&method).await?;
    if current_rev != revision {
        return Err(field_error(
            "revision",
            "This method changed after you opened the editor. Copy your changes, then reload the latest version before saving.",
        ));
    }

    update!(method {
        title: title,
        body: body,
        body_document: body_doc,
        source_url: source_url,
    })
    .await?;

    if photos_present {
        photos::sync(GalleryTarget::Method(method.id), user.id, &method_photos, "photos").await?;
    }

    inertia::flash(
        "toast",
        serde_json::json!({ "type": "success", "message": "Method updated." }),
    )?;

    Ok(Redirect::to(format!("/topics/{}/methods/{}", topic.slug, method.id)))
}

pub async fn add_update(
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
    if user.id != method.user_id {
        laravel::abort!(403);
    }

    let payload: serde_json::Value = request.parse()?;
    let body = payload
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if body.is_empty() || body.chars().count() > 5000 {
        return Err(field_error("body", "Please enter an update (up to 5000 characters)."));
    }
    let sub_str = payload.get("submission_id").and_then(|v| v.as_str()).unwrap_or("");
    let submission_id =
        Uuid::parse_str(sub_str).map_err(|_| field_error("submission_id", "Invalid submission identifier."))?;

    content_moderation::check_text(
        Some(&user),
        &[("body", &body)],
        &format!("method:update:{}", method.id),
        "body",
        None,
    )
    .await?;

    if method.protected_at.is_none() {
        return Err(field_error(
            "body",
            "This method can still be edited. Edit the original before it receives an experience.",
        ));
    }

    let created = if let Some(existing) =
        MethodUpdate::first_where(MethodUpdate::method_id.eq(method.id) & MethodUpdate::submission_id.eq(submission_id))
            .await?
    {
        if existing.body != body {
            return Err(field_error(
                "submission_id",
                "An earlier version of this update was already published. Your current text has not been published. You can use this draft for a new update.",
            ));
        }
        false
    } else {
        create!(MethodUpdate {
            method_id: method.id,
            submission_id,
            body,
        })
        .await?;
        true
    };

    inertia::flash(
        "toast",
        serde_json::json!({
            "type": "success",
            "message": if created { "Update added." } else { "This update was already published." },
        }),
    )?;

    Ok(Redirect::to(format!("/topics/{}/methods/{}", topic.slug, method.id)))
}

async fn serialize_experiences(exps: &[Experience]) -> laravel::Result<Vec<ExperienceItem>> {
    if exps.is_empty() {
        return Ok(Vec::new());
    }
    let uids: Vec<i64> = exps.iter().map(|e| e.user_id).collect();
    let users = User::query().filter(User::id.is_in(uids)).get().await?;
    let user_map: HashMap<i64, User> = users.into_iter().map(|u| (u.id, u)).collect();

    let mut out = Vec::with_capacity(exps.len());
    for e in exps {
        let author = user_map.get(&e.user_id);
        let avatar_url = resolve_avatar(author.and_then(|u| u.avatar_image_id)).await;
        let raw_photos = MediaImage::query()
            .filter(MediaImage::gallery_experience_id.eq(e.id))
            .order_by(MediaImage::position.asc())
            .order_by(MediaImage::id.asc())
            .get()
            .await?;
        let gallery = photos::serialize(&raw_photos, false).await;

        out.push(ExperienceItem {
            id: e.id,
            outcome: e.outcome.clone(),
            body: e.body.clone(),
            body_document: e.body_document.clone(),
            evidence_url: e.evidence_url.clone(),
            photos: gallery,
            tried_on: e.tried_on.map(|d| d.to_string()),
            created_at: e.created_at.to_string(),
            updated_at: e.updated_at.to_string(),
            user: MemberRef {
                id: e.user_id,
                name: author.map(|u| u.name.clone()).unwrap_or_default(),
                username: author.and_then(|u| u.username.clone()),
                avatar_url,
            },
        });
    }
    Ok(out)
}

async fn resolve_avatar(avatar_image_id: Option<i64>) -> Option<String> {
    let id = avatar_image_id?;
    let img = MediaImage::find(id).await.ok().flatten()?;
    storage::disk(&img.disk).ok()?.url(&img.path).await.ok()
}
