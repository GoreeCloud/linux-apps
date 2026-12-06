ALTER TABLE notes ADD COLUMN kind TEXT NOT NULL DEFAULT 'text' CHECK(kind IN ('text','checklist'));
ALTER TABLE notes ADD COLUMN color TEXT NOT NULL DEFAULT 'neutral' CHECK(color IN ('neutral','iris','lagoon','ember','moss'));
CREATE TABLE checklist_items (
 note_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
 position INTEGER NOT NULL CHECK(position BETWEEN 0 AND 99),
 text TEXT NOT NULL CHECK(length(CAST(text AS BLOB)) BETWEEN 1 AND 2048),
 checked INTEGER NOT NULL CHECK(checked IN (0,1)),
 PRIMARY KEY(note_id,position)
) STRICT;
