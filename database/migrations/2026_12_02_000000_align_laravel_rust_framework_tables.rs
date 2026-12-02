use laravel::db::{self, AnyTransaction, Driver};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if tx.driver() != Driver::Postgres {
        return Ok(());
    }

    db::query!(
        r#"
        DO $$
        DECLARE
            col_type text;
            col_name text;
        BEGIN
            SELECT data_type INTO col_type
            FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'sessions' AND column_name = 'last_activity';
            IF col_type IN ('integer', 'bigint') THEN
                TRUNCATE TABLE sessions;
                ALTER TABLE sessions ALTER COLUMN last_activity TYPE TIMESTAMPTZ USING to_timestamp(last_activity);
            END IF;

            SELECT data_type INTO col_type
            FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'cache' AND column_name = 'expiration';
            IF col_type IN ('integer', 'bigint') THEN
                TRUNCATE TABLE cache;
                ALTER TABLE cache ALTER COLUMN expiration TYPE TIMESTAMPTZ USING to_timestamp(expiration);
            END IF;

            SELECT data_type INTO col_type
            FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'cache_locks' AND column_name = 'expiration';
            IF col_type IN ('integer', 'bigint') THEN
                TRUNCATE TABLE cache_locks;
                ALTER TABLE cache_locks ALTER COLUMN expiration TYPE TIMESTAMPTZ USING to_timestamp(expiration);
            END IF;

            SELECT data_type INTO col_type
            FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'jobs' AND column_name = 'attempts';
            IF col_type = 'smallint' THEN
                ALTER TABLE jobs ALTER COLUMN attempts TYPE INTEGER;
            END IF;

            FOREACH col_name IN ARRAY ARRAY['reserved_at', 'available_at', 'created_at'] LOOP
                SELECT data_type INTO col_type
                FROM information_schema.columns
                WHERE table_schema = 'public' AND table_name = 'jobs' AND column_name = col_name;
                IF col_type IN ('integer', 'bigint') THEN
                    EXECUTE format(
                        'ALTER TABLE jobs ALTER COLUMN %I TYPE TIMESTAMPTZ USING to_timestamp(%I)',
                        col_name, col_name
                    );
                END IF;
            END LOOP;

            IF EXISTS (
                SELECT 1 FROM information_schema.columns
                WHERE table_schema = 'public' AND table_name = 'failed_jobs' AND column_name = 'uuid'
            ) AND NOT EXISTS (
                SELECT 1 FROM information_schema.columns
                WHERE table_schema = 'public' AND table_name = 'failed_jobs' AND column_name = 'job_id'
            ) THEN
                ALTER TABLE failed_jobs RENAME COLUMN uuid TO job_id;
            END IF;

            IF EXISTS (
                SELECT 1 FROM information_schema.columns
                WHERE table_schema = 'public' AND table_name = 'failed_jobs' AND column_name = 'exception'
            ) AND NOT EXISTS (
                SELECT 1 FROM information_schema.columns
                WHERE table_schema = 'public' AND table_name = 'failed_jobs' AND column_name = 'error'
            ) THEN
                ALTER TABLE failed_jobs RENAME COLUMN exception TO error;
            END IF;

            SELECT data_type INTO col_type
            FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'failed_jobs' AND column_name = 'failed_at';
            IF col_type = 'timestamp without time zone' THEN
                ALTER TABLE failed_jobs ALTER COLUMN failed_at TYPE TIMESTAMPTZ USING failed_at AT TIME ZONE 'UTC';
            END IF;

            FOREACH col_name IN ARRAY ARRAY['cancelled_at', 'created_at', 'finished_at'] LOOP
                SELECT data_type INTO col_type
                FROM information_schema.columns
                WHERE table_schema = 'public' AND table_name = 'job_batches' AND column_name = col_name;
                IF col_type IN ('integer', 'bigint') THEN
                    EXECUTE format(
                        'ALTER TABLE job_batches ALTER COLUMN %I TYPE TIMESTAMPTZ USING to_timestamp(%I)',
                        col_name, col_name
                    );
                END IF;
            END LOOP;
        END $$;
        "#
    )
    .statement()
    .await?;

    Ok(())
}
