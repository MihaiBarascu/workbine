use app::models::{Method, MethodUpdate, SavedTopic, Topic, TopicLike, User};
use laravel::str::Uuid;
use laravel::testing::prelude::*;

#[laravel::test]
async fn public_topics_index_search_and_redirects_work(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let topic = Topic::factory()
        .for_(Topic::user, &user)
        .state(|t, _| {
            t.title("Automating product imports")
                .slug("automating-product-imports")
                .category(Some("automation".to_string()))
        })
        .create()
        .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_inertia()
        .component("topics/index");

    app.get("/topics?q=product&category=automation").await.assert_ok();

    app.get("/goals").await.assert_status(301).assert_redirect_to("/topics");

    app.get("/goals/create")
        .await
        .assert_status(301)
        .assert_redirect_to("/topics/create");

    app.get(format!("/topics/{}", topic.slug))
        .await
        .assert_ok()
        .assert_inertia()
        .component("topics/show");

    Ok(())
}

#[laravel::test]
async fn explore_offers_only_public_examples_to_guests(app: Application) -> laravel::Result<()> {
    let response = app.get("/topics").await;
    assert_eq!(response.assert_inertia().prop("exploreExample"), Some(&json!(null)));

    let user = User::factory().create().await?;
    let topic = Topic::factory().for_(Topic::user, &user).create().await?;
    Method::factory()
        .for_(Method::topic, &topic)
        .for_(Method::user, &user)
        .state(|m, _| m.hidden_at(Some(laravel::now().timestamp())))
        .create()
        .await?;

    let response = app.get("/topics").await;
    assert_eq!(
        response.assert_inertia().prop("exploreExample"),
        Some(&json!({"href": format!("/topics/{}", topic.slug), "is_method": false}))
    );

    let method = Method::factory()
        .for_(Method::topic, &topic)
        .for_(Method::user, &user)
        .create()
        .await?;
    let href = format!("/topics/{}/methods/{}", topic.slug, method.id);
    let response = app.get("/topics").await;
    assert_eq!(
        response.assert_inertia().prop("exploreExample"),
        Some(&json!({"href": href, "is_method": true}))
    );
    app.get(&href).await.assert_ok();

    let response = app.get("/topics").acting_as(&user).await;
    assert_eq!(response.assert_inertia().prop("exploreExample"), Some(&json!(null)));
    let response = app.get("/topics?scope=people").await;
    assert_eq!(response.assert_inertia().prop("exploreExample"), Some(&json!(null)));

    Ok(())
}

#[laravel::test]
async fn verified_users_can_create_topics_methods_likes_and_saves(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let reader = User::factory().create().await?;

    app.post("/topics")
        .acting_as(&author)
        .json(json!({
            "title": "Deploying Rust apps on Dokploy",
            "description": "Practical notes from production.",
            "category": "development",
            "tags": ["rust", "dokploy"],
            "include_method": true,
            "method_title": "Multi-stage Docker build",
            "method_body": "Compile in release mode and copy only the binary.",
        }))
        .await
        .assert_redirect();

    let topic = Topic::first_where(Topic::user_id.eq(author.id))
        .await?
        .expect("topic created");
    let method = Method::first_where(Method::topic_id.eq(topic.id))
        .await?
        .expect("method created");

    // Reader can save and like the topic.
    app.put(format!("/topics/{}/saved", topic.slug))
        .acting_as(&reader)
        .await
        .assert_redirect();
    assert!(
        SavedTopic::query()
            .filter(SavedTopic::user_id.eq(reader.id) & SavedTopic::topic_id.eq(topic.id))
            .exists()
            .await?
    );

    app.put(format!("/topics/{}/like", topic.slug))
        .acting_as(&reader)
        .await
        .assert_redirect();
    assert!(
        TopicLike::query()
            .filter(TopicLike::user_id.eq(reader.id) & TopicLike::topic_id.eq(topic.id))
            .exists()
            .await?
    );

    // Author cannot like their own topic.
    app.put(format!("/topics/{}/like", topic.slug))
        .acting_as(&author)
        .await
        .assert_forbidden();

    // Method update idempotency & conflict after protection.
    let mut method_mut = method.clone();
    laravel::model::update!(method_mut {
        protected_at: Some(laravel::now().timestamp())
    })
    .await?;

    let sub_id = Uuid::new_v4().to_string();
    app.post(format!("/topics/{}/methods/{}/updates", topic.slug, method.id))
        .acting_as(&author)
        .json(json!({
            "submission_id": sub_id,
            "body": "Verified on ARM64 Ubuntu 24.04.",
        }))
        .await
        .assert_redirect();

    assert_eq!(
        MethodUpdate::query()
            .filter(MethodUpdate::method_id.eq(method.id))
            .count()
            .await?,
        1
    );

    // Same submission_id + same body is idempotent.
    app.post(format!("/topics/{}/methods/{}/updates", topic.slug, method.id))
        .acting_as(&author)
        .json(json!({
            "submission_id": sub_id,
            "body": "Verified on ARM64 Ubuntu 24.04.",
        }))
        .await
        .assert_redirect();

    assert_eq!(
        MethodUpdate::query()
            .filter(MethodUpdate::method_id.eq(method.id))
            .count()
            .await?,
        1
    );

    Ok(())
}
