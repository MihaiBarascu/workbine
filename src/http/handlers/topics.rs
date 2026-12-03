use std::collections::{BTreeMap, HashMap, HashSet};

use laravel::auth::Auth;
use laravel::db;
use laravel::head::{self, Head, OgType};
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage;
use serde::Serialize;

use crate::models::{Experience, MediaImage, Method, SavedTopic, Topic, TopicLike, TopicTag, User};
use crate::services::content_moderation;
use crate::support::photos::{self, PhotoInput};
use crate::support::{contribution_revision, field_error, rich_text, topic_discovery};

const TOPICS_TITLE: &str = "Practical knowledge from real experience";
const TOPICS_DESCRIPTION: &str =
    "Explore a topic, compare different approaches, and see what happened when others tried them.";

#[laravel::query]
pub struct TopicIndexQuery {
    pub view: Option<String>,
    pub sort: Option<String>,
    pub category: Option<String>,
    pub tag: Option<String>,
    pub scope: Option<String>,
    pub q: Option<String>,
    #[default = 1]
    #[validate(min_value(1))]
    pub page: u32,
}

#[laravel::query]
pub struct TopicCreateQuery {
    pub title: Option<String>,
}

#[derive(Serialize)]
struct MemberSummary {
    id: i64,
    name: String,
    username: Option<String>,
    avatar_url: Option<String>,
}

#[derive(Serialize)]
struct MethodSummary {
    id: i64,
    title: String,
    body: String,
    protected_at: Option<String>,
    source_url: Option<String>,
    created_at: String,
    updated_at: String,
    experiences_count: i64,
    worked_count: i64,
    partly_count: i64,
    user: MemberSummary,
}

#[derive(Serialize)]
struct CoverImageData {
    url: String,
    width: i32,
    height: i32,
}

#[derive(Serialize)]
struct TopicSummary {
    id: i64,
    title: String,
    slug: String,
    description: Option<String>,
    category: Option<String>,
    tags: Vec<String>,
    likes_count: i64,
    liked: bool,
    saved: bool,
    cover_image: Option<CoverImageData>,
    created_at: String,
    updated_at: String,
    methods_count: i64,
    saves_count: i64,
    method_preview: Option<MethodSummary>,
    user: MemberSummary,
}

#[derive(Serialize)]
struct PeopleSummary {
    id: i64,
    name: String,
    username: Option<String>,
    avatar_url: Option<String>,
    topics_count: i64,
    methods_count: i64,
}

#[derive(Serialize)]
struct ExploreExample {
    href: String,
    is_method: bool,
}

