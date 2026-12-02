use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("media_images", |table| {
            table
                .foreign_id("gallery_method_id")
                .nullable()
                .references("methods")
                .null_on_delete();
            table
                .foreign_id("gallery_experience_id")
                .nullable()
                .references("experiences")
                .null_on_delete();
            table.small_integer("position").nullable();
            table.string("caption").length(140).nullable();

            table.index(["gallery_method_id", "position"]);
            table.index(["gallery_experience_id", "position"]);
        })
        .await
}
