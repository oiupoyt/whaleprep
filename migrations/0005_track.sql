ALTER TABLE users ADD COLUMN track TEXT NOT NULL DEFAULT 'jee' CHECK(track IN('jee','neet'));
