use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("methods", |table| {
            table.timestamp("protected_at").nullable();
        })
        .await?;

    db::query!(
        "UPDATE methods SET protected_at = COALESCE((SELECT MIN(experiences.created_at) FROM experiences WHERE experiences.method_id = methods.id AND experiences.user_id <> methods.user_id), CURRENT_TIMESTAMP) WHERE EXISTS (SELECT 1 FROM experiences WHERE experiences.method_id = methods.id AND experiences.user_id <> methods.user_id)"
    )
    .update()
    .await?;

    tx.schema()
        .create("method_updates", |table| {
            table.id();
            table.foreign_id("method_id").constrained().cascade_on_delete();
            table.uuid("submission_id");
            table.text("body");
            table.timestamps();

            table.unique(["method_id", "submission_id"]);
        })
        .await
}
