ALTER TABLE users ADD COLUMN class TEXT CHECK(class IN('11','12','done'));
