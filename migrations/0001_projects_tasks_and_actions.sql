CREATE TABLE projects (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    archived boolean NOT NULL
);

CREATE TABLE members (
    project_id uuid NOT NULL REFERENCES projects (id),
    user_id uuid NOT NULL,
    role text NOT NULL CHECK (role IN ('viewer', 'editor', 'owner')),
    PRIMARY KEY (project_id, user_id)
);

CREATE INDEX members_by_user ON members (user_id);

CREATE TABLE tasks (
    id uuid PRIMARY KEY,
    body jsonb NOT NULL,
    project_id uuid NOT NULL GENERATED ALWAYS AS ((body ->> 'project')::uuid) STORED REFERENCES projects (id)
);

CREATE INDEX tasks_by_project ON tasks (project_id);

CREATE TABLE actions (
    id uuid PRIMARY KEY,
    submission jsonb NOT NULL,
    outcome jsonb NOT NULL,
    undone boolean NOT NULL DEFAULT false
);
