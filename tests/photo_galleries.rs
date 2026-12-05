//! Gallery attachments sent by the editor (issue #91).
//!
//! Inertia builds the request from `FormData`, so photo IDs arrive as decimal
//! strings ("17"), not JSON numbers. They must be attached, and malformed entries
//! must be rejected before anything is written.

use app::models::{Experience, MediaImage, Method, Topic, User};
use app::support::{contribution_revision, experience_revision};
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;

async fn uploaded_photo(user: &User, name: &str) -> laravel::Result<MediaImage> {
    create!(MediaImage {
        user_id: Some(user.id),
        disk: "public".to_string(),
        path: format!("images/{name}.webp"),
        bytes: 9,
        width: 100,
        height: 80,
        rich_text: true,
    })
    .await
}

async fn method_gallery(method_id: i64) -> laravel::Result<Vec<(i64, Option<i16>, Option<String>)>> {
    let images = MediaImage::query()
        .filter(MediaImage::gallery_method_id.eq(method_id))
        .order_by(MediaImage::position.asc())
        .get()
        .await?;
    Ok(images.into_iter().map(|m| (m.id, m.position, m.caption)).collect())
}

async fn experience_gallery(experience_id: i64) -> laravel::Result<Vec<(i64, Option<i16>, Option<String>)>> {
    let images = MediaImage::query()
        .filter(MediaImage::gallery_experience_id.eq(experience_id))
        .order_by(MediaImage::position.asc())
        .get()
        .await?;
    Ok(images.into_iter().map(|m| (m.id, m.position, m.caption)).collect())
}

async fn pending_deletion(id: i64) -> laravel::Result<bool> {
    Ok(MediaImage::find_or_fail(id).await?.pending_deletion)
}

#[laravel::test]
async fn creating_a_method_attaches_photos_sent_as_form_strings(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("public");
    let author = User::factory().create().await?;
    let topic = Topic::factory().for_(Topic::user, &author).create().await?;
    let a = uploaded_photo(&author, "a").await?;
    let b = uploaded_photo(&author, "b").await?;
    let c = uploaded_photo(&author, "c").await?;

    app.post(format!("/topics/{}/methods", topic.slug))
        .acting_as(&author)
        .json(json!({
            "title": "Screenshots of the setup",
            "body": "Each step is shown in the photos below.",
            "photos_present": "1",
            "photos": [
                { "id": c.id.to_string(), "caption": "Third upload first" },
                { "id": a.id.to_string(), "caption": "" },
                { "id": b.id, "caption": "Numeric IDs still work" },
            ],
        }))
        .await
        .assert_redirect();

    let method = Method::first_where(Method::topic_id.eq(topic.id))
        .await?
        .expect("method created");
    assert_eq!(
        method_gallery(method.id).await?,
        vec![
            (c.id, Some(0), Some("Third upload first".to_string())),
            (a.id, Some(1), None),
            (b.id, Some(2), Some("Numeric IDs still work".to_string())),
        ]
    );

    Ok(())
}

#[laravel::test]
async fn malformed_photo_entries_reject_method_creation(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let topic = Topic::factory().for_(Topic::user, &author).create().await?;
    let a = uploaded_photo(&author, "a").await?;

    for bad in [
        json!([{ "id": a.id.to_string() }, { "id": "abc" }]),
        json!([{ "id": "" }]),
        json!([{ "id": "-3" }]),
        json!([{ "id": "1.5" }]),
        json!([{ "caption": "missing id" }]),
        json!([{ "id": a.id, "caption": ["not text"] }]),
        json!("not a list"),
    ] {
        app.post(format!("/topics/{}/methods", topic.slug))
            .acting_as(&author)
            .json(json!({
                "title": "Screenshots of the setup",
                "body": "Each step is shown in the photos below.",
                "photos_present": "1",
                "photos": bad,
            }))
            .await
            .assert_invalid(&["photos"]);
    }

    assert_eq!(Method::query().filter(Method::topic_id.eq(topic.id)).count().await?, 0);
    let untouched = MediaImage::find_or_fail(a.id).await?;
    assert_eq!(untouched.gallery_method_id, None);
    assert!(!untouched.pending_deletion);

    Ok(())
}

