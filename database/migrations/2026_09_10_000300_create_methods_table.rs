use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("methods", |table| {
            table.id();
            table.foreign_id("topic_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("title").length(160);
            table.text("body");
            table.string("source_url").length(2048).nullable();
            table.timestamps();

            table.index(["topic_id", "created_at"]);
        })
        .await
}
