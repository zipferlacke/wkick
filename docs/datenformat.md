# Datenformat für Mannschaften

Mannschaften kommen aus **Datenpaketen**. Ein Paket ist eine JSON-Datei mit beliebig vielen Teams, jedes Team mit beliebig vielen **Saisons**. Damit kannst du zum Beispiel einen Verein 2014 gegen denselben Verein 2024 antreten lassen, oder eine Nationalmannschaft aus zwei Turnieren.

Mitgeliefert sind nur **fiktive** Beispielteams (`web/data/teams/`). Echte Kader pflegst du selbst – für den privaten Gebrauch.

So kommen Pakete ins Spiel:

- **Mitgeliefert:** die Datei in `web/data/teams/` ablegen und in `web/data/index.json` eintragen. Logo-Bilder daneben, z. B. `web/data/teams/logos/`.
- **Importiert:** im Spiel über „Teams & Daten → Paket importieren“ (JSON oder CSV). Importierte Pakete liegen im Browser bzw. in der App (localStorage).

Bei Online-Spielen schickt jeder Spieler seine komplette Mannschaft mit. Dein Gegner braucht dein Paket also nicht.

## JSON

```json
{
  "format": "wkick-pack/1",
  "name": "Meine Bundesliga",
  "teams": [
    {
      "id": "fc-beispiel",
      "name": "FC Beispiel",
      "short": "FCB",
      "kind": "club",
      "country": "DE",
      "league": "Bundesliga",
      "seasons": [
        {
          "season": "2014",
          "formation": "4-2-3-1",
          "tactics": { "mentality": 0.6, "pressing": 0.7, "tempo": 0.6 },
          "kits": {
            "home": { "shirt": "#c8102e", "shorts": "#ffffff", "socks": "#c8102e" },
            "away": { "shirt": "#ffffff", "shorts": "#c8102e", "socks": "#ffffff",
                      "pattern": "stripes", "pattern_color": "#c8102e" },
            "gk":   { "shirt": "#2e2e2e", "shorts": "#222222", "socks": "#222222" }
          },
          "players": [
            { "name": "Max Muster", "number": 1, "pos": "TW", "ovr": 88, "height": 193 },
            { "name": "Erik Beispiel", "number": 9, "pos": "ST", "alt_pos": ["ZOM"], "foot": "L",
              "ovr": 86, "attr": { "pace": 91, "shooting": 89 } }
          ]
        }
      ]
    }
  ]
}
```

### Team

| Feld | Pflicht | Bedeutung |
|---|---|---|
| `id` | ja | eindeutig im Paket, nur `a-z 0-9 -` |
| `name`, `short` | ja / nein | Anzeigename, Kürzel (3 Zeichen) |
| `kind` | nein | `club` oder `national` (für den Filter) |
| `country`, `league` | nein | Land (Kürzel wie `DE`, `ES`, `GB`) und Liga – danach wird in der Teamauswahl geblättert |
| `logo` | nein | Wappen als Bild: Pfad relativ zum Paket (z. B. `logos/fcb.png`), `https://…` oder `data:image/…`. Fehlt es, erzeugt das Spiel ein Wappen aus Vereinsfarben und Kürzel |
| `seasons` | ja | mindestens eine Saison |

### Saison

| Feld | Bedeutung |
|---|---|
| `season` | beliebiger Text, z. B. `2014`, `2014/15`, `WM 1990` |
| `logo` | optional: Wappen nur für diese Saison (Vereine ändern ihr Logo manchmal) |
| `formation` | `4-4-2`, `4-3-3`, `4-2-3-1`, `4-1-4-1`, `4-5-1`, `3-5-2`, `3-4-3`, `5-3-2`, `5-4-1` |
| `tactics` | Werte von 0 bis 1: `mentality`, `pressing`, `line_height`, `width`, `tempo`, `passing_length` |
| `kits` | `home`, `away`, `gk` (optional `third`). Farben als Hex. `pattern`: `plain`, `stripes`, `hoops`, `half` mit `pattern_color`. `sleeves` = Ärmelfarbe |
| `players` | mindestens 11 Spieler, sinnvoll sind 18–26 |

Die beste Elf stellt das Spiel automatisch passend zur Formation auf. Im Menü lässt sie sich ändern.

### Spieler

| Feld | Bedeutung |
|---|---|
| `name` | Name |
| `number` | Rückennummer |
| `pos` | Hauptposition: `TW LV IV RV LWB RWB ZDM ZM LM RM ZOM LA RA ST` |
| `alt_pos` | weitere Positionen (Liste) |
| `foot` | `R` oder `L` |
| `height` | Größe in cm. Sie wirkt sich auf Kopfbälle und das Modell aus |
| `ovr` | Gesamtstärke 1–99. Aus ihr und der Position werden alle Einzelwerte abgeleitet |
| `attr` | einzelne Werte 1–99. Sie überschreiben die abgeleiteten Werte; eine Teilmenge genügt |

**Einzelwerte (`attr`):**

- Körper: `pace`, `accel`, `stamina`, `strength`, `agility`
- Passen, Schießen, Technik: `passing`, `vision`, `shooting`, `curve`, `dribbling`, `control`
- Abwehr: `tackling`, `marking`, `heading`
- Verhalten: `aggression` (mehr Fouls), `injury_prone` (Verletzungsanfälligkeit)
- `weak_foot` (1–5)
- Torwart: `gk_diving`, `gk_handling`, `gk_positioning`, `gk_reflexes`

