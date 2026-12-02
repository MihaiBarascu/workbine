use std::collections::HashMap;

use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::storage;
use serde::Serialize;

use crate::models::{Experience, MediaImage, Method, SavedTopic, Topic, User};
use crate::services::reputation;
use crate::support::report_targets::{self, ReportTarget};

#[laravel::query]
pub struct MemberShowQuery {
    pub view: Option<String>,
    pub impact: Option<String>,
    #[default = 1]
    #[validate(min_value(1))]
    pub page: u32,
}

#[derive(Serialize)]
struct ContributionItem {
    id: i64,
    title: String,
    excerpt: String,
    href: String,
    created_at: String,
    outcome: Option<String>,
    saves_count: Option<i64>,
    feedback: Option<FeedbackStats>,
}

#[derive(Serialize)]
struct FeedbackStats {
    total: i64,
    worked: i64,
    partly: i64,
    did_not_work: i64,
    url: String,
}

pub async fn dispatch(Params(member): Params<String>, Query(q): Query<MemberShowQuery>) -> laravel::Result<Response> {
    if member.chars().all(|c| c.is_ascii_digit()) {
        let id: i64 = member.parse().map_err(|_| laravel::Error::msg("Invalid ID"))?;
        return Ok(redirect_from_id(id, &q).await?.into_response());
    }
    show(Params(member), Query(q)).await
}

pub async fn redirect_from_id(id: i64, q: &MemberShowQuery) -> laravel::Result<Redirect> {
    let Some(user) = User::find(id).await? else {
        laravel::abort!(404);
    };
    let Some(username) = user.username else {
        laravel::abort!(404);
    };
    Ok(Redirect::to(build_member_url(&username, q)).permanent())
}

