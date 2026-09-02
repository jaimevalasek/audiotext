-- Provenance for text this app did not receive from the user directly.
--
-- An explanation is a derived artefact: the user needs to be able to tell, a
-- month later, that a paragraph came from a model rather than from their own
-- keyboard, and from which destination. Storing it as a plain label — provider
-- and model, never a key, never a URL with a token in it — keeps that visible
-- without inventing a second table for a single relationship.
--
-- The relationship to the source is already expressed by the existing columns:
-- `source_text` holds the clipboard snapshot and `final_text` holds the
-- explanation, so the pair travels together and an edit to one can never
-- overwrite the other (AC-AAT-explain-04).

ALTER TABLE ideas ADD COLUMN generated_by TEXT;
ALTER TABLE ideas ADD COLUMN generated_at TEXT;
