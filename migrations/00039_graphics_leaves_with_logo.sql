-- A permanent template can leave with the channel logo while a clip takes
-- the logo off (commercials, idents, stretches marked without logo). Off for
-- every existing template, so nothing on air changes by itself.
ALTER TABLE graphics_templates ADD COLUMN leaves_with_logo INTEGER NOT NULL DEFAULT 0
    CHECK (leaves_with_logo IN (0, 1));
