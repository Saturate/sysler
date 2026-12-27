ALTER TABLE projects ADD COLUMN board jsonb NOT NULL DEFAULT '{"columns": {}, "labels": {}}';
