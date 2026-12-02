use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("experiences", |table| {
            table.id();
            table.foreign_id("method_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("outcome").length(32);
            table.text("body");
            table.string("evidence_url").length(2048).nullable();
            table.date("tried_on").nullable();
            table.timestamps();

            table.unique(["method_id", "user_id"]);
            table.index(["method_id", "updated_at", "id"]);
            table.index(["user_id"]);
        })
        .await
}
