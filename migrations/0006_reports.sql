CREATE TABLE reports(id INTEGER PRIMARY KEY, qid INTEGER NOT NULL, reason TEXT NOT NULL CHECK(reason IN('answer','solution','text')), at INTEGER NOT NULL);
