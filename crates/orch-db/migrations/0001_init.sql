-- orch's state: what it knows and what it is doing. The bytes of artifacts live in the store
-- (orch-store); this database holds their records, and everything a run needs to be claimed,
-- retried, reused and explained. Times are timestamptz; the crate reads them as Unix seconds.

CREATE TABLE projects (
    name        text PRIMARY KEY,
    description text NOT NULL DEFAULT '',
    created_at  timestamptz NOT NULL DEFAULT now()
);

-- One version per tool name at a time; a run records the version it used.
CREATE TABLE tools (
    name          text PRIMARY KEY,
    version       text NOT NULL,
    command       jsonb NOT NULL,   -- orch_core::ToolCommand
    image         text,
    description   jsonb NOT NULL,   -- kitchen_tool::ToolDescription
    registered_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE pipelines (
    project    text NOT NULL REFERENCES projects (name) ON DELETE CASCADE,
    name       text NOT NULL,
    spec       jsonb NOT NULL,      -- orch_pipeline::PipelineSpec
    enabled    boolean NOT NULL DEFAULT true,
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (project, name)
);

-- One pipeline carried out on one triggering artifact: the same artifact never starts the same
-- pipeline twice.
CREATE TABLE chains (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project     text NOT NULL,
    pipeline    text NOT NULL,
    trigger     text NOT NULL,      -- the artifact's id
    state       text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'done', 'failed')),
    created_at  timestamptz NOT NULL DEFAULT now(),
    finished_at timestamptz,
    FOREIGN KEY (project, pipeline) REFERENCES pipelines (project, name) ON DELETE CASCADE,
    UNIQUE (project, pipeline, trigger)
);
CREATE INDEX chains_open ON chains (id) WHERE state = 'open';

CREATE TABLE runs (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project      text NOT NULL REFERENCES projects (name) ON DELETE CASCADE,
    chain        bigint REFERENCES chains (id) ON DELETE CASCADE,
    step         text,
    tool         text NOT NULL,
    tool_version text NOT NULL,
    operation    text NOT NULL,
    recipe       jsonb NOT NULL,
    params       jsonb NOT NULL,
    inputs       jsonb NOT NULL,    -- [orch_core::RunInputRef]
    run_key      text NOT NULL,
    state        text NOT NULL CHECK (state IN ('queued', 'running', 'succeeded', 'failed', 'reused', 'cancelled')),
    attempts     integer NOT NULL DEFAULT 0,
    max_attempts integer NOT NULL DEFAULT 3 CHECK (max_attempts >= 1),
    worker       text,
    lease_until  timestamptz,       -- a running run whose lease passed is taken back
    not_before   timestamptz,       -- a queued retry waits until then
    error        text,
    reused_from  bigint REFERENCES runs (id),
    report       jsonb,             -- kitchen_tool::RunReport
    created_at   timestamptz NOT NULL DEFAULT now(),
    started_at   timestamptz,
    finished_at  timestamptz
);
-- The queue: workers take the oldest ready run (FOR UPDATE SKIP LOCKED)
CREATE INDEX runs_queued ON runs (id) WHERE state = 'queued';
CREATE INDEX runs_leases ON runs (lease_until) WHERE state = 'running';
-- Reuse: a succeeded run with the same key gives its outputs
CREATE INDEX runs_succeeded_key ON runs (run_key) WHERE state = 'succeeded';
-- One live run per step of a chain (a failed or cancelled one can be retried)
CREATE UNIQUE INDEX runs_chain_step ON runs (chain, step)
    WHERE chain IS NOT NULL AND state NOT IN ('failed', 'cancelled');

CREATE TABLE artifacts (
    project    text NOT NULL REFERENCES projects (name) ON DELETE CASCADE,
    id         text NOT NULL,       -- sha256:<hex>, kitchen-artifacts identity
    kind       text NOT NULL,       -- family/format
    location   jsonb NOT NULL,      -- orch_core::Location
    bytes      bigint NOT NULL,
    files      bigint NOT NULL,
    origin     jsonb NOT NULL,      -- orch_core::Origin
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (project, id)
);
CREATE INDEX artifacts_kind ON artifacts (project, kind);
-- The watcher asks whether a file it found is already known, before hashing it
CREATE INDEX artifacts_external ON artifacts ((location ->> 'path')) WHERE location ->> 'at' = 'external';

-- What each run gave, by output port. Separate from artifacts: the same bytes can come from
-- several runs (and a reused run gives its source's outputs).
CREATE TABLE run_outputs (
    run      bigint NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
    port     text NOT NULL,
    project  text NOT NULL,
    artifact text NOT NULL,
    PRIMARY KEY (run, port, artifact),
    FOREIGN KEY (project, artifact) REFERENCES artifacts (project, id) ON DELETE CASCADE
);

CREATE TABLE review_flags (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    run        bigint NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
    output     text,
    reason     text NOT NULL,
    resolved   boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX review_flags_open ON review_flags (run) WHERE NOT resolved;

-- Every new run and every change of a run's state is announced on channel orch_runs: workers
-- wake on 'queued', the conductor on finished runs. The payload: {"id", "state", "chain"}.
CREATE FUNCTION orch_notify_run() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'INSERT' OR NEW.state IS DISTINCT FROM OLD.state THEN
        PERFORM pg_notify('orch_runs', json_build_object('id', NEW.id, 'state', NEW.state, 'chain', NEW.chain)::text);
    END IF;
    RETURN NEW;
END
$$;

CREATE TRIGGER runs_notify AFTER INSERT OR UPDATE OF state ON runs
    FOR EACH ROW EXECUTE FUNCTION orch_notify_run();