#[laravel::test]
async fn editing_a_method_keeps_and_extends_an_existing_gallery(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("public");
    let author = User::factory().create().await?;
    let topic = Topic::factory().for_(Topic::user, &author).create().await?;
    let method = Method::factory()
        .for_(Method::topic, &topic)
        .for_(Method::user, &author)
        .create()
        .await?;
    let first = uploaded_photo(&author, "first").await?;
    let second = uploaded_photo(&author, "second").await?;
    let added = uploaded_photo(&author, "added").await?;

    let url = format!("/topics/{}/methods/{}", topic.slug, method.id);
    let edit = |photos: serde_json::Value, present: bool| {
        let mut body = json!({
            "title": "Updated title",
            "body": "Updated body with the same idea.",
        });
        if present {
            body["photos_present"] = json!("1");
        }
        if !photos.is_null() {
            body["photos"] = photos;
        }
        body
    };

    // Populate the gallery through the editor format.
    let revision = contribution_revision::method_token(&Method::find_or_fail(method.id).await?).await?;
    let mut body = edit(
        json!([
            { "id": first.id.to_string(), "caption": "Before" },
            { "id": second.id.to_string(), "caption": "After" },
        ]),
        true,
    );
    body["revision"] = json!(revision);
    app.patch(&url).acting_as(&author).json(body).await.assert_redirect();
    assert_eq!(
        method_gallery(method.id).await?,
        vec![
            (first.id, Some(0), Some("Before".to_string())),
            (second.id, Some(1), Some("After".to_string())),
        ]
    );

    // Reorder, recaption and add a photo.
    let revision = contribution_revision::method_token(&Method::find_or_fail(method.id).await?).await?;
    let mut body = edit(
        json!([
            { "id": second.id.to_string(), "caption": "After, now first" },
            { "id": added.id.to_string(), "caption": "New detail" },
            { "id": first.id.to_string(), "caption": "Before" },
        ]),
        true,
    );
    body["revision"] = json!(revision);
    app.patch(&url).acting_as(&author).json(body).await.assert_redirect();
    let expected = vec![
        (second.id, Some(0), Some("After, now first".to_string())),
        (added.id, Some(1), Some("New detail".to_string())),
        (first.id, Some(2), Some("Before".to_string())),
    ];
    assert_eq!(method_gallery(method.id).await?, expected);

    // Malformed input fails before the method or its gallery change.
    let revision = contribution_revision::method_token(&Method::find_or_fail(method.id).await?).await?;
    let mut body = edit(json!([{ "id": second.id.to_string() }, { "id": "17abc" }]), true);
    body["title"] = json!("Should not be saved");
    body["revision"] = json!(revision);
    app.patch(&url)
        .acting_as(&author)
        .json(body)
        .await
        .assert_invalid(&["photos"]);
    assert_eq!(Method::find_or_fail(method.id).await?.title, "Updated title");
    assert_eq!(method_gallery(method.id).await?, expected);
    for id in [first.id, second.id, added.id] {
        assert!(!pending_deletion(id).await?);
    }

    // A form without the gallery field leaves the gallery alone.
    let revision = contribution_revision::method_token(&Method::find_or_fail(method.id).await?).await?;
    let mut body = edit(serde_json::Value::Null, false);
    body["revision"] = json!(revision);
    app.patch(&url).acting_as(&author).json(body).await.assert_redirect();
    assert_eq!(method_gallery(method.id).await?, expected);

    // Removing every photo is an explicit choice: the field is present, the list is not.
    let revision = contribution_revision::method_token(&Method::find_or_fail(method.id).await?).await?;
    let mut body = edit(serde_json::Value::Null, true);
    body["revision"] = json!(revision);
    app.patch(&url).acting_as(&author).json(body).await.assert_redirect();
    assert!(method_gallery(method.id).await?.is_empty());
    for id in [first.id, second.id, added.id] {
        assert!(pending_deletion(id).await?);
    }

    Ok(())
}