pub async fn show(Params(username): Params<String>, Query(q): Query<MemberShowQuery>) -> laravel::Result<Response> {
    let lower = username.to_lowercase();
    let Some(user) = User::first_where(User::username.eq(&lower)).await? else {
        laravel::abort!(404);
    };
    let canonical_username = user.username.as_deref().unwrap_or(&lower);
    if username != canonical_username {
        return Ok(Redirect::to(build_member_url(canonical_username, &q))
            .permanent()
            .into_response());
    }

    let view = match q.view.as_deref() {
        Some("topics") => "topics",
        Some("experiences") => "experiences",
        _ => "methods",
    };

    let impact = match (view, q.impact.as_deref()) {
        ("methods", Some("tried")) => "tried",
        ("methods", Some("worked")) => "worked",
        ("methods", Some("partly")) => "partly",
        ("topics", Some("saved")) => "saved",
        _ => "",
    };

    let avatar_url = match user.avatar_image_id {
        Some(id) => match MediaImage::find(id).await? {
            Some(img) => storage::disk(&img.disk).ok().map(|d| (d, img.path)),
            None => None,
        },
        None => None,
    };
    let avatar_url = match avatar_url {
        Some((d, p)) => d.url(&p).await.ok(),
        None => None,
    };

    let topics_count = Topic::query()
        .filter(Topic::user_id.eq(user.id) & Topic::hidden_at.is_null())
        .count()
        .await? as i64;
    let methods_count = Method::query()
        .filter(Method::user_id.eq(user.id) & Method::hidden_at.is_null())
        .count()
        .await? as i64;
    let experiences_count = Experience::query()
        .filter(Experience::user_id.eq(user.id) & Experience::hidden_at.is_null())
        .count()
        .await? as i64;

    let user_method_ids: Vec<i64> = Method::query()
        .filter(Method::user_id.eq(user.id) & Method::hidden_at.is_null())
        .pluck(Method::id)
        .await?;
    let user_topic_ids: Vec<i64> = Topic::query()
        .filter(Topic::user_id.eq(user.id) & Topic::hidden_at.is_null())
        .pluck(Topic::id)
        .await?;

    let (worked_impact, partly_impact, methods_tried) = if user_method_ids.is_empty() {
        (0, 0, 0)
    } else {
        let w = Experience::query()
            .filter(
                Experience::method_id.is_in(user_method_ids.clone())
                    & Experience::user_id.ne(user.id)
                    & Experience::hidden_at.is_null()
                    & Experience::outcome.eq("worked"),
            )
            .count()
            .await? as i64;
        let p = Experience::query()
            .filter(
                Experience::method_id.is_in(user_method_ids.clone())
                    & Experience::user_id.ne(user.id)
                    & Experience::hidden_at.is_null()
                    & Experience::outcome.eq("partly"),
            )
            .count()
            .await? as i64;
        let tried_mids: Vec<i64> = Experience::query()
            .filter(
                Experience::method_id.is_in(user_method_ids.clone())
                    & Experience::user_id.ne(user.id)
                    & Experience::hidden_at.is_null(),
            )
            .pluck(Experience::method_id)
            .await?;
        let uniq: std::collections::HashSet<i64> = tried_mids.into_iter().collect();
        (w, p, uniq.len() as i64)
    };

    let topic_saves = if user_topic_ids.is_empty() {
        0
    } else {
        SavedTopic::query()
            .filter(SavedTopic::topic_id.is_in(user_topic_ids.clone()) & SavedTopic::user_id.ne(user.id))
            .count()
            .await? as i64
    };

    let rep = reputation::for_member(user.id).await?;

    let contributions = match view {
        "topics" => {
            let mut tq = Topic::query().filter(Topic::user_id.eq(user.id) & Topic::hidden_at.is_null());
            if impact == "saved" {
                let saved_tids: Vec<i64> = SavedTopic::query()
                    .filter(SavedTopic::topic_id.is_in(user_topic_ids.clone()) & SavedTopic::user_id.ne(user.id))
                    .pluck(SavedTopic::topic_id)
                    .await?;
                if saved_tids.is_empty() {
                    tq = tq.filter(Topic::id.eq(-1_i64));
                } else {
                    tq = tq.filter(Topic::id.is_in(saved_tids));
                }
            }
            let tp = tq
                .order_by(Topic::created_at.desc())
                .order_by(Topic::id.desc())
                .paginate(10)
                .await?;
            let mut items = Vec::with_capacity(tp.items().len());
            for t in tp.items() {
                let sc = SavedTopic::query()
                    .filter(SavedTopic::topic_id.eq(t.id) & SavedTopic::user_id.ne(t.user_id))
                    .count()
                    .await? as i64;
                items.push(ContributionItem {
                    id: t.id,
                    title: t.title.clone(),
                    excerpt: truncate_str(t.description.as_deref().unwrap_or(""), 240),
                    href: format!("/topics/{}", t.slug),
                    created_at: t.created_at.to_string(),
                    outcome: None,
                    saves_count: Some(sc),
                    feedback: None,
                });
            }
            let mut it = items.into_iter();
            serde_json::to_value(tp.map(|_| it.next().unwrap())).unwrap()
        }
        "experiences" => {
            let ep = Experience::query()
                .filter(Experience::user_id.eq(user.id) & Experience::hidden_at.is_null())
                .order_by(Experience::created_at.desc())
                .order_by(Experience::id.desc())
                .paginate(10)
                .await?;
            let mids: Vec<i64> = ep.items().iter().map(|e| e.method_id).collect();
            let methods = if mids.is_empty() {
                Vec::new()
            } else {
                Method::query().filter(Method::id.is_in(mids)).get().await?
            };
            let method_map: HashMap<i64, Method> = methods.into_iter().map(|m| (m.id, m)).collect();
            let mut items = Vec::with_capacity(ep.items().len());
            for e in ep.items() {
                let title = method_map
                    .get(&e.method_id)
                    .map(|m| m.title.clone())
                    .unwrap_or_default();
                let href = report_targets::url(&ReportTarget::Experience(e.clone()))
                    .await
                    .unwrap_or_else(|_| "/topics".to_string());
                items.push(ContributionItem {
                    id: e.id,
                    title,
                    excerpt: truncate_str(&e.body, 240),
                    href,
                    created_at: e.created_at.to_string(),
                    outcome: Some(e.outcome.clone()),
                    saves_count: None,
                    feedback: None,
                });
            }
            let mut it = items.into_iter();
            serde_json::to_value(ep.map(|_| it.next().unwrap())).unwrap()
        }
        _ => {
            let mut mq = Method::query().filter(Method::user_id.eq(user.id) & Method::hidden_at.is_null());
            if !impact.is_empty() {
                let mut eq = Experience::query().filter(
                    Experience::method_id.is_in(user_method_ids.clone())
                        & Experience::user_id.ne(user.id)
                        & Experience::hidden_at.is_null(),
                );
                if impact != "tried" {
                    eq = eq.filter(Experience::outcome.eq(impact));
                }
                let matching_mids: Vec<i64> = eq.pluck(Experience::method_id).await?;
                if matching_mids.is_empty() {
                    mq = mq.filter(Method::id.eq(-1_i64));
                } else {
                    mq = mq.filter(Method::id.is_in(matching_mids));
                }
            }
            let mp = mq
                .order_by(Method::created_at.desc())
                .order_by(Method::id.desc())
                .paginate(10)
                .await?;
            let tids: Vec<i64> = mp.items().iter().map(|m| m.topic_id).collect();
            let topics = if tids.is_empty() {
                Vec::new()
            } else {
                Topic::query().filter(Topic::id.is_in(tids)).get().await?
            };
            let topic_map: HashMap<i64, String> = topics.into_iter().map(|t| (t.id, t.slug)).collect();
            let mut items = Vec::with_capacity(mp.items().len());
            for m in mp.items() {
                let t_slug = topic_map.get(&m.topic_id).map(String::as_str).unwrap_or("");
                let m_url = format!("/topics/{t_slug}/methods/{}", m.id);
                let total = Experience::query()
                    .filter(
                        Experience::method_id.eq(m.id)
                            & Experience::user_id.ne(user.id)
                            & Experience::hidden_at.is_null(),
                    )
                    .count()
                    .await? as i64;
                let worked = Experience::query()
                    .filter(
                        Experience::method_id.eq(m.id)
                            & Experience::user_id.ne(user.id)
                            & Experience::hidden_at.is_null()
                            & Experience::outcome.eq("worked"),
                    )
                    .count()
                    .await? as i64;
                let partly = Experience::query()
                    .filter(
                        Experience::method_id.eq(m.id)
                            & Experience::user_id.ne(user.id)
                            & Experience::hidden_at.is_null()
                            & Experience::outcome.eq("partly"),
                    )
                    .count()
                    .await? as i64;
                let dnw = Experience::query()
                    .filter(
                        Experience::method_id.eq(m.id)
                            & Experience::user_id.ne(user.id)
                            & Experience::hidden_at.is_null()
                            & Experience::outcome.eq("did_not_work"),
                    )
                    .count()
                    .await? as i64;

                items.push(ContributionItem {
                    id: m.id,
                    title: m.title.clone(),
                    excerpt: truncate_str(&m.body, 240),
                    href: m_url.clone(),
                    created_at: m.created_at.to_string(),
                    outcome: None,
                    saves_count: None,
                    feedback: Some(FeedbackStats {
                        total,
                        worked,
                        partly,
                        did_not_work: dnw,
                        url: m_url,
                    }),
                });
            }
            let mut it = items.into_iter();
            serde_json::to_value(mp.map(|_| it.next().unwrap())).unwrap()
        }
    };

    let social_links = user.social_links.as_ref().map(|j| j.0.clone()).unwrap_or_default();

    Ok(inertia::render(
        "members/show",
        props! {
            member => serde_json::json!({
                "id": user.id,
                "name": user.name,
                "username": user.username,
                "avatar_url": avatar_url,
                "bio": user.bio,
                "location": user.location,
                "website": user.website,
                "public_email": user.public_email,
                "social_links": social_links,
                "joined": user.created_at.to_string(),
                "reputation": rep,
                "impact": {
                    "methods_tried": methods_tried,
                    "worked": worked_impact,
                    "partly": partly_impact,
                    "topic_saves": topic_saves,
                },
                "counts": {
                    "topics": topics_count,
                    "methods": methods_count,
                    "experiences": experiences_count,
                    "topic_saves": topic_saves,
                },
            }),
            view => view,
            impact => impact,
            contributions => contributions,
        },
    )
    .into_response())
}

fn build_member_url(username: &str, q: &MemberShowQuery) -> String {
    let mut params = Vec::new();
    if let Some(ref v) = q.view
        && !v.is_empty()
    {
        params.push(format!("view={v}"));
    }
    if q.page > 1 {
        params.push(format!("page={}", q.page));
    }
    if let Some(ref i) = q.impact
        && !i.is_empty()
    {
        params.push(format!("impact={i}"));
    }
    if params.is_empty() {
        format!("/members/{username}")
    } else {
        format!("/members/{username}?{}", params.join("&"))
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        format!("{}...", s.chars().take(max_chars).collect::<String>())
    }
}
