#!/bin/sh
# Lists the questions students reported, the most reported first. Usage: deploy/reports.sh [ssh host]
ssh "${1:-whale-vps}" 'cd ~/services/whaleprep && sqlite3 -box -cmd "ATTACH '\''file:bank.db?mode=ro'\'' AS bank" "file:app.db?mode=ro" "
SELECT r.qid, count(*) AS n, group_concat(DISTINCT r.reason) AS why, date(max(r.at)/1000, '\''unixepoch'\'', '\''+330 minutes'\'') AS last, u.exam, u.name AS chapter, q.answer, substr(q.stem, 1, 60) AS question
FROM reports r JOIN bank.questions q ON q.id=r.qid JOIN bank.topics t ON t.id=q.topic_id JOIN bank.units u ON u.id=t.unit_id
GROUP BY r.qid ORDER BY n DESC, last DESC LIMIT 50"'
