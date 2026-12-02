use app::models::{CommunityNotification, ContentReport, Method, Topic, User};
use app::support::contribution_revision;
use laravel::testing::prelude::*;

fn app_with_moderation() -> laravel::Application {
    app::testing::configure()
        .with_envs([
            ("COMMUNITY_REPORTS_ENABLED", "true"),
            ("MODERATION_ADMIN_USER_IDS", "3"),
        ])
        .create()
}

#[laravel::test(app = app_with_moderation)]
async fn notifications_and_reports_and_moderation_work(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let contributor = User::factory().create().await?;
    let moderator = User::factory().create().await?;

    let topic = Topic::factory().for_(Topic::user, &author).create().await?;

    // Contributor adds a method -> author receives a notification.
    app.post(format!("/topics/{}/methods", topic.slug))
        .acting_as(&contributor)
        .json(json!({
            "title": "Automated CSV sync",
            "body": "Run a scheduled import job every night.",
        }))
        .await
        .assert_redirect();

    let method = Method::first_where(Method::topic_id.eq(topic.id))
        .await?
        .expect("method created");

    let notif = CommunityNotification::first_where(
        CommunityNotification::user_id.eq(author.id) & CommunityNotification::method_id.eq(method.id),
    )
    .await?
    .expect("notification created");

    app.get("/notifications")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia()
        .component("notifications/index");

    app.post(format!("/notifications/{}/open", notif.id))
        .acting_as(&author)
        .await
        .assert_redirect_to(format!("/topics/{}/methods/{}", topic.slug, method.id));

    let updated_notif = CommunityNotification::find_or_fail(notif.id).await?;
    assert!(updated_notif.read_at.is_some());

    // Contributor reports the topic.
    app.post(format!("/reports/topic/{}", topic.id))
        .acting_as(&contributor)
        .json(json!({
            "reason": "spam",
            "details": "Looks promotional.",
        }))
        .await
        .assert_redirect();

    let report =
        ContentReport::first_where(ContentReport::target_type.eq("topic") & ContentReport::target_id.eq(topic.id))
            .await?
            .expect("report created");

    // Non-moderator cannot access moderation queue.
    app.get("/moderation").acting_as(&author).await.assert_forbidden();

    // Moderator can inspect and hide the reported topic.
    app.get("/moderation?kind=report")
        .acting_as(&moderator)
        .await
        .assert_ok()
        .assert_inertia()
        .component("moderation/index");

    app.post(format!("/moderation/report/{}", report.id))
        .acting_as(&moderator)
        .json(json!({
            "action": "hide",
            "note": "Confirmed spam content.",
            "publishing": "unchanged",
            "delete_images": false,
        }))
        .await
        .assert_redirect();

    let hidden_topic = Topic::find_or_fail(topic.id).await?;
    assert!(hidden_topic.hidden_at.is_some());

    // Check revision token helper still works cleanly.
    let _rev = contribution_revision::method_token(&method).await?;

    Ok(())
}
