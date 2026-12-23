ALTER TABLE users ADD COLUMN welcomed INTEGER NOT NULL DEFAULT 0;
CREATE INDEX practice_user ON practice(user_id,created_at);
CREATE INDEX attempts_user ON attempts(user_id);
CREATE INDEX papers_owner ON papers(owner_id);
