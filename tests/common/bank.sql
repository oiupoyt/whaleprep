-- Fixture question bank. The schema matches tools/import; plain SQL so the browser tests can load it too.
-- Units 1-2 are Physics, 3-4 Chemistry, 5-6 Maths. Question ids run 1-150, 25 per unit: 20 MCQ, then 5 NUM.
-- Units 4 and 6 have real names, one with a very long word and one very long, so a layout that cannot hold them fails a test.
-- Units 1, 3 and 5 make up the published paper. Question 120 (MCQ) and 125 (NUM, its last) have no verified answer.
CREATE TABLE units(id INTEGER PRIMARY KEY, subject TEXT NOT NULL CHECK(subject IN('Physics','Chemistry','Maths')), name TEXT NOT NULL, ord INTEGER NOT NULL, grade INTEGER NOT NULL CHECK(grade IN(11,12)), UNIQUE(subject,name));
CREATE TABLE topics(id INTEGER PRIMARY KEY, unit_id INTEGER NOT NULL REFERENCES units(id), name TEXT NOT NULL, UNIQUE(unit_id,name));
CREATE TABLE papers(id INTEGER PRIMARY KEY, title TEXT UNIQUE NOT NULL, date TEXT NOT NULL, shift INTEGER NOT NULL, year INTEGER NOT NULL, minutes INTEGER NOT NULL, expected INTEGER NOT NULL, rules TEXT NOT NULL, published INTEGER NOT NULL DEFAULT 0);
CREATE TABLE questions(id INTEGER PRIMARY KEY, source_id TEXT UNIQUE NOT NULL, topic_id INTEGER NOT NULL REFERENCES topics(id), paper_id INTEGER REFERENCES papers(id), paper_ord INTEGER, kind TEXT NOT NULL CHECK(kind IN('MCQ','NUM')), stem TEXT NOT NULL, options TEXT NOT NULL DEFAULT '[]', answer TEXT, solution TEXT NOT NULL, difficulty TEXT NOT NULL, year INTEGER NOT NULL, in_syllabus INTEGER NOT NULL);
CREATE INDEX q_topic ON questions(topic_id);
CREATE INDEX q_paper ON questions(paper_id,paper_ord);

INSERT INTO units(id,subject,name,ord,grade) VALUES
  (1,'Physics','Unit 1',1,11),(2,'Physics','Unit 2',2,12),
  (3,'Chemistry','Unit 3',1,11),(4,'Chemistry','Chemical Thermodynamics',2,12),
  (5,'Maths','Unit 5',1,11),(6,'Maths','Binomial Theorem and Its Simple Applications',2,12);
INSERT INTO topics(id,unit_id,name) SELECT id, id, 'Topic ' || id FROM units;
INSERT INTO papers(id,title,date,shift,year,minutes,expected,rules,published) VALUES
  (1,'JEE Main 2025 (Online) 22nd January Morning Shift','2025-01-22',1,2025,180,75,'{"right":4,"wrong":-1,"num_wrong":-1,"num_max":null}',1);

WITH RECURSIVE
  n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<149),
  q(id,unit,k) AS (SELECT i+1, i/25+1, i%25 FROM n)
INSERT INTO questions(id,source_id,topic_id,paper_id,paper_ord,kind,stem,options,answer,solution,difficulty,year,in_syllabus)
SELECT
  id,
  'fixture-' || id,
  unit,
  CASE WHEN unit%2=1 THEN 1 END,
  CASE WHEN unit%2=1 THEN (unit-1)/2*25+k+1 END,
  CASE WHEN k<20 THEN 'MCQ' ELSE 'NUM' END,
  '<p>Question ' || id || ': \(x_{' || k || '}\)</p>',
  CASE WHEN k<20 THEN json_array('Option A of ' || id, 'Option B of ' || id, 'Option C of ' || id, 'Option D of ' || id) ELSE '[]' END,
  CASE WHEN id IN(120,125) THEN NULL WHEN k<20 THEN substr('ABCD', k%4+1, 1) ELSE k || '.5' END,
  '<p>FIXTURE-SOLUTION ' || id || '</p>',
  CASE k%3 WHEN 0 THEN 'Easy' WHEN 1 THEN 'Medium' ELSE 'Hard' END,
  CASE WHEN unit%2=1 THEN 2025 ELSE 2022+(k/3)%3 END,
  1
FROM q;
