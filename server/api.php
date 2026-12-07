<?php
/**
 * WKick Lobby-Server – reines PHP (ab 7.4), keine Websockets nötig.
 *
 * Aufgaben:
 *  - offene Spiele auflisten (Beitritt ohne Code)
 *  - private Spiele mit eigenem Code
 *  - WebRTC-Verbindungsdaten (Offer/Answer/ICE) zwischen Host und Gast austauschen
 * Das eigentliche Spiel läuft danach direkt zwischen den beiden Rechnern.
 *
 * Speicher: SQLite (pdo_sqlite). Konfiguration: config.php (siehe config.example.php).
 */
declare(strict_types=1);

$config = [
    'db'            => __DIR__ . '/data/lobby.sqlite',
    'allow_origin'  => '*',          // Tokens statt Cookies → '*' ist ok
    'stun'          => ['stun:stun.l.google.com:19302'],
    'turn_url'      => '',           // z. B. 'turn:turn.example.de:3478'
    'turn_secret'   => '',           // static-auth-secret von coturn
    'open_timeout'  => 30,           // Sekunden ohne Lebenszeichen → Spiel verschwindet aus der Liste
    'max_age'       => 7200,         // Lobby-Einträge werden danach gelöscht
    'rate_limit'    => 240,          // Anfragen pro Minute und IP
];
if (is_file(__DIR__ . '/config.php')) {
    $config = array_merge($config, require __DIR__ . '/config.php');
}

header('Content-Type: application/json; charset=utf-8');
header('Access-Control-Allow-Origin: ' . $config['allow_origin']);
header('Access-Control-Allow-Methods: POST, OPTIONS');
header('Access-Control-Allow-Headers: Content-Type');
header('Cache-Control: no-store');
if (($_SERVER['REQUEST_METHOD'] ?? '') === 'OPTIONS') {
    http_response_code(204);
    exit;
}

