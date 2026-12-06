CREATE TABLE label_catalog_state (
 slot INTEGER PRIMARY KEY CHECK(slot=1),
 generation INTEGER NOT NULL CHECK(generation BETWEEN 0 AND 9007199254740991)
) STRICT;
INSERT INTO label_catalog_state VALUES(1,0);
CREATE TRIGGER label_catalog_labels_insert AFTER INSERT ON labels BEGIN UPDATE label_catalog_state SET generation=generation+1 WHERE slot=1; END;
CREATE TRIGGER label_catalog_labels_update AFTER UPDATE ON labels BEGIN UPDATE label_catalog_state SET generation=generation+1 WHERE slot=1; END;
CREATE TRIGGER label_catalog_labels_delete AFTER DELETE ON labels BEGIN UPDATE label_catalog_state SET generation=generation+1 WHERE slot=1; END;
CREATE TRIGGER label_catalog_note_labels_insert AFTER INSERT ON note_labels BEGIN UPDATE label_catalog_state SET generation=generation+1 WHERE slot=1; END;
CREATE TRIGGER label_catalog_note_labels_update AFTER UPDATE ON note_labels BEGIN UPDATE label_catalog_state SET generation=generation+1 WHERE slot=1; END;
CREATE TRIGGER label_catalog_note_labels_delete AFTER DELETE ON note_labels BEGIN UPDATE label_catalog_state SET generation=generation+1 WHERE slot=1; END;
CREATE TRIGGER label_catalog_saved_searches_insert AFTER INSERT ON saved_searches BEGIN UPDATE label_catalog_state SET generation=generation+1 WHERE slot=1; END;
CREATE TRIGGER label_catalog_saved_searches_update AFTER UPDATE ON saved_searches BEGIN UPDATE label_catalog_state SET generation=generation+1 WHERE slot=1; END;
CREATE TRIGGER label_catalog_saved_searches_delete AFTER DELETE ON saved_searches BEGIN UPDATE label_catalog_state SET generation=generation+1 WHERE slot=1; END;
CREATE TRIGGER label_catalog_editor_draft_update AFTER UPDATE ON editor_draft BEGIN UPDATE label_catalog_state SET generation=generation+1 WHERE slot=1; END;
