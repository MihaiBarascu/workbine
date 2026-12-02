use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for table_name in ["methods", "experiences"] {
        tx.schema()
            .alter(table_name, |table| {
                table.json("body_document").nullable();
            })
            .await?;
    }

    tx.schema()
        .alter("media_images", |table| {
            table.boolean("rich_text").default(false);
            table
                .foreign_id("rich_method_id")
                .nullable()
                .references("methods")
                .null_on_delete();
            table
                .foreign_id("rich_experience_id")
                .nullable()
                .references("experiences")
                .null_on_delete();
        })
        .await
}