pub async fn index(auth: Auth<User>, Query(q): Query<TopicIndexQuery>) -> laravel::Result<Response> {
    let view = match q.view.as_deref() {
        Some("unanswered") => "unanswered",
        Some("trending") => "trending",
        Some("saved") => "saved",
        _ => "latest",
    };
    let sort = match q.sort.as_deref() {
        Some("oldest") => "oldest",
        Some("active") => "active",
        _ => "newest",
    };
    let all_cats = topic_discovery::categories();
    let category = q
        .category
        .as_deref()
        .filter(|c| all_cats.contains_key(c))
        .unwrap_or("")
        .to_string();
    let tag: String = q.tag.as_deref().unwrap_or("").chars().take(24).collect();
    let scope = if q.scope.as_deref() == Some("people") {
        "people"
    } else {
        "topics"
    };
    let search: String =
        q.q.as_deref()
            .unwrap_or("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(120)
            .collect();

    let viewer_id = auth.user().await?.map(|u| u.id);

    let mut query = Topic::query().filter(Topic::hidden_at.is_null());
    if !category.is_empty() {
        query = query.filter(Topic::category.eq(&category));
    }
    if !tag.is_empty() {
        let tagged_ids: Vec<i64> = TopicTag::query()
            .filter(TopicTag::name.eq(&tag))
            .pluck(TopicTag::topic_id)
            .await?;
        if tagged_ids.is_empty() {
            query = query.filter(Topic::id.eq(-1_i64));
        } else {
            query = query.filter(Topic::id.is_in(tagged_ids));
        }
    }
    if view == "unanswered" {
        let with_methods: Vec<i64> = Method::query()
            .filter(Method::hidden_at.is_null())
            .pluck(Method::topic_id)
            .await?;
        if !with_methods.is_empty() {
            query = query.filter(Topic::id.is_not_in(with_methods));
        }
    }
    if !search.is_empty() {
        let lower = search.to_lowercase();
        let method_matches: Vec<i64> = Method::query()
            .filter(Method::hidden_at.is_null() & (Method::title.contains(&lower) | Method::body.contains(&lower)))
            .pluck(Method::topic_id)
            .await?;
        let text_cond = Topic::title.contains(&lower) | Topic::description.contains(&lower);
        if method_matches.is_empty() {
            query = query.filter(text_cond);
        } else {
            query = query.filter(text_cond | Topic::id.is_in(method_matches));
        }
    }

    if sort == "oldest" {
        query = query.order_by(Topic::created_at.asc()).order_by(Topic::id.asc());
    } else {
        query = query.order_by(Topic::created_at.desc()).order_by(Topic::id.desc());
    }

    let paginator = query.paginate(12).await?;
    let page_num = paginator.current_page();

    let topic_ids: Vec<i64> = paginator.items().iter().map(|t| t.id).collect();
    let default_listing = search.is_empty()
        && view == "latest"
        && sort == "newest"
        && scope == "topics"
        && category.is_empty()
        && tag.is_empty()
        && page_num == 1;
    let serialized_topics = serialize_topic_list(paginator.items(), viewer_id, &topic_ids, default_listing).await?;
    let explore_example = if default_listing && viewer_id.is_none() {
        explore_example(&serialized_topics, &topic_ids).await?
    } else {
        None
    };

    let mut topic_iter = serialized_topics.into_iter();
    let topics_page = paginator.map(|_| topic_iter.next().expect("aligned topic items"));

    let used_cats: Vec<Option<String>> = Topic::query()
        .filter(Topic::hidden_at.is_null() & Topic::category.is_not_null())
        .pluck(Topic::category)
        .await?;
    let mut visible_categories = BTreeMap::new();
    for c in used_cats.into_iter().flatten() {
        if let Some((&k, &v)) = all_cats.get_key_value(c.as_str()) {
            visible_categories.insert(k, v);
        }
    }
    if !category.is_empty()
        && let Some((&k, &v)) = all_cats.get_key_value(category.as_str())
    {
        visible_categories.insert(k, v);
    }

    let available_tags: Vec<String> = {
        let rows = db::query!(
            "SELECT DISTINCT topic_tags.name FROM topic_tags INNER JOIN topics ON topics.id = topic_tags.topic_id WHERE topics.hidden_at IS NULL ORDER BY topic_tags.name LIMIT 40"
        )
        .select()
        .await?;
        rows.into_iter()
            .filter_map(|r| r.try_get::<String>("name").ok())
            .collect()
    };

    let category_counts: HashMap<String, i64> = {
        let rows = db::query!(
            "SELECT category, COUNT(*) AS total FROM topics WHERE hidden_at IS NULL AND category IS NOT NULL GROUP BY category"
        )
        .select()
        .await?;
        let mut map = HashMap::new();
        for r in rows {
            if let (Ok(cat), Ok(total)) = (r.try_get::<String>("category"), r.try_get::<i64>("total")) {
                map.insert(cat, total);
            }
        }
        map
    };

    let people = if scope == "people" {
        let mut uq = User::query();
        if !search.is_empty() {
            let lower = search.to_lowercase();
            uq = uq.filter(User::name.contains(&lower) | User::username.contains(&lower));
        }
        let up = uq
            .order_by(User::name.asc())
            .order_by(User::id.asc())
            .paginate(12)
            .await?;
        let uids: Vec<i64> = up.items().iter().map(|u| u.id).collect();
        let avatar_urls = load_avatar_urls(up.items()).await;
        let t_counts = count_by_user_topics(&uids).await;
        let m_counts = count_by_user_methods(&uids).await;
        Some(up.map(|u| PeopleSummary {
            id: u.id,
            name: u.name.clone(),
            username: u.username.clone(),
            avatar_url: avatar_urls.get(&u.id).cloned().flatten(),
            topics_count: *t_counts.get(&u.id).unwrap_or(&0),
            methods_count: *m_counts.get(&u.id).unwrap_or(&0),
        }))
    } else {
        None
    };

    if default_listing {
        let config = laravel::config();
        let base_url = config.app.url.trim_end_matches('/');
        head::merge(
            Head::new()
                .title(TOPICS_TITLE)
                .title_template(format!("%s - {}", config.app.name))
                .description(TOPICS_DESCRIPTION)
                .canonical_url(format!("{base_url}/topics"))
                .og_type(OgType::Website)
                .og_title(TOPICS_TITLE),
        );
    }

    let mut response = inertia::render(
        "topics/index",
        props! {
            topics => topics_page,
            view => view,
            search => search,
            category => category,
            tag => tag,
            sort => sort,
            scope => scope,
            categories => visible_categories,
            availableTags => available_tags,
            categoryCounts => category_counts,
            people => people,
            exploreExample => explore_example,
        },
    )
    .into_response();

    if viewer_id.is_some() {
        response
            .headers_mut()
            .insert("cache-control", "private, no-store".parse().unwrap());
    }

    Ok(response)
}

async fn explore_example(topics: &[TopicSummary], topic_ids: &[i64]) -> laravel::Result<Option<ExploreExample>> {
    let Some(first_topic) = topics.first() else {
        return Ok(None);
    };
    if let Some((topic, method)) = topics
        .iter()
        .find_map(|topic| topic.method_preview.as_ref().map(|method| (topic, method)))
    {
        return Ok(Some(ExploreExample {
            href: format!("/topics/{}/methods/{}", topic.slug, method.id),
            is_method: true,
        }));
    }

    // The feed preview is reserved for methods with a reported experience. Guests
    // can still open a published method while the community is getting started.
    let method = Method::query()
        .filter(Method::topic_id.is_in(topic_ids.to_vec()) & Method::hidden_at.is_null())
        .order_by(Method::created_at.desc())
        .order_by(Method::id.desc())
        .first()
        .await?;
    if let Some(method) = method
        && let Some(topic) = topics.iter().find(|topic| topic.id == method.topic_id)
    {
        return Ok(Some(ExploreExample {
            href: format!("/topics/{}/methods/{}", topic.slug, method.id),
            is_method: true,
        }));
    }
    Ok(Some(ExploreExample {
        href: format!("/topics/{}", first_topic.slug),
        is_method: false,
    }))
}

pub async fn create(Query(q): Query<TopicCreateQuery>) -> Page {
    let initial_title: String = q
        .title
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(160)
        .collect();

    inertia::render(
        "topics/create",
        props! {
            categories => topic_discovery::categories(),
            initialTitle => initial_title,
        },
    )
}

pub async fn store(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
    let body: serde_json::Value = request.parse()?;
    let title = body
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if title.is_empty() || title.chars().count() > 160 {
        return Err(field_error(
            "title",
            "Please enter a topic title (up to 160 characters).",
        ));
    }

    let description = body
        .get("description")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref d) = description
        && d.chars().count() > 2000
    {
        return Err(field_error(
            "description",
            "Description must be at most 2000 characters.",
        ));
    }

    let category = body
        .get("category")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref c) = category
        && !topic_discovery::categories().contains_key(c.as_str())
    {
        return Err(field_error("category", "Please select a valid category."));
    }

    let tags: Vec<String> = match body.get("tags") {
        Some(serde_json::Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str())
            .map(topic_discovery::slugify)
            .filter(|s| !s.is_empty() && s.chars().count() <= 24)
            .take(5)
            .collect(),
        Some(serde_json::Value::String(s)) => topic_discovery::parse_tags(s)
            .into_iter()
            .filter(|t| t.chars().count() <= 24)
            .take(5)
            .collect(),
        _ => Vec::new(),
    };

    let include_method = body
        .get("include_method")
        .and_then(|v| v.as_bool().or_else(|| v.as_str().map(|s| s == "1" || s == "true")))
        .unwrap_or(false);

    let mut method_title = String::new();
    let mut method_body = String::new();
    let mut method_body_doc: Option<serde_json::Value> = None;
    let mut method_source_url: Option<String> = None;
    let mut method_photos: Vec<PhotoInput> = Vec::new();

    if include_method {
        method_title = body
            .get("method_title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if method_title.is_empty() || method_title.chars().count() > 160 {
            return Err(field_error(
                "method_title",
                "Please enter a method title (up to 160 characters).",
            ));
        }

        let raw_doc = body.get("method_body_document").and_then(|v| v.as_str());
        if let Some((doc, plain)) = rich_text::prepare(raw_doc, "method_body")? {
            method_body_doc = Some(doc);
            method_body = plain;
        } else {
            method_body = body
                .get("method_body")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
        }
        if method_body.is_empty() || method_body.chars().count() > 10000 {
            return Err(field_error(
                "method_body",
                "Please describe the method (up to 10000 characters).",
            ));
        }

        method_source_url = body
            .get("method_source_url")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(ref url_str) = method_source_url
            && (!rich_text::valid_link(url_str) || url_str.starts_with("mailto:"))
        {
            return Err(field_error(
                "method_source_url",
                "Please enter a valid http:// or https:// URL.",
            ));
        }

        if let Some(arr) = body.get("method_photos").and_then(|v| v.as_array()) {
            for item in arr {
                if let Ok(p) = serde_json::from_value::<PhotoInput>(item.clone()) {
                    method_photos.push(p);
                }
            }
            photos::validate_inputs(&method_photos, "method_photos")?;
        }
    }

    let tags_joined = tags.join(", ");
    let captions_joined = photos::captions_text(&method_photos);
    content_moderation::check_text(
        Some(&user),
        &[
            ("title", &title),
            ("description", description.as_deref().unwrap_or("")),
            ("method_title", &method_title),
            ("method_body", &method_body),
            ("method_source_url", method_source_url.as_deref().unwrap_or("")),
            ("tags", &tags_joined),
            ("method_photo_captions", &captions_joined),
        ],
        "topic:new",
        "title",
        None,
    )
    .await?;

    let slug = unique_slug(&title).await?;
    let topic = create!(Topic {
        user_id: user.id,
        title,
        slug: slug.clone(),
        description,
        category,
    })
    .await?;

    for tag_name in tags {
        let _ = create!(TopicTag {
            topic_id: topic.id,
            name: tag_name,
        })
        .await;
    }

    if include_method {
        let method = create!(Method {
            topic_id: topic.id,
            user_id: user.id,
            title: method_title,
            body: method_body,
            body_document: method_body_doc,
            source_url: method_source_url,
        })
        .await?;
        photos::sync(
            photos::GalleryTarget::Method(method.id),
            user.id,
            &method_photos,
            "method_photos",
        )
        .await?;
    }

    inertia::flash(
        "toast",
        serde_json::json!({
            "type": "success",
            "message": if include_method { "Topic and method published." } else { "Topic published." },
        }),
    )?;

    Ok(Redirect::to(format!("/topics/{slug}")))
}

