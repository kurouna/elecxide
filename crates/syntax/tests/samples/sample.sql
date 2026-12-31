-- 注釈
CREATE TABLE points (id INT PRIMARY KEY, name TEXT);
SELECT count(id), name FROM points WHERE name = '日本' AND id > 10;
CREATE VIEW names AS SELECT name FROM points;
