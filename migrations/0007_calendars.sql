CREATE TABLE calendars (
    id uuid PRIMARY KEY,
    owner uuid NOT NULL REFERENCES users (id),
    name text NOT NULL,
    shared boolean NOT NULL,
    sealed_link bytea NOT NULL
);

CREATE INDEX calendars_by_owner ON calendars (owner);