pub async fn show(auth: Auth<User>, Params(slug): Params<String>) -> laravel::Result<Page> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };

    let viewer_id = auth.user().await?.map(|u| u.id);
    let mut list = serialize_topic_list(std::slice::from_ref(&topic), viewer_id, &[topic.id], false).await?;
    let topic_data = list.pop().expect("topic serialized");

    let methods_page = Method::query()
        .filter(Method::topic_id.eq(topic.id) & Method::hidden_at.is_null())
        .order_by(Method::created_at.desc())
        .order_by(Method::id.desc())
        .paginate(10)
        .await?;

    let method_summaries = serialize_method_summaries(methods_page.items()).await?;
    let mut m_iter = method_summaries.into_iter();
    let methods = methods_page.map(|_| m_iter.next().expect("aligned methods"));

    let saved = match viewer_id {
        Some(uid) => {
            SavedTopic::query()
                .filter(SavedTopic::user_id.eq(uid) & SavedTopic::topic_id.eq(topic.id))
                .exists()
                .await?
        }
        None => false,
    };

    let config = laravel::config();
    let base_url = config.app.url.trim_end_matches('/');
    let description = topic
        .description
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let description = if description.is_empty() {
        format!("Methods and experiences about {}", topic.title)
    } else {
        description
    };
    let description: String = description.chars().take(180).collect();
    head::merge(
        Head::new()
            .title(&topic.title)
            .title_template(format!("%s - {}", config.app.name))
            .description(description.trim_end())
            .canonical_url(format!("{base_url}/topics/{}", topic.slug))
            .og_type(OgType::Article)
            .og_title(&topic.title),
    );

    Ok(inertia::render(
        "topics/show",
        props! {
            topic => topic_data,
            methods => methods,
            saved => saved,
        },
    ))
}

