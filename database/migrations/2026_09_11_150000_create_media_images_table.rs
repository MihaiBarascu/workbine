use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("media_images", |table| {
            table.id();
            table
                .foreign_id("user_id")
                .nullable()
                .constrained()
                .null_on_delete();
            table.string("disk").length(64);
            table.string("path").unique();
            table.integer("bytes");
            table.integer("width");
            table.integer("height");
            table.boolean("pending_deletion").default(false);
            table.timestamps();

            table.index(["pending_deletion", "created_at"]);
            table.index(["user_id"]);
        })
        .await?;

    tx.schema()
        .alter("users", |table| {
            table
                .foreign_id("avatar_image_id")
                .nullable()
                .references("media_images")
                .null_on_delete();
            table.index(["avatar_image_id"]);
        })
        .await?;

    tx.schema()
        .alter("experiences", |table| {
            table
                .foreign_id("evidence_image_id")
                .nullable()
                .references("media_images")
                .null_on_delete();
            table.index(["evidence_image_id"]);
        })
        .await
}
