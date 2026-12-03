use app::models::{MediaImage, Topic, User};
use app::services::image_uploads;
use app::support::rich_text;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;

#[laravel::test]
async fn rich_text_sanitizes_links_and_rejects_images(_app: Application) -> laravel::Result<()> {
    let valid_doc = serde_json::json!({
        "type": "doc",
        "content": [{
            "type": "paragraph",
            "content": [{
                "type": "text",
                "text": "Check docs",
                "marks": [{ "type": "link", "attrs": { "href": "https://workbine.com" } }]
            }]
        }]
    })
    .to_string();

    let res = rich_text::prepare(Some(&valid_doc), "body")?;
    let (_, plain) = res.expect("valid doc parsed");
    assert_eq!(plain, "Check docs (https://workbine.com)");

    let mailto_doc = serde_json::json!({
        "type": "doc",
        "content": [{
            "type": "paragraph",
            "content": [{
                "type": "text",
                "text": "Email us",
                "marks": [{ "type": "link", "attrs": { "href": "mailto:hello@workbine.com" } }]
            }]
        }]
    })
    .to_string();
    assert!(rich_text::prepare(Some(&mailto_doc), "body")?.is_some());

    let bad_img_doc = serde_json::json!({
        "type": "doc",
        "content": [{ "type": "image", "attrs": { "src": "https://evil.test/x.png" } }]
    })
    .to_string();
    assert!(rich_text::prepare(Some(&bad_img_doc), "body").is_err());

    Ok(())
}

#[laravel::test]
async fn media_prune_removes_unreferenced_images(app: Application) -> laravel::Result<()> {
    let _app = app;
    let _disk = storage::fake("public");
    let user = User::factory().create().await?;

    storage::disk("public")?
        .put("images/orphan.webp", b"fake-webp".to_vec())
        .await?;

    let orphan = create!(MediaImage {
        user_id: Some(user.id),
        disk: "public".to_string(),
        path: "images/orphan.webp".to_string(),
        bytes: 9,
        width: 100,
        height: 100,
        pending_deletion: true,
    })
    .await?;

    let (deleted, failed) = image_uploads::prune().await?;
    assert_eq!(deleted, 1);
    assert_eq!(failed, 0);
    assert!(MediaImage::find(orphan.id).await?.is_none());

    Ok(())
}

fn app_with_revision() -> laravel::Application {
    app::testing::configure()
        .with_envs([
            ("WORKBINE_REVISION", "abc123def"),
            ("APP_NAME", "Workbine"),
            ("APP_URL", "https://workbine.test/"),
        ])
        .create()
}

#[laravel::test(app = app_with_revision)]
async fn security_headers_revision_sitemap_and_404_work(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _topic = Topic::factory().for_(Topic::user, &user).create().await?;

    app.get("/up")
        .await
        .assert_ok()
        .assert_header("x-workbine-revision", "abc123def")
        .assert_header("referrer-policy", "strict-origin-when-cross-origin");

    app.get("/sitemap.xml").await.assert_ok().assert_see("<urlset");

    app.get("/non-existent-route-xyz").await.assert_not_found();

    Ok(())
}

#[laravel::test(app = app_with_revision)]
async fn public_topics_render_metadata_in_initial_html(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let topic = Topic::factory()
        .for_(Topic::user, &user)
        .state(|t, _| {
            t.title("Repair a chair")
                .slug("repair-a-chair")
                .description(None::<String>)
        })
        .create()
        .await?;

    for (path, title, description) in [
        (
            "/topics".to_owned(),
            "Practical knowledge from real experience",
            "Explore a topic, compare different approaches, and see what happened when others tried them.",
        ),
        (
            format!("/topics/{}", topic.slug),
            "Repair a chair",
            "Methods and experiences about Repair a chair",
        ),
    ] {
        let response = app.get(&path).await;
        let html = response.assert_ok().text();
        let (head, _) = html
            .split_once("</head>")
            .expect("initial response contains a document head");
        for marker in [
            "<title",
            "name=\"description\"",
            "rel=\"canonical\"",
            "property=\"og:title\"",
            "property=\"og:description\"",
        ] {
            assert_eq!(head.matches(marker).count(), 1, "{path}: {marker}");
        }
        assert!(head.contains(&format!(">{title} - Workbine</title>")));
        assert!(head.contains(&format!("href=\"https://workbine.test{path}\"")));
        assert!(head.contains(&format!("name=\"description\" content=\"{description}\"")));
        assert!(head.contains(&format!("property=\"og:title\" content=\"{title}\"")));
        assert!(head.contains(&format!("property=\"og:description\" content=\"{description}\"")));
    }

    let html = app.get("/topics?q=chair").await.assert_ok().text();
    let (head, _) = html
        .split_once("</head>")
        .expect("search response contains a document head");
    assert!(!head.contains("rel=\"canonical\""));

    Ok(())
}
