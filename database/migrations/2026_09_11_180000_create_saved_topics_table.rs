use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("saved_topics", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("topic_id").constrained().cascade_on_delete();
            table.timestamps();

            table.unique(["user_id", "topic_id"]);
            table.index(["user_id", "created_at", "id"]);
            table.index(["topic_id"]);
        })
        .await
}
