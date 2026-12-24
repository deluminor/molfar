CREATE TABLE schema_migrations (
  version INTEGER PRIMARY KEY,
  applied_at INTEGER NOT NULL
);
CREATE TABLE sessions (
  id TEXT PRIMARY KEY,
  cwd TEXT NOT NULL,
  harness TEXT NOT NULL,
  model TEXT NOT NULL,
  model_settings TEXT NOT NULL DEFAULT '{}',
  runtime_mode TEXT NOT NULL,
  title TEXT NOT NULL,
  provider_session_id TEXT,
  blocks_json TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
, branch TEXT, context_used INTEGER, context_window INTEGER, archived INTEGER NOT NULL DEFAULT 0, worktree_cwd TEXT, has_user_message INTEGER NOT NULL DEFAULT 0, pinned INTEGER NOT NULL DEFAULT 0, linked_work_item_json TEXT, provider_account_id TEXT, worktree_removed INTEGER NOT NULL DEFAULT 0, is_draft INTEGER NOT NULL DEFAULT 0, automation_id TEXT, queued_messages_json TEXT NOT NULL DEFAULT '[]', queue_status TEXT, sidebar_hidden INTEGER NOT NULL DEFAULT 0, task_card_id TEXT, inbox_ask TEXT);
CREATE TABLE in_flight_sessions (
  session_id TEXT PRIMARY KEY,
  cwd TEXT NOT NULL,
  sort_index INTEGER NOT NULL
);
CREATE TABLE workspace_snapshot (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  snapshot_json TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE notes (
  id TEXT PRIMARY KEY,
  slug TEXT NOT NULL UNIQUE,
  title TEXT NOT NULL,
  body TEXT NOT NULL DEFAULT '',
  tags_json TEXT NOT NULL DEFAULT '[]',
  source_session_id TEXT,
  source_cwd TEXT,
  slug_pending INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
, content_kind TEXT NOT NULL DEFAULT 'note', artifact_kind TEXT);
CREATE INDEX notes_updated_idx
  ON notes (updated_at DESC, id);
CREATE INDEX sessions_cwd_cover_idx
  ON sessions (cwd, has_user_message, updated_at DESC, id, harness,
  model, runtime_mode, title, provider_session_id,
  created_at, branch, archived, pinned,
  linked_work_item_json, worktree_cwd, worktree_removed,
  is_draft, automation_id, sidebar_hidden, task_card_id);
CREATE TABLE worktree_removals (
  path TEXT PRIMARY KEY,
  sessions_json TEXT NOT NULL
);
CREATE INDEX sessions_legacy_inbox
  ON sessions (id) WHERE inbox_ask IS NOT NULL;
CREATE TABLE session_reminders (
  session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
  due_at INTEGER NOT NULL CHECK (due_at > 0),
  fired_at INTEGER
);
CREATE INDEX session_reminders_pending
  ON session_reminders (due_at) WHERE fired_at IS NULL;
CREATE TABLE automations (
  id TEXT PRIMARY KEY,
  definition_json TEXT NOT NULL,
  enabled INTEGER NOT NULL,
  next_run_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX automations_due_idx
  ON automations (enabled, next_run_at);
CREATE TABLE automation_runs (
  id TEXT PRIMARY KEY,
  automation_id TEXT NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL,
  run_json TEXT NOT NULL
);
CREATE INDEX automation_runs_history_idx
  ON automation_runs (automation_id, created_at DESC);
CREATE TABLE automation_event_claims (
  automation_id TEXT NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
  event_key TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (automation_id, event_key)
);
CREATE TABLE task_board_cards (
  id TEXT PRIMARY KEY,
  number INTEGER NOT NULL UNIQUE,
  project_cwd TEXT NOT NULL,
  title TEXT NOT NULL,
  description TEXT NOT NULL,
  acceptance_criteria TEXT NOT NULL DEFAULT '',
  column_id TEXT NOT NULL,
  run_state TEXT NOT NULL DEFAULT 'idle',
  position REAL NOT NULL,
  base_ref TEXT,
  base_sha TEXT,
  branch TEXT,
  worktree_path TEXT,
  grill_round INTEGER NOT NULL DEFAULT 0,
  rework_cycle INTEGER NOT NULL DEFAULT 0,
  overrides_json TEXT NOT NULL DEFAULT '{}',
  last_error TEXT,
  delivery_json TEXT,
  archived INTEGER NOT NULL DEFAULT 0,
  queued_at INTEGER,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX task_board_cards_queue_idx
  ON task_board_cards (run_state, queued_at);
CREATE TABLE task_board_stage_runs (
  id TEXT PRIMARY KEY,
  card_id TEXT NOT NULL REFERENCES task_board_cards(id) ON DELETE CASCADE,
  stage TEXT NOT NULL,
  attempt INTEGER NOT NULL,
  session_id TEXT,
  harness TEXT NOT NULL,
  model TEXT NOT NULL,
  settings_json TEXT NOT NULL,
  runtime_mode TEXT NOT NULL,
  template_version INTEGER NOT NULL,
  dispatch TEXT NOT NULL,
  status TEXT NOT NULL,
  error TEXT,
  head_before TEXT,
  porcelain_before TEXT,
  fingerprint_before TEXT,
  head_after TEXT,
  started_at INTEGER NOT NULL,
  completed_at INTEGER
);
CREATE INDEX task_board_stage_runs_card_idx
  ON task_board_stage_runs (card_id, started_at);
CREATE TABLE task_board_artifacts (
  id TEXT PRIMARY KEY,
  card_id TEXT NOT NULL REFERENCES task_board_cards(id) ON DELETE CASCADE,
  kind TEXT NOT NULL,
  version INTEGER NOT NULL,
  source TEXT NOT NULL,
  stage_run_id TEXT,
  created_at INTEGER NOT NULL,
  UNIQUE (card_id, kind, version)
);
CREATE TABLE task_board_settings (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  json TEXT NOT NULL
);
CREATE TABLE orchestration_runs (lead_id TEXT PRIMARY KEY, state TEXT NOT NULL);
CREATE TABLE orchestration_sidebar (lead_id TEXT PRIMARY KEY, summary TEXT NOT NULL);
CREATE TABLE orchestration_workers (session_id TEXT PRIMARY KEY, lead_id TEXT NOT NULL);
CREATE TABLE familiar_transcripts (
  session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE
);
CREATE TABLE familiar_turns (
  session_id TEXT NOT NULL REFERENCES familiar_transcripts(session_id) ON DELETE CASCADE,
  seq INTEGER NOT NULL,
  PRIMARY KEY (session_id, seq)
);
CREATE TABLE familiar_blocks (
  session_id TEXT NOT NULL REFERENCES familiar_transcripts(session_id) ON DELETE CASCADE,
  seq INTEGER NOT NULL,
  block_id TEXT NOT NULL,
  block_json TEXT NOT NULL,
  search_text TEXT NOT NULL,
  is_user INTEGER NOT NULL,
  is_draft INTEGER NOT NULL,
  PRIMARY KEY (session_id, seq),
  UNIQUE (session_id, block_id)
);
CREATE INDEX familiar_blocks_user ON familiar_blocks(session_id, is_user, is_draft);
INSERT INTO schema_migrations(version,applied_at) VALUES
  (1,1),(2,1),(3,1),(4,1),(5,1),(6,1),(7,1),(8,1),(9,1),(10,1),
  (11,1),(12,1),(13,1),(14,1),(15,1),(16,1),(17,1),(18,1),(19,1),(20,1);
INSERT INTO sessions(id,cwd,harness,model,runtime_mode,title,blocks_json,created_at,updated_at,has_user_message,task_card_id) VALUES
  ('s1','/code/alpha','claude','opus','chat','Alpha','[]',1,3,1,NULL),
  ('s2','/code/beta','codex','gpt','chat','Beta','[]',1,2,1,NULL),
  ('s3','/code/alpha','claude','opus','chat','Gamma','[]',1,1,1,'c1');
INSERT INTO session_reminders(session_id,due_at) VALUES('s2',99);
INSERT INTO familiar_transcripts(session_id) VALUES('s1');
INSERT INTO familiar_turns(session_id,seq) VALUES('s1',1);
INSERT INTO familiar_blocks(session_id,seq,block_id,block_json,search_text,is_user,is_draft)
  VALUES('s1',1,'b1','{}','hello',1,0);
INSERT INTO notes(id,slug,title,body,created_at,updated_at) VALUES
  ('n1','note-one','One','first',1,2),
  ('n2','note-two','Two','second',1,1);
INSERT INTO automations(id,definition_json,enabled,next_run_at,updated_at) VALUES('a1','{}',0,1,1);
INSERT INTO task_board_cards(id,number,project_cwd,title,description,column_id,position,created_at,updated_at) VALUES
  ('c1',1,'/code/alpha','Card one','ship it','backlog',1,1,1),
  ('c2',2,'/code/alpha','Card two','ship more','backlog',2,1,1);
INSERT INTO task_board_settings(id,json) VALUES(1,'{"lane":"backlog"}');
INSERT INTO workspace_snapshot(id,snapshot_json,updated_at)
  VALUES(1,'{"projectCwd":"/code/alpha","sessions":[],"tabs":[]}',1);
