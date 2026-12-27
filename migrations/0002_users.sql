CREATE TABLE users (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    issuer text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('person', 'script')),
    external_id text NOT NULL,
    label text NOT NULL,
    UNIQUE (issuer, kind, external_id)
);

ALTER TABLE members ADD FOREIGN KEY (user_id) REFERENCES users (id);
