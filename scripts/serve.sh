#!/usr/bin/env bash
# Lokaler Testserver: Spiel unter http://localhost:8080/web/ , Lobby unter /server/api.php
cd "$(dirname "$0")/.."
echo "Spiel:  http://localhost:8080/web/"
echo "Lobby:  http://localhost:8080/server/api.php  (in den Einstellungen eintragen)"
php -S 0.0.0.0:8080 -t .
