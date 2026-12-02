use app::models::{Experience, Method, SavedTopic, Topic, User};
use app::services::reputation;
use app::support::{contribution_revision, experience_revision};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn experiences_enforce_method_and_experience_revisions(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let trier = User::factory().create().await?;
    let topic = Topic::factory().for_(Topic::user, &author).create().await?;
    let method = Method::factory()
        .for_(Method::topic, &topic)
        .for_(Method::user, &author)
        .create()
        .await?;

    let method_rev = contribution_revision::method_token(&method).await?;

    // Wrong method revision is rejected.
    app.put(format!("/topics/{}/methods/{}/experience", topic.slug, method.id))
        .acting_as(&trier)
        .json(json!({
            "outcome": "worked",
            "body": "Tried it and it worked.",
            "method_revision": "stale-revision",
            "experience_revision": "new",
        }))
        .await
        .assert_unprocessable();

    assert_eq!(
        Experience::query()
            .filter(Experience::method_id.eq(method.id))
            .count()
            .await?,
        0
    );

    // Valid revision saves the experience and protects the method.
    app.put(format!("/topics/{}/methods/{}/experience", topic.slug, method.id))
        .acting_as(&trier)
        .json(json!({
            "outcome": "worked",
            "body": "Tried it and it worked cleanly.",
            "method_revision": method_rev,
            "experience_revision": "new",
        }))
        .await
        .assert_redirect();

    let exp = Experience::first_where(Experience::method_id.eq(method.id) & Experience::user_id.eq(trier.id))
        .await?
        .expect("experience created");

    let updated_method = Method::find_or_fail(method.id).await?;
    assert!(updated_method.protected_at.is_some());

    // Deleting requires matching experience_revision.
    let exp_rev = experience_revision::token(Some(&exp)).await?;
    app.delete(format!("/topics/{}/methods/{}/experience", topic.slug, method.id))
        .acting_as(&trier)
        .json(json!({ "experience_revision": exp_rev }))
        .await
        .assert_redirect();

    assert!(Experience::find(exp.id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn member_profiles_legacy_redirects_and_reputation_work(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let supporter = User::factory().create().await?;
    let topic = Topic::factory().for_(Topic::user, &author).create().await?;
    let method = Method::factory()
        .for_(Method::topic, &topic)
        .for_(Method::user, &author)
        .create()
        .await?;

    create!(SavedTopic {
        user_id: supporter.id,
        topic_id: topic.id,
    })
    .await?;
    create!(Experience {
        method_id: method.id,
        user_id: supporter.id,
        outcome: "worked".to_string(),
        body: "Worked well.".to_string(),
    })
    .await?;

    let rep = reputation::for_member(author.id).await?;
    assert_eq!(rep.supporters, 1);
    assert_eq!(rep.saves, 1);
    assert_eq!(rep.worked, 1);
    assert_eq!(rep.score, 6);

    let username = author.username.as_deref().unwrap();
    app.get(format!("/members/{}", author.id))
        .await
        .assert_status(301)
        .assert_redirect_to(format!("/members/{username}"));

    app.get(format!("/members/{username}"))
        .await
        .assert_ok()
        .assert_inertia()
        .component("members/show");

    Ok(())
}
