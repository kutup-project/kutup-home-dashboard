-- What a check found, as the web interface shows it: a stable code it translates
-- (`checks.<code>` in web/src/locales) and the named values that text uses (a JSON object).
-- Rows written before this have neither; the interface shows their English `detail`.
ALTER TABLE checks ADD COLUMN code   TEXT;
ALTER TABLE checks ADD COLUMN params TEXT;
