-- Private mode: while on, nothing this device's adult or owner watches is
-- recorded (progress, plays, history). Per signed-in device, so it ends with
-- the session or a profile switch. Kids and guests are always tracked.
ALTER TABLE sessions ADD COLUMN private INTEGER NOT NULL DEFAULT 0;