#[laravel::test]
async fn a_topic_with_its_first_method_attaches_photos(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("public");
    let author = User::factory().create().await?;
    let a = uploaded_photo(&author, "a").await?;
    let b = uploaded_photo(&author, "b").await?;

    let topic_body = |photos: serde_json::Value| {
        json!({
            "title": "Photographing small products",
            "description": "Lighting that worked at home.",
            "include_method": "1",
            "method_title": "Two lamps and white paper",
            "method_body": "Bounce both lamps off the paper.",
            "method_photos_present": "1",
            "method_photos": photos,
        })
    };

    app.post("/topics")
        .acting_as(&author)
        .json(topic_body(json!([{ "id": a.id.to_string() }, { "id": "nope" }])))
        .await
        .assert_invalid(&["method_photos"]);
    assert_eq!(Topic::query().filter(Topic::user_id.eq(author.id)).count().await?, 0);

    app.post("/topics")
        .acting_as(&author)
        .json(topic_body(json!([
            { "id": b.id.to_string(), "caption": "Setup" },
            { "id": a.id.to_string(), "caption": "Result" },
        ])))
        .await
        .assert_redirect();

    let topic = Topic::first_where(Topic::user_id.eq(author.id))
        .await?
        .expect("topic created");
    let method = Method::first_where(Method::topic_id.eq(topic.id))
        .await?
        .expect("method created");
    assert_eq!(
        method_gallery(method.id).await?,
        vec![
            (b.id, Some(0), Some("Setup".to_string())),
            (a.id, Some(1), Some("Result".to_string())),
        ]
    );

    Ok(())
}

#[laravel::test]
async fn experiences_attach_photos_and_reject_malformed_entries(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("public");
    let author = User::factory().create().await?;
    let trier = User::factory().create().await?;
    let topic = Topic::factory().for_(Topic::user, &author).create().await?;
    let method = Method::factory()
        .for_(Method::topic, &topic)
        .for_(Method::user, &author)
        .create()
        .await?;
    let a = uploaded_photo(&trier, "a").await?;
    let b = uploaded_photo(&trier, "b").await?;
    let url = format!("/topics/{}/methods/{}/experience", topic.slug, method.id);

    let method_rev = contribution_revision::method_token(&method).await?;
    app.put(&url)
        .acting_as(&trier)
        .json(json!({
            "outcome": "worked",
            "body": "Worked on the first try.",
            "method_revision": method_rev,
            "experience_revision": "new",
            "photos_present": "1",
            "photos": [
                { "id": b.id.to_string(), "caption": "Result" },
                { "id": a.id.to_string(), "caption": "" },
            ],
        }))
        .await
        .assert_redirect();

    let exp = Experience::first_where(Experience::method_id.eq(method.id) & Experience::user_id.eq(trier.id))
        .await?
        .expect("experience created");
    let expected = vec![(b.id, Some(0), Some("Result".to_string())), (a.id, Some(1), None)];
    assert_eq!(experience_gallery(exp.id).await?, expected);

    let method_rev = contribution_revision::method_token(&Method::find_or_fail(method.id).await?).await?;
    let exp_rev = experience_revision::token(Some(&exp)).await?;
    app.put(&url)
        .acting_as(&trier)
        .json(json!({
            "outcome": "partly",
            "body": "Should not be saved.",
            "method_revision": method_rev,
            "experience_revision": exp_rev,
            "photos_present": "1",
            "photos": [{ "id": "x" }],
        }))
        .await
        .assert_invalid(&["photos"]);

    let unchanged = Experience::find_or_fail(exp.id).await?;
    assert_eq!(unchanged.body, "Worked on the first try.");
    assert_eq!(experience_gallery(exp.id).await?, expected);
    assert!(!pending_deletion(a.id).await? && !pending_deletion(b.id).await?);

    Ok(())
}
