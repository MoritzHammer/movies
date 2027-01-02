-- Freunde sehen gegenseitig, was sie gesehen haben, mit Tag und Sternen. accepted_at leer heißt: angefragt, aber noch
-- nicht zugesagt. Ablehnen, Zurückziehen und Beenden löschen die Zeile.
CREATE TABLE friendships (
    requester_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    addressee_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    requested_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    accepted_at TEXT,
    PRIMARY KEY (requester_id, addressee_id),
    CHECK (requester_id <> addressee_id)
) STRICT, WITHOUT ROWID;
-- Je zwei Nutzer höchstens eine Zeile, egal wer gefragt hat.
CREATE UNIQUE INDEX friendships_pair ON friendships (min(requester_id, addressee_id), max(requester_id, addressee_id));
CREATE INDEX friendships_addressee ON friendships (addressee_id);

-- Nur was hier steht, darf user_id von friend_id sehen.
CREATE VIEW friends AS
    SELECT requester_id AS user_id, addressee_id AS friend_id FROM friendships WHERE accepted_at IS NOT NULL
    UNION ALL
    SELECT addressee_id, requester_id FROM friendships WHERE accepted_at IS NOT NULL;
