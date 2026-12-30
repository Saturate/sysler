CREATE TABLE names_given_by_apps (
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    task_id uuid NOT NULL UNIQUE,
    name text NOT NULL,
    uid text NOT NULL,
    PRIMARY KEY (project_id, name),
    UNIQUE (project_id, uid)
);

CREATE INDEX names_given_by_apps_by_uid ON names_given_by_apps (uid);
