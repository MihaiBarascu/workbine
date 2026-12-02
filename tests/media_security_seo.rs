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
        .with_envs([("WORKBINE_REVISION", "abc123def")])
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