Am schnellsten trägst du nur `ovr` ein. Wichtige Stärken ergänzt du dann gezielt, z. B. `"attr": {"pace": 96}` für einen schnellen Flügelspieler.

## CSV (schnelle Eingabe, z. B. aus Excel)

Trennzeichen `;` oder `,`. Die erste Zeile ist die Kopfzeile, eine Zeile steht für einen Spieler. Spalten `team`, `name`, `pos` sind Pflicht, alle anderen optional:

```
team;season;kind;short;shirt;shorts;socks;formation;name;number;pos;ovr;pace;shooting
FC Beispiel;2014;club;FCB;#c8102e;#ffffff;#c8102e;4-2-3-1;Max Muster;1;TW;88;;
FC Beispiel;2014;club;FCB;#c8102e;#ffffff;#c8102e;4-2-3-1;Erik Beispiel;9;ST;86;91;89
FC Beispiel;2024;club;FCB;#c8102e;#ffffff;#c8102e;4-3-3;Neuer Stürmer;9;ST;84;;
```

Alle `attr`-Namen von oben können als weitere Spalten dazukommen, außerdem `foot`, `height` und `country`. Eine Vorlage gibt es im Spiel unter „Teams & Daten → CSV-Vorlage“.

## Hinweis zu echten Daten

Vereinsnamen, Wappen, Trikots und Spielerbilder sind teils markenrechtlich geschützt. Spielerwerte aus Datenbanken wie Transfermarkt oder den EA-Ratings dürfen laut deren Nutzungsbedingungen nicht automatisiert übernommen werden. Für den privaten Gebrauch trägst du deine Daten selbst ein. Bitte veröffentliche keine Pakete mit fremden Marken.


## Aussehen der Spieler (`people` + `looks`)

Das Aussehen hängt nicht an der Saison-Liste, sondern an der **Person**. Im Datenpaket gibt es dafür einen
Block `people` – eine Map von Spieler-ID → Person mit einer **zeitlich sortierten** Liste `looks`.
Für eine Saison werden alle Einträge mit `from` ≤ Saison übereinandergelegt; spätere Einträge ändern nur die
Felder, die sie enthalten (z. B. Haare ab 2019 blond gefärbt). Liegt die Saison vor dem ersten Eintrag, gilt der erste.

```json
{
  "name": "Mein Paket",
  "people": {
    "erik-thiel": {
      "name": "Erik Thiel",
      "looks": [
        { "from": "2014", "height": 186, "weight": 81, "face": "european", "skin": "2",
          "hair_style": "short", "hair_color": "#5a3a20", "beard": "stubble", "boots": "#0a0a0a" },
        { "from": "2019", "hair_color": "#e8d8a8", "beard": "full" },
        { "from": "2022", "hair_style": "buzz" }
      ]
    }
  },
  "teams": [ { "seasons": [ { "season": "2019/20", "players": [ { "id": "erik-thiel", "name": "Erik Thiel", "pos": "ST" } ] } ] } ]
}
```

Ohne `id` wird der Name als Schlüssel benutzt (klein, ohne Akzente, Leerzeichen → `-`: „Erik Thiel“ → `erik-thiel`).
Ein `look`-Feld direkt am Spieler einer Saison überschreibt zusätzlich alles.

| Feld | Werte | |
|---|---|---|
| `height`, `weight` | cm, kg | Größe skaliert die Figur, Gewicht/Größe steuert schlank ↔ kräftig |
| `build` | 0 … 1 | Muskeln |
| `face` | `european`, `latin`, `arab`, `african`, `asian` | Gesichts- und Körperform |
| `skin` | `"1"` (sehr hell) … `"8"` (sehr dunkel) oder `"#rrggbb"` | |
| `freckles` | 0 … 1 | Sommersprossen |
| `hair_style` | `bald`, `buzz`, `short`, `medium`, `long`, `afro`, `mohawk` | |
| `hair_color`, `beard_color` | `"#rrggbb"` | |
| `beard` | `none`, `stubble`, `full`, `mustache`, `goatee` | |
| `sleeves` | `auto` (nach Wetter), `short`, `long` | |
| `boots` | `"#rrggbb"` | Schuhfarbe |

Fehlende Felder leitet das Spiel aus dem Namen ab – jeder Spieler sieht ohne Angaben immer gleich aus.

**Spieler-Editor** (Hauptmenü): Team, Saison und Spieler wählen, Werte mit links/rechts ändern, die Figur dreht
sich mit LB/RB (Tastatur Q/E), Y (Tastatur I) zoomt aufs Gesicht. „Aussehen ab Saison“ wählt den Eintrag in der
Zeitleiste. Gespeichert wird im Browser; „Eigene Änderungen exportieren“ lädt den `people`-Block als JSON herunter.


### Zusätzliche Felder (echte Ligen)

Pakete aus `scripts/data/build_leagues.py` haben je Spieler noch `age` und `stats` (Spiele, Minuten, Tore, Vorlagen, Karten, Fouls, gewonnene Kopfballduelle und Tacklings der Saison), je Saison `record.ppg` (Punkte pro Spiel). Das Spiel ignoriert sie; sie dienen zum Nachvollziehen der Werte.
