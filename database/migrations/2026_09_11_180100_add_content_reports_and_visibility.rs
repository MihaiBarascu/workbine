use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for table_name in ["topics", "methods", "experiences"] {
        tx.schema()
            .alter(table_name, |table| {
                table.timestamp("hidden_at").nullable();
            })
            .await?;
    }

    tx.schema()
        .create("content_reports", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("target_type").length(20);
            table.big_integer("target_id");
            table.string("reason").length(30);
            table.text("details").nullable();
            table.string("status").length(20).default("open");
            table.text("review_note").nullable();
            table.timestamp("reviewed_at").nullable();
            table.timestamps();

            table.unique(["user_id", "target_type", "target_id"]);
            table.index(["status", "id"]);
        })
        .await
}
