use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("topics", |table| {
            table.string("category").length(40).nullable().index();
        })
        .await?;

    tx.schema()
        .create("topic_tags", |table| {
            table.id();
            table.foreign_id("topic_id").index().constrained().cascade_on_delete();
            table.string("name").length(24).index();

            table.unique(["topic_id", "name"]);
        })
        .await?;

    tx.schema()
        .create("topic_likes", |table| {
            table.id();
            table.foreign_id("topic_id").index().constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.timestamps();

            table.unique(["user_id", "topic_id"]);
        })
        .await
}
