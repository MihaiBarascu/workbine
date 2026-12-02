use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use serde::Serialize;

use crate::config::workbine::WorkbineConfig;
use crate::models::{ContentReport, MediaImage, MethodUpdate, ModerationReview, User};
use crate::services::image_uploads;
use crate::support::{
    field_error, photos,
    report_targets::{self, ReportTarget},
};

#[laravel::query]
pub struct ModerationIndexQuery {
    pub kind: Option<String>,
    pub history: Option<bool>,
    #[default = 1]
    #[validate(min_value(1))]
    pub page: u32,
}

#[derive(Serialize)]
struct ModerationListItem {
    id: i64,
    status: String,
    summary: String,
    created_at: Option<String>,
}

fn require_moderator(user: &User) -> laravel::Result<()> {
    if !laravel::config().section::<WorkbineConfig>().is_moderator(user.id) {
        laravel::abort!(403);
    }
    Ok(())
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(q): Query<ModerationIndexQuery>,
) -> laravel::Result<Page> {
    require_moderator(&user)?;

    let cutoff = laravel::now().timestamp() - (30 * 24).hours();
    let _ = db::query!("DELETE FROM moderation_reviews WHERE created_at <= {cutoff}")
        .delete()
        .await;

    if q.kind.as_deref() == Some("suspended") {
        let up = User::query()
            .filter(User::publishing_suspended_at.is_not_null())
            .order_by(User::id.asc())
            .paginate(20)
            .await?;
        let items = up.map(|u| ModerationListItem {
            id: u.id,
            status: "suspended".to_string(),
            summary: format!("@{}", u.username.as_deref().unwrap_or("")),
            created_at: u.publishing_suspended_at.map(|t| t.to_string()),
        });
        return Ok(inertia::render(
            "moderation/index",
            props! {
                kind => "suspended",
                history => false,
                items => items,
            },
        ));
    }

    let kind = if q.kind.as_deref() == Some("report") {
        "report"
    } else {
        "review"
    };
    let history = q.history.unwrap_or(false);

    let items = if kind == "review" {
        let mut rq = ModerationReview::query().filter(ModerationReview::created_at.gt(cutoff));
        if !history {
            rq = rq.filter(ModerationReview::status.eq("pending"));
        }
        let rp = rq.order_by(ModerationReview::id.asc()).paginate(20).await?;
        serde_json::to_value(rp.map(|r| ModerationListItem {
            id: r.id,
            status: r.status.clone(),
            summary: context_label(&r.context).to_string(),
            created_at: Some(r.created_at.to_string()),
        }))
        .unwrap()
    } else {
        let mut cq = ContentReport::query();
        if !history {
            cq = cq.filter(ContentReport::status.eq("open"));
        }
        let cp = cq.order_by(ContentReport::id.asc()).paginate(20).await?;
        serde_json::to_value(cp.map(|c| ModerationListItem {
            id: c.id,
            status: c.status.clone(),
            summary: format!("{} · {}", c.target_type, c.reason),
            created_at: Some(c.created_at.to_string()),
        }))
        .unwrap()
    };

    Ok(inertia::render(
        "moderation/index",
        props! {
            kind => kind,
            history => history,
            items => items,
        },
    ))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params((kind, id)): Params<(String, i64)>,
) -> laravel::Result<Page> {
    require_moderator(&user)?;
    if !matches!(kind.as_str(), "review" | "report") {
        laravel::abort!(404);
    }

    if kind == "review" {
        let cutoff = laravel::now().timestamp() - (30 * 24).hours();
        let Some(item) =
            ModerationReview::first_where(ModerationReview::id.eq(id) & ModerationReview::created_at.gt(cutoff))
                .await?
        else {
            laravel::abort!(404);
        };
        let payload = item.payload.as_deref().unwrap_or(&serde_json::Value::Null);
        let text = payload.get("text").cloned().unwrap_or_else(|| serde_json::json!({}));
        let images = if payload.get("image").and_then(|v| v.as_str()).is_some() {
            vec![serde_json::json!({ "url": format!("/moderation/review/{id}/image"), "caption": null })]
        } else {
            Vec::new()
        };
        let cats: Vec<String> = item
            .categories
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        let reasons = if cats.is_empty() {
            vec![
                "Automatic checking unavailable — manual review required. No violation has been determined."
                    .to_string(),
            ]
        } else {
            cats
        };
        let author = User::find(item.user_id).await?;
        let note = item.review_note.as_deref().cloned();

        return Ok(inertia::render(
            "moderation/show",
            props! {
                kind => kind,
                item => serde_json::json!({
                    "id": item.id,
                    "status": item.status,
                    "text": text,
                    "images": images,
                    "reasons": reasons,
                    "hidden": false,
                    "photos": 0,
                    "details": null,
                    "note": note,
                    "author": author.map(|a| serde_json::json!({
                        "username": a.username,
                        "suspended": a.publishing_suspended_at.is_some(),
                    })),
                }),
            },
        ));
    }

    let Some(item) = ContentReport::find(id).await? else {
        laravel::abort!(404);
    };
    let target = report_targets::find(&item.target_type, item.target_id, true).await?;
    let (text, images, hidden, photos_count, author_id) = match &target {
        Some(ReportTarget::Topic(t)) => (
            serde_json::json!({
                "title": t.title,
                "description": t.description,
            }),
            Vec::new(),
            t.hidden_at.is_some(),
            image_uploads::contribution_images("topic", t.id).await?.len(),
            Some(t.user_id),
        ),
        Some(ReportTarget::Method(m)) => {
            let updates = MethodUpdate::query()
                .filter(MethodUpdate::method_id.eq(m.id))
                .order_by(MethodUpdate::id.asc())
                .get()
                .await?;
            let dated_updates = updates
                .into_iter()
                .map(|u| format!("{}: {}", u.created_at, u.body))
                .collect::<Vec<_>>()
                .join("\n\n");
            let raw_photos = MediaImage::query()
                .filter(MediaImage::gallery_method_id.eq(m.id))
                .order_by(MediaImage::position.asc())
                .order_by(MediaImage::id.asc())
                .get()
                .await?;
            let gallery = photos::serialize(&raw_photos, false).await;
            let imgs: Vec<serde_json::Value> = gallery
                .into_iter()
                .map(|g| serde_json::json!({ "url": g.url, "caption": g.caption }))
                .collect();
            let count = image_uploads::contribution_images("method", m.id).await?.len();
            (
                serde_json::json!({
                    "title": m.title,
                    "body": m.body,
                    "source_url": m.source_url,
                    "dated_updates": dated_updates,
                }),
                imgs,
                m.hidden_at.is_some(),
                count,
                Some(m.user_id),
            )
        }
        Some(ReportTarget::Experience(e)) => {
            let raw_photos = MediaImage::query()
                .filter(MediaImage::gallery_experience_id.eq(e.id))
                .order_by(MediaImage::position.asc())
                .order_by(MediaImage::id.asc())
                .get()
                .await?;
            let gallery = photos::serialize(&raw_photos, false).await;
            let imgs: Vec<serde_json::Value> = gallery
                .into_iter()
                .map(|g| serde_json::json!({ "url": g.url, "caption": g.caption }))
                .collect();
            let count = image_uploads::contribution_images("experience", e.id).await?.len();
            (
                serde_json::json!({
                    "body": e.body,
                    "evidence_url": e.evidence_url,
                }),
                imgs,
                e.hidden_at.is_some(),
                count,
                Some(e.user_id),
            )
        }
        None => (serde_json::json!({}), Vec::new(), false, 0, None),
    };

    let author = match author_id {
        Some(aid) => User::find(aid).await?,
        None => None,
    };

    Ok(inertia::render(
        "moderation/show",
        props! {
            kind => kind,
            item => serde_json::json!({
                "id": item.id,
                "status": item.status,
                "text": text,
                "images": images,
                "reasons": [item.reason],
                "hidden": hidden,
                "photos": photos_count,
                "details": item.details,
                "note": item.review_note,
                "author": author.map(|a| serde_json::json!({
                    "username": a.username,
                    "suspended": a.publishing_suspended_at.is_some(),
                })),
            }),
        },
    ))
}

