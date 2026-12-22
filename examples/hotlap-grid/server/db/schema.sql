BEGIN;

CREATE TABLE IF NOT EXISTS pilots (
    id text PRIMARY KEY CHECK (id ~ '^[0-9]{17}$'),
    name text NOT NULL CHECK (octet_length(name) BETWEEN 1 AND 120)
);
CREATE TABLE IF NOT EXISTS sessions (
    token_hash text PRIMARY KEY,
    pilot_id text NOT NULL REFERENCES pilots(id) ON DELETE CASCADE,
    expires_at timestamptz NOT NULL DEFAULT now() + interval '14 days'
);
CREATE TABLE IF NOT EXISTS login_states (
    token_hash text PRIMARY KEY,
    expires_at timestamptz NOT NULL DEFAULT now() + interval '10 minutes'
);
CREATE TABLE IF NOT EXISTS used_nonces (
    token_hash text PRIMARY KEY,
    expires_at timestamptz NOT NULL DEFAULT now() + interval '15 minutes'
);
CREATE TABLE IF NOT EXISTS devices (
    token_hash text PRIMARY KEY,
    pilot_id text NOT NULL REFERENCES pilots(id) ON DELETE CASCADE,
    expires_at timestamptz NOT NULL DEFAULT now() + interval '24 hours'
);
CREATE INDEX IF NOT EXISTS hotlap_devices_pilot ON devices (pilot_id);

CREATE TABLE IF NOT EXISTS circuits (
    id text PRIMARY KEY,
    track text NOT NULL,
    track_id text NOT NULL,
    layout text NOT NULL,
    car text NOT NULL,
    revision text NOT NULL,
    UNIQUE (track_id, layout, car, revision)
);
CREATE INDEX IF NOT EXISTS hotlap_circuits_directory ON circuits (track, layout, car, id);

CREATE TABLE IF NOT EXISTS laps (
    id text PRIMARY KEY,
    circuit_id text NOT NULL REFERENCES circuits(id),
    pilot_id text NOT NULL REFERENCES pilots(id),
    lap_ms bigint NOT NULL CHECK (lap_ms BETWEEN 1000 AND 3599999),
    digest text NOT NULL CHECK (digest ~ '^[a-f0-9]{64}$'),
    extension text NOT NULL CHECK (extension IN ('.gh', '.ghost')),
    size bigint NOT NULL CHECK (size BETWEEN 1 AND 16777216),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (circuit_id, pilot_id, digest)
);
CREATE INDEX IF NOT EXISTS hotlap_laps_recent ON laps (created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS hotlap_laps_board ON laps (circuit_id, lap_ms, created_at, id);
CREATE INDEX IF NOT EXISTS hotlap_laps_pilot_recent ON laps (pilot_id, created_at DESC);
CREATE INDEX IF NOT EXISTS hotlap_laps_digest ON laps (digest);

CREATE OR REPLACE FUNCTION append_hotlap(
    new_id text, circuit text, driver text, time_ms bigint,
    hash text, suffix text, bytes bigint
) RETURNS TABLE (id text, outcome text)
LANGUAGE plpgsql AS $$
DECLARE previous laps%ROWTYPE;
BEGIN
    -- One writer per pilot. The next statement sees commits that released the lock.
    PERFORM 1 FROM pilots AS p WHERE p.id = driver FOR UPDATE;
    SELECT l.* INTO previous FROM laps AS l
        WHERE l.circuit_id = circuit AND l.pilot_id = driver AND l.digest = hash;
    IF FOUND THEN
        RETURN QUERY SELECT previous.id, CASE WHEN previous.lap_ms = time_ms
            THEN 'replayed'::text ELSE 'conflict'::text END;
        RETURN;
    END IF;
    IF (SELECT count(*) FROM (
            SELECT l.id FROM laps AS l WHERE l.pilot_id = driver
                AND l.created_at >= now() - interval '24 hours' LIMIT 100
        ) AS daily) >= 100 THEN
        RETURN QUERY SELECT ''::text, 'limited'::text;
        RETURN;
    END IF;
    INSERT INTO laps (id,circuit_id,pilot_id,lap_ms,digest,extension,size)
    VALUES (new_id,circuit,driver,time_ms,hash,suffix,bytes);
    RETURN QUERY SELECT new_id, 'created'::text;
END;
$$;

COMMIT;
