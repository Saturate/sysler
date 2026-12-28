ALTER TABLE calendars
    ADD COLUMN sealed_file bytea,
    ADD COLUMN fetching jsonb NOT NULL DEFAULT '{}';
