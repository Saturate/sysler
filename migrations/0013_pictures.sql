CREATE TABLE pictures (
    user_id uuid PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    source text NOT NULL,
    bytes bytea NOT NULL CHECK (octet_length(bytes) <= 524288)
);
