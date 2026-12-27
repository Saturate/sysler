ALTER TABLE users ADD COLUMN ntfy_topic text NOT NULL UNIQUE
    DEFAULT 'sysler-' || replace(gen_random_uuid()::text, '-', '');

CREATE TABLE reminders_sent (
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users (id),
    last jsonb NOT NULL,
    PRIMARY KEY (task_id, user_id)
);

CREATE INDEX open_tasks_with_a_reminder ON tasks (id)
    WHERE body ->> 'reminder' IS NOT NULL AND body -> 'status' ->> 'state' = 'open';