function out(array $data, int $code = 200): void
{
    http_response_code($code);
    echo json_encode($data, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
    exit;
}

function fail(string $msg, int $code = 400): void
{
    out(['error' => $msg], $code);
}

if (($_SERVER['REQUEST_METHOD'] ?? '') !== 'POST') {
    fail('Nur POST', 405);
}
$raw = file_get_contents('php://input', false, null, 0, 70000);
$in = json_decode($raw ?: '', true);
if (!is_array($in)) {
    fail('Ungültige Anfrage');
}

// ------------------------------------------------------------------ Datenbank
try {
    if (!is_dir(dirname($config['db']))) {
        mkdir(dirname($config['db']), 0770, true);
    }
    $db = new PDO('sqlite:' . $config['db'], null, null, [PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION]);
    $db->exec('PRAGMA journal_mode=WAL; PRAGMA busy_timeout=3000;');
    $db->exec('CREATE TABLE IF NOT EXISTS lobby (
        id TEXT PRIMARY KEY, name TEXT, code TEXT, public INTEGER, host_token TEXT, guest_token TEXT,
        guest_name TEXT, state TEXT, version INTEGER, created INTEGER, host_seen INTEGER)');
    $db->exec('CREATE TABLE IF NOT EXISTS msg (
        id INTEGER PRIMARY KEY AUTOINCREMENT, lobby TEXT, recipient TEXT, data TEXT, created INTEGER)');
    $db->exec('CREATE INDEX IF NOT EXISTS msg_l ON msg(lobby, recipient, id)');
    $db->exec('CREATE TABLE IF NOT EXISTS rate (ip TEXT, minute INTEGER, n INTEGER, PRIMARY KEY(ip, minute))');
} catch (Throwable $e) {
    fail('Datenbank nicht verfügbar (pdo_sqlite aktiv? Ordner data/ beschreibbar?)', 500);
}

$now = time();

// einfache Begrenzung pro IP
$ip = $_SERVER['REMOTE_ADDR'] ?? '0';
$minute = intdiv($now, 60);
$db->prepare('INSERT INTO rate(ip, minute, n) VALUES(?, ?, 1) ON CONFLICT(ip, minute) DO UPDATE SET n = n + 1')->execute([$ip, $minute]);
$st = $db->prepare('SELECT n FROM rate WHERE ip = ? AND minute = ?');
$st->execute([$ip, $minute]);
if ((int)$st->fetchColumn() > $config['rate_limit']) {
    fail('Zu viele Anfragen – bitte kurz warten', 429);
}

// gelegentlich aufräumen
if (random_int(1, 20) === 1) {
    $db->prepare('DELETE FROM msg WHERE created < ?')->execute([$now - $config['max_age']]);
    $db->prepare('DELETE FROM lobby WHERE created < ? OR (state = ? AND host_seen < ?)')->execute([$now - $config['max_age'], 'closed', $now - 60]);
    $db->prepare('DELETE FROM rate WHERE minute < ?')->execute([$minute - 2]);
}

function token(): string
{
    return bin2hex(random_bytes(16));
}

function clean_name($s, int $max = 24): string
{
    $s = trim(preg_replace('/[\x00-\x1F\x7F<>]/u', '', (string)$s) ?? '');
    return mb_substr($s === '' ? 'Spieler' : $s, 0, $max);
}

function clean_code($s): string
{
    return mb_strtolower(preg_replace('/[^A-Za-z0-9\-_]/', '', (string)$s) ?? '');
}

/** Lobby laden und Token prüfen → 'host' | 'guest' */
function auth(PDO $db, array $in): array
{
    $id = (string)($in['lobby'] ?? '');
    $tok = (string)($in['token'] ?? '');
    if (!preg_match('/^[a-f0-9]{12}$/', $id) || !preg_match('/^[a-f0-9]{32}$/', $tok)) {
        fail('Ungültige Lobby');
    }
    $st = $db->prepare('SELECT * FROM lobby WHERE id = ?');
    $st->execute([$id]);
    $l = $st->fetch(PDO::FETCH_ASSOC);
    if (!$l) {
        fail('Spiel existiert nicht mehr', 404);
    }
    if (hash_equals($l['host_token'], $tok)) {
        return [$l, 'host'];
    }
    if ($l['guest_token'] && hash_equals($l['guest_token'], $tok)) {
        return [$l, 'guest'];
    }
    fail('Kein Zugriff', 403);
}

$version = (int)($in['v'] ?? 0);

switch ($in['a'] ?? '') {
    case 'list':
        $st = $db->prepare('SELECT id, name, created FROM lobby WHERE public = 1 AND state = ? AND host_seen > ? AND version = ? ORDER BY created DESC LIMIT 50');
        $st->execute(['open', $now - $config['open_timeout'], $version]);
        $games = array_map(fn($r) => ['lobby' => $r['id'], 'name' => $r['name'], 'age' => $now - (int)$r['created']], $st->fetchAll(PDO::FETCH_ASSOC));
        out(['games' => $games]);

    case 'host':
        $code = clean_code($in['code'] ?? '');
        $public = !empty($in['public']) ? 1 : 0;
        if ($code !== '') {
            if (strlen($code) < 3) {
                fail('Code zu kurz (mind. 3 Zeichen)');
            }
            $st = $db->prepare('SELECT COUNT(*) FROM lobby WHERE code = ? AND state = ? AND host_seen > ?');
            $st->execute([$code, 'open', $now - $config['open_timeout']]);
            if ((int)$st->fetchColumn() > 0) {
                fail('Dieser Code ist gerade vergeben');
            }
        } elseif (!$public) {
            $code = substr(bin2hex(random_bytes(3)), 0, 5);
        }
        $id = bin2hex(random_bytes(6));
        $tok = token();
        $db->prepare('INSERT INTO lobby(id, name, code, public, host_token, guest_token, guest_name, state, version, created, host_seen)
            VALUES(?, ?, ?, ?, ?, NULL, NULL, ?, ?, ?, ?)')
            ->execute([$id, clean_name($in['name'] ?? ''), $code, $public, $tok, 'open', $version, $now, $now]);
        out(['lobby' => $id, 'token' => $tok, 'code' => $code]);

    case 'join':
        $name = clean_name($in['name'] ?? '');
        $db->beginTransaction();
        if (!empty($in['code'])) {
            $st = $db->prepare('SELECT * FROM lobby WHERE code = ? AND state = ? AND host_seen > ? ORDER BY created DESC LIMIT 1');
            $st->execute([clean_code($in['code']), 'open', $now - $config['open_timeout']]);
        } else {
            $st = $db->prepare('SELECT * FROM lobby WHERE id = ? AND public = 1 AND state = ? AND host_seen > ?');
            $st->execute([(string)($in['lobby'] ?? ''), 'open', $now - $config['open_timeout']]);
        }
        $l = $st->fetch(PDO::FETCH_ASSOC);
        if (!$l || $l['guest_token']) {
            $db->rollBack();
            fail('Spiel nicht gefunden oder schon voll', 404);
        }
        if ((int)$l['version'] !== $version) {
            $db->rollBack();
            fail('Anderer Spielstand (Version) – bitte beide aktualisieren');
        }
        $tok = token();
        $db->prepare('UPDATE lobby SET guest_token = ?, guest_name = ?, state = ? WHERE id = ?')->execute([$tok, $name, 'joining', $l['id']]);
        $db->prepare('INSERT INTO msg(lobby, recipient, data, created) VALUES(?, ?, ?, ?)')
            ->execute([$l['id'], 'host', json_encode(['type' => 'joined', 'name' => $name]), $now]);
        $db->commit();
        out(['lobby' => $l['id'], 'token' => $tok, 'host_name' => $l['name']]);

    case 'send':
        [$l, $role] = auth($db, $in);
        $data = $in['data'] ?? null;
        if (!is_array($data)) {
            fail('Keine Daten');
        }
        $json = json_encode($data, JSON_UNESCAPED_SLASHES);
        if (strlen($json) > 60000) {
            fail('Nachricht zu groß');
        }
        $to = $role === 'host' ? 'guest' : 'host';
        $db->prepare('INSERT INTO msg(lobby, recipient, data, created) VALUES(?, ?, ?, ?)')->execute([$l['id'], $to, $json, $now]);
        if ($role === 'host') {
            $db->prepare('UPDATE lobby SET host_seen = ? WHERE id = ?')->execute([$now, $l['id']]);
        }
        out(['ok' => true]);

    case 'poll':
        [$l, $role] = auth($db, $in);
        if ($role === 'host') {
            $db->prepare('UPDATE lobby SET host_seen = ? WHERE id = ?')->execute([$now, $l['id']]);
        }
        $st = $db->prepare('SELECT id, data FROM msg WHERE lobby = ? AND recipient = ? AND id > ? ORDER BY id LIMIT 100');
        $st->execute([$l['id'], $role, (int)($in['since'] ?? 0)]);
        $msgs = array_map(fn($r) => ['id' => (int)$r['id'], 'data' => json_decode($r['data'], true)], $st->fetchAll(PDO::FETCH_ASSOC));
        out(['messages' => $msgs, 'state' => $l['state'], 'guest' => $l['guest_name']]);

    case 'state':
        [$l, $role] = auth($db, $in);
        $state = (string)($in['state'] ?? '');
        if (!in_array($state, ['playing', 'closed'], true)) {
            fail('Ungültiger Status');
        }
        $db->prepare('UPDATE lobby SET state = ?, host_seen = ? WHERE id = ?')->execute([$state, $now, $l['id']]);
        if ($state === 'playing') {
            // Signaling ist erledigt – Nachrichten aufräumen
            $db->prepare('DELETE FROM msg WHERE lobby = ?')->execute([$l['id']]);
        }
        out(['ok' => true]);

    case 'ice':
        $servers = [['urls' => $config['stun']]];
        if ($config['turn_url'] && $config['turn_secret']) {
            // zeitlich begrenzte TURN-Zugangsdaten (coturn: use-auth-secret)
            $user = (string)($now + 6 * 3600) . ':wkick';
            $cred = base64_encode(hash_hmac('sha1', $user, $config['turn_secret'], true));
            $servers[] = ['urls' => [$config['turn_url']], 'username' => $user, 'credential' => $cred];
        }
        out(['iceServers' => $servers]);

    default:
        fail('Unbekannte Aktion');
}
