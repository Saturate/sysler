CREATE TABLE app_passwords (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name text NOT NULL,
    username text NOT NULL UNIQUE,
    hash bytea NOT NULL,
    made_on date NOT NULL DEFAULT current_date,
    last_used_on date
);

CREATE INDEX app_passwords_by_user ON app_passwords (user_id);
