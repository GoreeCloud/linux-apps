CREATE TABLE editor_draft (
 slot INTEGER PRIMARY KEY CHECK(slot=1),
 generation INTEGER NOT NULL CHECK(generation BETWEEN 0 AND 9007199254740991),
 payload TEXT CHECK(payload IS NULL OR length(CAST(payload AS BLOB))<=7000000)
) STRICT;
INSERT INTO editor_draft(slot,generation,payload) VALUES(1,0,NULL);
