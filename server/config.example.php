<?php
// Kopieren nach config.php und anpassen.
return [
    // Nur Anfragen von dieser Herkunft erlauben (z. B. 'https://wkick.example.de'); '*' = alle
    'allow_origin' => '*',
    // Eigener TURN-Server (coturn) für Verbindungen hinter strengen NATs
    // (z. B. beide Spieler im selben Studentenwohnheim):
    // 'turn_url'    => 'turn:turn.example.de:3478',
    // 'turn_secret' => 'langes-geheimes-passwort',
];
