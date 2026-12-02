use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("community_notifications", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table
                .foreign_id("actor_id")
                .references("users")
                .cascade_on_delete();
            table.foreign_id("method_id").constrained().cascade_on_delete();
            table
                .foreign_id("experience_id")
                .nullable()
                .constrained()
                .cascade_on_delete();
            table.timestamp("read_at").nullable();
            table.timestamps();

            table.index(["user_id", "read_at", "id"]);
        })
        .await
}
