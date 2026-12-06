CREATE TABLE notes (
 id INTEGER PRIMARY KEY,
 title TEXT NOT NULL CHECK(length(CAST(title AS BLOB))<=1024),
 body TEXT NOT NULL CHECK(length(CAST(body AS BLOB))<=1048576),
 pinned INTEGER NOT NULL DEFAULT 0 CHECK(pinned IN (0,1)),
 archived INTEGER NOT NULL DEFAULT 0 CHECK(archived IN (0,1)),
 trashed INTEGER NOT NULL DEFAULT 0 CHECK(trashed IN (0,1)),
 revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>0)
) STRICT;
CREATE INDEX notes_view ON notes(trashed, archived, pinned DESC, id DESC);
CREATE VIRTUAL TABLE note_fts USING fts5(title,body,content='notes',content_rowid='id',tokenize='unicode61');
CREATE TRIGGER notes_ai AFTER INSERT ON notes BEGIN
 INSERT INTO note_fts(rowid,title,body) VALUES(new.id,new.title,new.body);
END;
CREATE TRIGGER notes_au AFTER UPDATE OF title,body ON notes BEGIN
 INSERT INTO note_fts(note_fts,rowid,title,body) VALUES('delete',old.id,old.title,old.body);
 INSERT INTO note_fts(rowid,title,body) VALUES(new.id,new.title,new.body);
END;
CREATE TRIGGER notes_ad AFTER DELETE ON notes BEGIN
 INSERT INTO note_fts(note_fts,rowid,title,body) VALUES('delete',old.id,old.title,old.body);
END;
