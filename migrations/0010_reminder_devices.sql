ALTER TABLE users ADD COLUMN reminded_by_ntfy boolean NOT NULL DEFAULT true;

CREATE TABLE devices (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users (id),
    sealed_address bytea NOT NULL
);

CREATE INDEX devices_by_user ON devices (user_id);

ALTER TABLE reminders_sent
    DROP CONSTRAINT reminders_sent_pkey,
    ADD COLUMN device_id uuid REFERENCES devices (id) ON DELETE CASCADE;

CREATE UNIQUE INDEX reminders_sent_once_per_channel
    ON reminders_sent (task_id, user_id, device_id) NULLS NOT DISTINCT;

CREATE INDEX reminders_sent_by_device ON reminders_sent (device_id);
