use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("moderation_reviews", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("fingerprint").length(64).unique();
            table.string("context").length(100);
            table.text("payload").nullable();
            table.json("categories");
            table.string("status").default("pending").index();
            table.text("review_note").nullable();
            table.timestamp("reviewed_at").nullable();
            table
                .foreign_id("reviewed_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();

            table.index(["created_at"]);
        })
        .await?;

    tx.schema()
        .alter("content_reports", |table| {
            table
                .foreign_id("reviewed_by")
                .nullable()
                .references("users")
                .null_on_delete();
        })
        .await?;

    tx.schema()
        .alter("users", |table| {
            table.timestamp("publishing_suspended_at").nullable();
        })
        .await
}
