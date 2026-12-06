CREATE TABLE labels (
 id INTEGER PRIMARY KEY,
 path TEXT NOT NULL UNIQUE CHECK(length(CAST(path AS BLOB)) BETWEEN 1 AND 80)
) STRICT;
CREATE TABLE note_labels (
 note_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
 label_id INTEGER NOT NULL REFERENCES labels(id),
 PRIMARY KEY(note_id,label_id)
) STRICT;
CREATE INDEX note_labels_by_label ON note_labels(label_id,note_id);
