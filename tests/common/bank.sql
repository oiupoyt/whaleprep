-- Fixture question bank. The schema matches tools/import; plain SQL so the browser tests can load it too.
-- Units 1-2 are Physics, 3-4 Chemistry, 5-6 Maths. Question ids run 1-150, 25 per unit: 20 MCQ, then 5 NUM.
-- Units 4 and 6 have real names, one with a very long word and one very long, so a layout that cannot hold them fails a test.
-- Units 1, 3 and 5 make up the published paper. Question 120 (MCQ) and 125 (NUM, its last) have no verified answer.
-- Advanced units 1001 and 1005 hold questions 20001-20005, with no paper and no solution.
-- NEET units 2001 and 2101 hold questions 30001-30006, with no paper and no solution.
CREATE TABLE units(id INTEGER PRIMARY KEY, subject TEXT NOT NULL CHECK(subject IN('Physics','Chemistry','Maths','Biology')), name TEXT NOT NULL, ord INTEGER NOT NULL, grade INTEGER NOT NULL CHECK(grade IN(11,12)), exam TEXT NOT NULL DEFAULT 'main' CHECK(exam IN('main','advanced','neet')), UNIQUE(exam,subject,name));
CREATE TABLE topics(id INTEGER PRIMARY KEY, unit_id INTEGER NOT NULL REFERENCES units(id), name TEXT NOT NULL, UNIQUE(unit_id,name));
CREATE TABLE papers(id INTEGER PRIMARY KEY, title TEXT UNIQUE NOT NULL, date TEXT NOT NULL, shift INTEGER NOT NULL, year INTEGER NOT NULL, minutes INTEGER NOT NULL, expected INTEGER NOT NULL, rules TEXT NOT NULL, published INTEGER NOT NULL DEFAULT 0);
CREATE TABLE questions(id INTEGER PRIMARY KEY, source_id TEXT UNIQUE NOT NULL, topic_id INTEGER NOT NULL REFERENCES topics(id), paper_id INTEGER REFERENCES papers(id), paper_ord INTEGER, kind TEXT NOT NULL CHECK(kind IN('MCQ','NUM','MULTI')), stem TEXT NOT NULL, options TEXT NOT NULL DEFAULT '[]', answer TEXT, solution TEXT NOT NULL, difficulty TEXT NOT NULL, year INTEGER NOT NULL, in_syllabus INTEGER NOT NULL, source_label TEXT);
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

INSERT INTO units(id,subject,name,ord,grade,exam) VALUES
  (1001,'Physics','Unit 1',1,11,'advanced'),(1005,'Maths','Unit 5',1,11,'advanced');
INSERT INTO topics(id,unit_id,name) VALUES (100001,1001,'Topic 1001'),(100005,1005,'Topic 1005');
INSERT INTO questions(id,source_id,topic_id,paper_id,paper_ord,kind,stem,options,answer,solution,difficulty,year,in_syllabus,source_label) VALUES
  (20001,'advanced-20001',100001,NULL,NULL,'MCQ','<p>Advanced MCQ 20001: \(x_{0}\)</p>',json_array('Option A of 20001','Option B of 20001','Option C of 20001','Option D of 20001'),'A','','Hard',2019,1,'JEE Advanced 2019, Paper 1'),
  (20002,'advanced-20002',100001,NULL,NULL,'NUM','<p>Advanced NUM 20002: \(x_{1}\)</p>','[]','12.5','','Hard',2019,1,'JEE Advanced 2019, Paper 1'),
  (20003,'advanced-20003',100001,NULL,NULL,'MULTI','<p>Advanced MULTI 20003: \(x_{2}\)</p>',json_array('Option A of 20003','Option B of 20003','Option C of 20003','Option D of 20003'),'ABD','','Hard',2020,1,'JEE Advanced 2020, Paper 2'),
  (20004,'advanced-20004',100005,NULL,NULL,'MCQ','<p>Advanced MCQ 20004: \(x_{3}\)</p>',json_array('Option A of 20004','Option B of 20004','Option C of 20004','Option D of 20004'),'C','','Hard',2016,1,'JEE Advanced 2016, Paper 1'),
  (20005,'advanced-20005',100005,NULL,NULL,'MULTI','<p>Advanced MULTI 20005: \(x_{4}\)</p>',json_array('Option A of 20005','Option B of 20005','Option C of 20005','Option D of 20005'),'AC','','Hard',2016,1,'JEE Advanced 2016, Paper 1');

INSERT INTO units(id,subject,name,ord,grade,exam) VALUES
  (2001,'Physics','Unit 1',1,11,'neet'),(2101,'Biology','Biology Unit 1',1,11,'neet');
INSERT INTO topics(id,unit_id,name) VALUES (200001,2001,'Topic 2001'),(210001,2101,'Topic 2101');
INSERT INTO questions(id,source_id,topic_id,paper_id,paper_ord,kind,stem,options,answer,solution,difficulty,year,in_syllabus,source_label) VALUES
  (30001,'neet-30001',200001,NULL,NULL,'MCQ','<p>NEET MCQ 30001: \(x_{0}\)</p>',json_array('Option A of 30001','Option B of 30001','Option C of 30001','Option D of 30001'),'A','','Medium',2021,1,'NEET 2021'),
  (30002,'neet-30002',200001,NULL,NULL,'MCQ','<p>NEET MCQ 30002: \(x_{1}\)</p>',json_array('Option A of 30002','Option B of 30002','Option C of 30002','Option D of 30002'),'B','','Medium',2021,1,'NEET 2021'),
  (30003,'neet-30003',200001,NULL,NULL,'MCQ','<p>NEET MCQ 30003: \(x_{2}\)</p>',json_array('Option A of 30003','Option B of 30003','Option C of 30003','Option D of 30003'),'C','','Medium',2021,1,'NEET 2021'),
  (30004,'neet-30004',210001,NULL,NULL,'MCQ','<p>NEET MCQ 30004: \(x_{3}\)</p>',json_array('Option A of 30004','Option B of 30004','Option C of 30004','Option D of 30004'),'D','','Medium',2021,1,'NEET 2021'),
  (30005,'neet-30005',210001,NULL,NULL,'MCQ','<p>NEET MCQ 30005: \(x_{4}\)</p>',json_array('Option A of 30005','Option B of 30005','Option C of 30005','Option D of 30005'),'A','','Medium',2021,1,'NEET 2021'),
  (30006,'neet-30006',210001,NULL,NULL,'MCQ','<p>NEET MCQ 30006: \(x_{5}\)</p>',json_array('Option A of 30006','Option B of 30006','Option C of 30006','Option D of 30006'),'B','','Medium',2021,1,'NEET 2021');
