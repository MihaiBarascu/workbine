use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("bio").length(500).nullable();
            table.string("location").length(100).nullable();
            table.string("website").length(2048).nullable();
        })
        .await
}
