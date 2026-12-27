ALTER TABLE projects ADD COLUMN sequence bigint NOT NULL DEFAULT 0;

CREATE TABLE task_sequences (
    project_id uuid NOT NULL REFERENCES projects (id),
    task_id uuid NOT NULL,
    sequence bigint NOT NULL,
    PRIMARY KEY (project_id, task_id)
);

CREATE INDEX task_sequences_in_order ON task_sequences (project_id, sequence);