pub async fn edit(Authenticated(user): Authenticated<User>, Params(slug): Params<String>) -> laravel::Result<Page> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };
    if user.id != topic.user_id {
        laravel::abort!(403);
    }

    let tags: Vec<String> = TopicTag::query()
        .filter(TopicTag::topic_id.eq(topic.id))
        .pluck(TopicTag::name)
        .await?;
    let revision = contribution_revision::topic_token(&topic).await?;

    Ok(inertia::render(
        "topics/edit",
        props! {
            topic => serde_json::json!({
                "id": topic.id,
                "title": topic.title,
                "slug": topic.slug,
                "description": topic.description,
                "category": topic.category,
                "tags": tags,
            }),
            categories => topic_discovery::categories(),
            revision => revision,
        },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(slug): Params<String>,
    request: Request,
) -> laravel::Result<Redirect> {
    let Some(mut topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };
    if user.id != topic.user_id {
        laravel::abort!(403);
    }

    let body: serde_json::Value = request.parse()?;
    let title = body
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if title.is_empty() || title.chars().count() > 160 {
        return Err(field_error(
            "title",
            "Please enter a topic title (up to 160 characters).",
        ));
    }
    let description = body
        .get("description")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let revision = body.get("revision").and_then(|v| v.as_str()).unwrap_or("");
    let category = if body.get("category").is_some() {
        Some(
            body.get("category")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        )
    } else {
        None
    };

    let tags_opt: Option<Vec<String>> = if let Some(tv) = body.get("tags") {
        let list = match tv {
            serde_json::Value::Array(arr) => arr
                .iter()
                .filter_map(|v| v.as_str())
                .map(topic_discovery::slugify)
                .filter(|s| !s.is_empty() && s.chars().count() <= 24)
                .take(5)
                .collect(),
            serde_json::Value::String(s) => topic_discovery::parse_tags(s)
                .into_iter()
                .filter(|t| t.chars().count() <= 24)
                .take(5)
                .collect(),
            _ => Vec::new(),
        };
        Some(list)
    } else {
        None
    };

    let tags_joined = tags_opt.as_deref().unwrap_or(&[]).join(", ");
    content_moderation::check_text(
        Some(&user),
        &[
            ("title", &title),
            ("description", description.as_deref().unwrap_or("")),
            ("tags", &tags_joined),
        ],
        &format!("topic:{}", topic.id),
        "title",
        None,
    )
    .await?;

    let current_rev = contribution_revision::topic_token(&topic).await?;
    if current_rev != revision {
        return Err(field_error(
            "revision",
            "This topic changed after you opened the editor. Copy your changes, then reload the latest version before saving.",
        ));
    }

    let next_cat = category.unwrap_or_else(|| topic.category.clone());
    update!(topic {
        title: title,
        description: description,
        category: next_cat,
    })
    .await?;

    if let Some(tags) = tags_opt {
        let topic_id = topic.id;
        db::query!("DELETE FROM topic_tags WHERE topic_id = {topic_id}")
            .delete()
            .await?;
        for tag_name in tags {
            let _ = create!(TopicTag {
                topic_id: topic.id,
                name: tag_name,
            })
            .await;
        }
    }

    inertia::flash(
        "toast",
        serde_json::json!({ "type": "success", "message": "Topic updated." }),
    )?;

    Ok(Redirect::to(format!("/topics/{}", topic.slug)))
}

async fn unique_slug(title: &str) -> laravel::Result<String> {
    let base_raw = topic_discovery::slugify(title);
    let base = if base_raw.is_empty() {
        "topic".to_string()
    } else {
        base_raw
    };
    let mut slug = base.clone();
    let mut suffix = 2u32;
    while Topic::query().filter(Topic::slug.eq(&slug)).exists().await? {
        slug = format!("{base}-{suffix}");
        suffix += 1;
    }
    Ok(slug)
}

async fn serialize_topic_list(
    topics: &[Topic],
    viewer_id: Option<i64>,
    topic_ids: &[i64],
    include_preview: bool,
) -> laravel::Result<Vec<TopicSummary>> {
    if topics.is_empty() {
        return Ok(Vec::new());
    }

    let user_ids: Vec<i64> = topics.iter().map(|t| t.user_id).collect();
    let users = User::query().filter(User::id.is_in(user_ids)).get().await?;
    let avatar_urls = load_avatar_urls(&users).await;
    let user_map: HashMap<i64, User> = users.into_iter().map(|u| (u.id, u)).collect();

    let tags_all = TopicTag::query()
        .filter(TopicTag::topic_id.is_in(topic_ids.to_vec()))
        .order_by(TopicTag::id.asc())
        .get()
        .await?;
    let mut tag_map: HashMap<i64, Vec<String>> = HashMap::new();
    for tg in tags_all {
        tag_map.entry(tg.topic_id).or_default().push(tg.name);
    }

    let mut saved_set = HashSet::new();
    let mut liked_set = HashSet::new();
    if let Some(uid) = viewer_id {
        let s_ids: Vec<i64> = SavedTopic::query()
            .filter(SavedTopic::user_id.eq(uid) & SavedTopic::topic_id.is_in(topic_ids.to_vec()))
            .pluck(SavedTopic::topic_id)
            .await?;
        saved_set.extend(s_ids);
        let l_ids: Vec<i64> = TopicLike::query()
            .filter(TopicLike::user_id.eq(uid) & TopicLike::topic_id.is_in(topic_ids.to_vec()))
            .pluck(TopicLike::topic_id)
            .await?;
        liked_set.extend(l_ids);
    }

    let preview = if include_preview {
        load_preview_method(topic_ids).await?
    } else {
        None
    };

    let mut out = Vec::with_capacity(topics.len());
    for t in topics {
        let author = user_map.get(&t.user_id);
        let methods_count = Method::query()
            .filter(Method::topic_id.eq(t.id) & Method::hidden_at.is_null())
            .count()
            .await? as i64;
        let saves_count = SavedTopic::query()
            .filter(SavedTopic::topic_id.eq(t.id) & SavedTopic::user_id.ne(t.user_id))
            .count()
            .await? as i64;
        let likes_count = TopicLike::query().filter(TopicLike::topic_id.eq(t.id)).count().await? as i64;
        let cover_image = load_topic_cover(t.id).await;

        let mp = preview
            .as_ref()
            .filter(|(tid, _)| *tid == t.id)
            .map(|(_, summary)| clone_method_summary(summary));

        out.push(TopicSummary {
            id: t.id,
            title: t.title.clone(),
            slug: t.slug.clone(),
            description: t.description.clone(),
            category: t.category.clone(),
            tags: tag_map.remove(&t.id).unwrap_or_default(),
            likes_count,
            liked: liked_set.contains(&t.id),
            saved: saved_set.contains(&t.id),
            cover_image,
            created_at: t.created_at.to_string(),
            updated_at: t.updated_at.to_string(),
            methods_count,
            saves_count,
            method_preview: mp,
            user: MemberSummary {
                id: t.user_id,
                name: author.map(|u| u.name.clone()).unwrap_or_default(),
                username: author.and_then(|u| u.username.clone()),
                avatar_url: avatar_urls.get(&t.user_id).cloned().flatten(),
            },
        });
    }

    Ok(out)
}

async fn load_preview_method(topic_ids: &[i64]) -> laravel::Result<Option<(i64, MethodSummary)>> {
    let methods = Method::query()
        .filter(Method::topic_id.is_in(topic_ids.to_vec()) & Method::hidden_at.is_null())
        .order_by(Method::created_at.desc())
        .order_by(Method::id.desc())
        .get()
        .await?;

    for m in methods {
        let exp_count = Experience::query()
            .filter(Experience::method_id.eq(m.id) & Experience::hidden_at.is_null())
            .count()
            .await?;
        if exp_count > 0 {
            let topic_id = m.topic_id;
            let mut list = serialize_method_summaries(&[m]).await?;
            if let Some(summary) = list.pop() {
                return Ok(Some((topic_id, summary)));
            }
        }
    }
    Ok(None)
}

async fn serialize_method_summaries(methods: &[Method]) -> laravel::Result<Vec<MethodSummary>> {
    if methods.is_empty() {
        return Ok(Vec::new());
    }
    let uids: Vec<i64> = methods.iter().map(|m| m.user_id).collect();
    let users = User::query().filter(User::id.is_in(uids)).get().await?;
    let avatar_urls = load_avatar_urls(&users).await;
    let user_map: HashMap<i64, User> = users.into_iter().map(|u| (u.id, u)).collect();

    let mut out = Vec::with_capacity(methods.len());
    for m in methods {
        let author = user_map.get(&m.user_id);
        let experiences_count = Experience::query()
            .filter(Experience::method_id.eq(m.id) & Experience::hidden_at.is_null())
            .count()
            .await? as i64;
        let worked_count = Experience::query()
            .filter(Experience::method_id.eq(m.id) & Experience::hidden_at.is_null() & Experience::outcome.eq("worked"))
            .count()
            .await? as i64;
        let partly_count = Experience::query()
            .filter(Experience::method_id.eq(m.id) & Experience::hidden_at.is_null() & Experience::outcome.eq("partly"))
            .count()
            .await? as i64;

        let squished: String = m.body.split_whitespace().collect::<Vec<_>>().join(" ");
        let body_preview = if squished.chars().count() > 239 {
            format!("{}…", squished.chars().take(239).collect::<String>())
        } else {
            squished
        };

        out.push(MethodSummary {
            id: m.id,
            title: m.title.clone(),
            body: body_preview,
            protected_at: m.protected_at.map(|t| t.to_string()),
            source_url: m.source_url.clone(),
            created_at: m.created_at.to_string(),
            updated_at: m.updated_at.to_string(),
            experiences_count,
            worked_count,
            partly_count,
            user: MemberSummary {
                id: m.user_id,
                name: author.map(|u| u.name.clone()).unwrap_or_default(),
                username: author.and_then(|u| u.username.clone()),
                avatar_url: avatar_urls.get(&m.user_id).cloned().flatten(),
            },
        });
    }
    Ok(out)
}

fn clone_method_summary(m: &MethodSummary) -> MethodSummary {
    MethodSummary {
        id: m.id,
        title: m.title.clone(),
        body: m.body.clone(),
        protected_at: m.protected_at.clone(),
        source_url: m.source_url.clone(),
        created_at: m.created_at.clone(),
        updated_at: m.updated_at.clone(),
        experiences_count: m.experiences_count,
        worked_count: m.worked_count,
        partly_count: m.partly_count,
        user: MemberSummary {
            id: m.user.id,
            name: m.user.name.clone(),
            username: m.user.username.clone(),
            avatar_url: m.user.avatar_url.clone(),
        },
    }
}

async fn load_topic_cover(topic_id: i64) -> Option<CoverImageData> {
    let row = db::query!(
        "SELECT media_images.disk, media_images.path, media_images.width, media_images.height FROM media_images INNER JOIN methods ON methods.id = media_images.gallery_method_id WHERE methods.topic_id = {topic_id} AND methods.hidden_at IS NULL AND media_images.pending_deletion = false ORDER BY methods.id ASC, media_images.position ASC, media_images.id ASC LIMIT 1"
    )
    .select_one()
    .await
    .ok()
    .flatten()?;

    let disk: String = row.try_get("disk").ok()?;
    let path: String = row.try_get("path").ok()?;
    let width: i32 = row.try_get("width").ok()?;
    let height: i32 = row.try_get("height").ok()?;
    let url = storage::disk(&disk).ok()?.url(&path).await.ok()?;
    Some(CoverImageData { url, width, height })
}

async fn load_avatar_urls(users: &[User]) -> HashMap<i64, Option<String>> {
    let mut map = HashMap::new();
    let img_ids: Vec<i64> = users.iter().filter_map(|u| u.avatar_image_id).collect();
    if img_ids.is_empty() {
        return map;
    }
    if let Ok(imgs) = MediaImage::query().filter(MediaImage::id.is_in(img_ids)).get().await {
        let mut by_img = HashMap::new();
        for img in imgs {
            let url = storage::disk(&img.disk).ok().map(|d| (d, img.path));
            if let Some((d, p)) = url
                && let Ok(u) = d.url(&p).await
            {
                by_img.insert(img.id, u);
            }
        }
        for u in users {
            if let Some(id) = u.avatar_image_id {
                map.insert(u.id, by_img.get(&id).cloned());
            }
        }
    }
    map
}

async fn count_by_user_topics(uids: &[i64]) -> HashMap<i64, i64> {
    let mut map = HashMap::new();
    for &uid in uids {
        if let Ok(c) = Topic::query()
            .filter(Topic::user_id.eq(uid) & Topic::hidden_at.is_null())
            .count()
            .await
        {
            map.insert(uid, c as i64);
        }
    }
    map
}

async fn count_by_user_methods(uids: &[i64]) -> HashMap<i64, i64> {
    let mut map = HashMap::new();
    for &uid in uids {
        if let Ok(c) = Method::query()
            .filter(Method::user_id.eq(uid) & Method::hidden_at.is_null())
            .count()
            .await
        {
            map.insert(uid, c as i64);
        }
    }
    map
}
