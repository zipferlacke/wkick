# Musik

Eigene Musik in diesen Ordner legen und in `music.json` eintragen – sie ersetzt dann die eingebaute synthetische Musik:

```json
{
  "splash": "jingle.ogg",
  "menu": "menu.ogg",
  "intro": "intro.mp3"
}
```

- `splash` – Erkennungsmelodie beim Start (ca. 3,5 s; das Logo ist auf die eingebaute Melodie getaktet)
- `menu` – Hauptmenü, läuft in Schleife
- `intro` – Intro vor dem Anpfiff, einmal

Formate: ogg, mp3, m4a, wav. Leerer Eintrag = eingebaute Musik. Lautstärke: Einstellungen → Allgemein → Musik.