pub async fn image(Authenticated(user): Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Response> {
    require_moderator(&user)?;
    let cutoff = laravel::now().timestamp() - (30 * 24).hours();
    let Some(item) =
        ModerationReview::first_where(ModerationReview::id.eq(id) & ModerationReview::created_at.gt(cutoff)).await?
    else {
        laravel::abort!(404);
    };
    let payload = item.payload.as_deref().unwrap_or(&serde_json::Value::Null);
    let Some(b64) = payload.get("image").and_then(|v| v.as_str()) else {
        laravel::abort!(404);
    };
    let bytes = STANDARD
        .decode(b64)
        .map_err(|_| laravel::Error::msg("Invalid image payload"))?;

    let mut resp = Response::new(bytes);
    let headers = resp.headers_mut();
    headers.insert("content-type", "image/webp".parse().unwrap());
    headers.insert("cache-control", "private, no-store".parse().unwrap());
    headers.insert("x-content-type-options", "nosniff".parse().unwrap());
    headers.insert("content-security-policy", "default-src 'none'".parse().unwrap());
    Ok(resp)
}

pub async fn decide(
    Authenticated(user): Authenticated<User>,
    Params((kind, id)): Params<(String, i64)>,
    request: Request,
) -> laravel::Result<Redirect> {
    require_moderator(&user)?;
    if !matches!(kind.as_str(), "review" | "report") {
        laravel::abort!(404);
    }

    let payload: serde_json::Value = request.parse()?;
    let action = payload.get("action").and_then(|v| v.as_str()).unwrap_or("");
    let valid_action = if kind == "review" {
        matches!(action, "approve" | "reject")
    } else {
        matches!(action, "hide" | "dismiss" | "restore")
    };
    if !valid_action {
        return Err(field_error("action", "Please select a valid action."));
    }

    let note = payload
        .get("note")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if note.chars().count() < 3 || note.chars().count() > 2000 {
        return Err(field_error(
            "note",
            "Please enter a review note (3 to 2000 characters).",
        ));
    }

    let publishing = payload.get("publishing").and_then(|v| v.as_str()).unwrap_or("");
    if !matches!(publishing, "unchanged" | "suspend" | "restore") {
        return Err(field_error("publishing", "Invalid publishing option."));
    }

    let delete_images = payload
        .get("delete_images")
        .and_then(|v| v.as_bool().or_else(|| v.as_str().map(|s| s == "1" || s == "true")))
        .unwrap_or(false);

    let now_ts = laravel::now().timestamp();
    let mut hidden_target: Option<(String, i64)> = None;
    let author_id: Option<i64>;

    if kind == "review" {
        let cutoff = now_ts - (30 * 24).hours();
        let Some(mut item) =
            ModerationReview::first_where(ModerationReview::id.eq(id) & ModerationReview::created_at.gt(cutoff))
                .await?
        else {
            laravel::abort!(404);
        };
        author_id = Some(item.user_id);
        let status = if action == "approve" { "approved" } else { "rejected" };
        update!(item {
            status: status.to_string(),
            review_note: Some(note),
            reviewed_at: Some(now_ts),
            reviewed_by: Some(user.id),
        })
        .await?;
    } else {
        let Some(mut item) = ContentReport::find(id).await? else {
            laravel::abort!(404);
        };
        let target = report_targets::find(&item.target_type, item.target_id, true).await?;
        if target.is_none() && action != "dismiss" {
            laravel::abort!(422, "Content no longer exists. Dismiss this report.");
        }
        author_id = target.as_ref().map(|t| match t {
            ReportTarget::Topic(x) => x.user_id,
            ReportTarget::Method(x) => x.user_id,
            ReportTarget::Experience(x) => x.user_id,
        });

        if matches!(action, "hide" | "restore") {
            let new_hidden = if action == "hide" { Some(now_ts) } else { None };
            let tid = item.target_id;
            match item.target_type.as_str() {
                "topic" => {
                    db::query!("UPDATE topics SET hidden_at = {new_hidden} WHERE id = {tid}")
                        .update()
                        .await?;
                }
                "method" => {
                    db::query!("UPDATE methods SET hidden_at = {new_hidden} WHERE id = {tid}")
                        .update()
                        .await?;
                }
                "experience" => {
                    db::query!("UPDATE experiences SET hidden_at = {new_hidden} WHERE id = {tid}")
                        .update()
                        .await?;
                }
                _ => {}
            }
            if action == "hide" {
                hidden_target = Some((item.target_type.clone(), tid));
            }
        }

        let status = match action {
            "hide" => "hidden",
            "restore" => "restored",
            _ => "dismissed",
        };
        update!(item {
            status: status.to_string(),
            review_note: Some(note),
            reviewed_at: Some(now_ts),
            reviewed_by: Some(user.id),
        })
        .await?;
    }

    if publishing != "unchanged"
        && let Some(aid) = author_id
    {
        if aid == user.id {
            laravel::abort!(422, "You cannot change your own publishing access here.");
        }
        if let Some(mut author) = User::find(aid).await? {
            let val = if publishing == "suspend" { Some(now_ts) } else { None };
            update!(author {
                publishing_suspended_at: val
            })
            .await?;
        }
    }

    let mut message = "Moderation decision saved.".to_string();
    if let Some((t_type, t_id)) = hidden_target
        && delete_images
    {
        let (deleted, failed) = image_uploads::delete_contribution_images(&t_type, t_id).await?;
        message = if failed == 0 {
            format!("Moderation decision saved. Photos deleted: {deleted}.")
        } else {
            format!(
                "Moderation decision saved. Photos deleted: {deleted}. The nightly media cleanup will retry {failed}."
            )
        };
    }

    inertia::flash("toast", serde_json::json!({ "type": "success", "message": message }))?;

    Ok(Redirect::to(format!("/moderation/{kind}/{id}")))
}

pub async fn restore_publishing(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    require_moderator(&user)?;
    let Some(mut target_user) = User::find(id).await? else {
        laravel::abort!(404);
    };
    update!(target_user {
        publishing_suspended_at: None::<laravel::time::Timestamp>
    })
    .await?;

    inertia::flash(
        "toast",
        serde_json::json!({ "type": "success", "message": "Publishing access restored." }),
    )?;

    Ok(Redirect::to("/moderation?kind=suspended"))
}

fn context_label(context: &str) -> &'static str {
    if context == "topic:new" {
        "New topic"
    } else if context.starts_with("topic:") {
        "Topic edit"
    } else if context.starts_with("method:update:") {
        "Dated method update"
    } else if context.starts_with("method:new:") {
        "New method"
    } else if context.starts_with("method:") {
        "Method edit"
    } else if context.starts_with("experience:") {
        "Experience"
    } else if context == "image:avatar" {
        "Profile photo"
    } else if context == "image:evidence_image" {
        "Evidence image"
    } else {
        "Public profile"
    }
}
