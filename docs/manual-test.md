# Manueller Test auf dem echten COSMIC-Desktop

Dieser Durchlauf prüft, was die automatischen Tests nicht können: Fenster, Klicks, Dateiauswahl über das Portal sowie Desktop und App-Menü in COSMIC.

**Vorbereitung**
- Eine echte AppImage nach `~/Downloads/Foo.AppImage` legen und mit `chmod -x` nicht ausführbar machen, damit Schritt 3 etwas zeigt.
- Im Projektordner `cargo run` starten.
- Bei längerem Start erscheint ein Ladekreis, bis die Liste oder eine Fehlermeldung zu sehen ist. Bei schnellem Start darf die Liste sofort erscheinen.
- Damit Desktop-Verknüpfungen sichtbar sind, muss in COSMIC der Inhalt des Schreibtischordners auf dem Desktop eingeblendet sein. Das geht über das Rechtsklick-Menü auf dem Desktop unter den Desktop-Ansichtsoptionen.

## AppImage

Bei einer Typ-2-AppImage mit eingebettetem PNG nach dem Import das Symbol in AliaDesk, im App-Menü und auf dem Schreibtisch vergleichen. Beim zweiten Import ein eigenes Symbol auswählen und dessen Vorrang prüfen. Ohne geeignetes Bild muss das Standardsymbol erscheinen.

1. Oben auf **„+ Neu / AppImage“** klicken. Als Art steht **AppImage** da, „Desktop-Verknüpfung“ und „COSMIC-App-Menü“ sind angehakt.
2. **„Datei wählen …“** klicken und die AppImage im Portal auswählen. Unter „Ziel“ erscheint der Pfad, als Name der Dateiname ohne `.AppImage`.
3. Weil die Datei nicht ausführbar ist, erscheint **„Ausführbar machen“** (angehakt). Bei einer ausführbaren Datei fehlt das Häkchen.
4. Speicherort **„In den AppImage-Ordner kopieren“** und Kategorie z. B. **Entwicklung** wählen, dann **Speichern**. Der Eintrag erscheint mit AppImage-Badge, eingeschaltetem Desktop-Schalter, Stift und Mülleimer.
5. Diese Dateien gibt es jetzt:
   - `~/Applications/Foo.AppImage` mit Rechten 755
   - `~/.local/share/applications/aliadesk-foo.desktop`
   - `~/Schreibtisch/aliadesk-foo.desktop`

   Im App-Menü steht die App unter Entwicklung.
6. **Entfernen (a):** Mülleimer klicken. Der Dialog zeigt den Pfad der AppImage-Datei. **„Nur App-Menü-Eintrag entfernen“** wählen. Der Menüeintrag ist weg, Desktop-Verknüpfung und Datei bleiben.
7. Mülleimer auf der jetzt reinen Desktop-Zeile klicken. Option (a) wird nicht mehr angeboten.
8. **Entfernen (b):** **„Alles entfernen“** wählen. Die Rückfrage zeigt den **genauen Pfad**. Bestätigen. Verknüpfung und `~/Applications/Foo.AppImage` sind weg.
9. **(b) mit Datei außerhalb des Ordners:** Erneut importieren, diesmal mit **„Am Ort lassen“**. Dann „Alles entfernen“ und bestätigen. Die Einträge sind weg, eine Meldung zeigt „Datei wurde behalten: <dein Home>/Downloads/Foo.AppImage“ mit vollem Pfad, und die Datei ist noch da. Danach mit „Verschieben“ importieren und einen Verweis anlegen: `ln -s ~/Applications/Foo.AppImage ~/.local/bin/foo-test`. „Alles entfernen“ behält die Datei, und die Meldung nennt den Verweis. Den Verweis wieder löschen.
10. **Überschreiben:** Zweimal mit „kopieren“ importieren. Beim zweiten Mal kommt **„Datei überschreiben?“** mit dem genauen Pfad.
    - „Abbrechen“ bringt dich zurück ins Formular.
    - „Speichern“ und danach „Überschreiben“ legt einen zweiten Eintrag `aliadesk-foo-2` an.

    Beide Einträge zeigen auf dieselbe Datei. Entfernen wirkt pro Datei, trifft also beide.
11. **Verschieben:** `~/Downloads/Bar.AppImage` mit **„In den AppImage-Ordner verschieben“** importieren. Danach liegt die Datei in `~/Applications` und nicht mehr in Downloads. Anschließend mit (b) entfernen.
    - **Vorhandene Verknüpfung:** Eine AppImage in `~/Downloads` zuerst mit „Am Ort lassen“ importieren, dann dieselbe Datei unter einem anderen Namen mit „In den AppImage-Ordner verschieben“. Beide Einträge zeigen danach auf die Datei in `~/Applications`, und es erscheint kein Hinweis auf eine defekte Verknüpfung.
    - **Geänderte Startzeile:** Wie eben, aber vor dem Verschieben in der ersten `.desktop`-Datei hinter den Pfad in `Exec=` ` --no-sandbox` schreiben. Der Import bricht ab, die Meldung nennt diese Verknüpfung, und die Datei liegt noch in `~/Downloads`.
    - Optional: Dieselbe Datei von einem schreibgeschützten USB-Stick (oder aus einem Ordner in `/dev/shm` mit `chmod 555`) verschieben und „Überschreiben“ bestätigen. Es kommt eine Fehlermeldung, und die alte Datei in `~/Applications` bleibt unverändert.
12. **Kategorie ändern:** Eine AppImage mit Menü importieren (Kategorie Entwicklung), dann auf den Stift klicken und **Grafik** wählen. Speichern. In der `.desktop`-Datei steht jetzt `Categories=Graphics;`, und im Menü wandert die App zu Grafik. Danach mit (b) entfernen.

## Programme, Dateien, Links

13. **Skript mit Terminal:** „+ Neu“ → **Programm oder Skript**, ein ausführbares Skript wählen, **„Im Terminal ausführen“** anhaken und speichern. Ein Doppelklick auf dem Desktop startet das Skript im COSMIC-Terminal.
14. **Skript ohne Ausführungsrecht:** Ein Skript nach `chmod -x` wählen. Es erscheinen **„Ausführbar machen“** (nicht angehakt) und ein Hinweis, dass die Verknüpfung sonst nicht startet. Anhaken und speichern. Danach hat das Skript zusätzlich das Ausführungsrecht (aus 644 wird 755, aus 600 wird 700) und startet per Doppelklick.
15. **Programm im Menü:** Ein Skript wählen und **„COSMIC-App-Menü“** anhaken. Es erscheint die Kategorie-Auswahl, z. B. Zubehör. Nach dem Speichern steht der Eintrag im App-Menü.
16. **Datei oder Ordner:** „+ Neu“ → **Datei oder Ordner** und einen Ordner wählen, z. B. `~/Dokumente`. Es gibt kein Menü-Häkchen. Ein Doppelklick auf dem Desktop öffnet den Ordner. Danach dasselbe mit einer PDF: Sie öffnet sich im PDF-Betrachter.
17. **Web-Link:**
    - Bei `ftp://x` erscheint der Hinweis „Erlaubt sind nur http:// und https:// …“, und Speichern bleibt grau.
    - Bei `https://example.org` verschwindet der Hinweis. Speichern, und das Desktop-Symbol öffnet den Browser.
18. **Desktop-Schalter bei reinen Desktop-Einträgen:** Beim Web-Link den Schalter „Auf Desktop“ ausschalten. Es kommt **zuerst eine Rückfrage**, es wird nicht sofort gelöscht.
19. **Bearbeiten:**
    - Stift beim Skript klicken. Das Formular ist ausgefüllt. Namen ändern, ein `.png`-Symbol wählen und speichern. Liste und Desktop zeigen beides neu an.
    - Dann die `.png` umbenennen und erneut auf den Stift klicken. Die Warnung „Dieses Symbol kann nicht angezeigt werden …“ erscheint.
    - In der `.desktop`-Datei des Skripts im Texteditor `StartupWMClass=probe` und `Name[de]=Probe` anfügen, dann über den Stift nur das Symbol ändern und speichern. Beide Zeilen sind noch da. Danach den Namen ändern: `Name[de]` ist weg, `StartupWMClass` bleibt, und der Desktop zeigt den neuen Namen.
20. **Entfernen ohne AppImage:** Mülleimer beim Web-Link klicken. Die Rückfrage sagt, dass das Ziel unverändert bleibt. Nach „Entfernen“ ist das Desktop-Symbol weg.

## Installierte Apps und Einstellungen

21. **Installierte App:** Bei z. B. Firefox den Schalter „Auf Desktop“ einschalten. Auf dem Schreibtisch erscheint eine Kopie mit dem Namen der App. Ausschalten, und die Kopie ist weg. Das Original in `/usr/share/applications` bleibt unberührt.
    - Die Maus nach dem Klick stillhalten. Der Schalter gleitet bis zum Ende, die anderen Zeilen und Knöpfe flackern nicht. Bei einem Fehler kehrt er zum ursprünglichen Stand zurück.
    - **Fremde Datei im Weg** – Nur im getrennten Testprofil eine neue Datei mit dem Namen des Starters anlegen, etwa mit `(set -C && echo fremd > ~/Schreibtisch/firefox.desktop)`. Falls das Anlegen fehlschlägt, abbrechen und die vorhandene Datei unberührt lassen. Den Schalter einschalten. Die Meldung „Datei existiert bereits“ zeigt den Pfad. Die Datei enthält weiterhin `fremd`. Danach nur die selbst angelegte Testdatei entfernen.
22. **Suche und Filter:**
    - Schnell zwischen mehreren Filtern wechseln. Sieben gleich breite Felder bleiben sichtbar. Alle Symbole bleiben sichtbar. Nur die aktive Auswahl zeigt zusätzlich den Namen und die Akzentfarbe. Die kurze Überblendung muss beim letzten Filter enden. Bei hellem und dunklem Design, schmalem und breitem Fenster, auf Deutsch und Englisch prüfen. Auch mit Tab und Pfeiltasten testen.
    - Fenster bis auf 360 Pixel verkleinern und wieder vergrößern. Auch bei eigenen und versteckten Apps mit langen Namen ohne Leerzeichen dürfen sich Texte und Bedienelemente nicht überdecken. Bearbeiten, Entfernen und „Auf Desktop“ müssen erreichbar bleiben. In den Fragen „… entfernen?“ und „… aktualisieren?“ einer AppImage stehen die drei Knöpfe dann untereinander, keiner ist abgeschnitten.
    - Bei mehr als 50 Apps die Fensterbreite so ändern, dass eine Beschreibung umbricht. Auch direkt danach und beim Neuladen mitten in der Liste müssen die Zeilen ohne Lücken oder Überschneidungen aufeinander folgen.
    - Mit Mausrad und Touchpad bis ans Ende und zurück scrollen. Unten auf wenige Treffer filtern, Suche leeren und Fensterbreite ändern. Namen, Symbole und Schalter müssen zusammenpassen. Auch bei langen Beschreibungen auf leere oder überlappende Zeilen achten.
    - Tippen filtert sofort nach Name und Beschreibung.
    - Die Filter Alle, Auf Desktop, System, Flatpak, Snap, AppImage und Eigene funktionieren.
    - Der gewählte Filter bleibt nach einem Neustart erhalten.
23. **Einstellungen** über das Menüsymbol oben rechts:
    - Der AppImage-Ordner zeigt „~/Applications (Standard)“. Einen anderen Ordner wählen: Er bleibt nach einem Neustart erhalten.
    - Wählst du `/`, `/home` oder deinen Home-Ordner, erscheint eine Warnung, und der Ordner wird nicht übernommen.
    - **„Standard wiederherstellen“** setzt den Ordner wieder auf `~/Applications`.
    - **„Versteckte Apps anzeigen“** blendet Apps mit dem Hinweis „versteckt“ ein und bleibt nach einem Neustart erhalten. Dazu gehören auch Apps nur für andere Desktops, etwa die GNOME-Hilfe.
    - Eine noch nicht eingebundene AppImage in den Ordner legen und **„AppImages im Ordner suchen“** klicken. Sie wird aufgelistet. **„Integrieren“** öffnet das Formular mit „Am Ort lassen“.

## Neue Version einer AppImage

Dafür eine echte AppImage als `Foo-1.2.AppImage` mit „In den AppImage-Ordner verschieben“ und mit Menü und Desktop importieren. Eine Kopie davon als `Foo-1.3.AppImage` nach `~/Downloads` legen. Frisch abgelegte Dateien bietet AliaDesk erst nach zehn Sekunden an, danach neu einlesen.

24. **Suche beim Start:** AliaDesk neu starten. Über der Liste steht eine Zeile **„1 neue Version“**. Ein Klick klappt sie auf: App, voller Pfad und „Aktualisieren“. Noch ein Klick, Esc oder ein Klick auf einen Filter klappt sie zu. Die App-Liste bleibt dabei vollständig.
25. **Abbrechen:** „Aktualisieren“ klicken. Die Frage nennt alte und neue Datei und sagt, dass die neue in den AppImage-Ordner verschoben wird. Mit „Abbrechen“ und beim zweiten Mal mit Esc schließen. Nichts hat sich geändert.
26. **Alte behalten:** „Aktualisieren“ → „Alte behalten“. Beide Dateien liegen in `~/Applications`, der Hinweis ist weg, und die App startet aus Menü und Desktop. Hat AliaDesk das Symbol aus der alten Version geholt, zeigen Liste, Menü und Desktop jetzt das der neuen. Ein selbst gewähltes Symbol bleibt.
26a. **Symbol zurücksetzen:** Bei einer AppImage mit eigenem Bild über den Stift ein anderes Symbol wählen und speichern. Dann im Formular beim Symbol „Zurücksetzen“ und speichern. Liste, Menü und Desktop zeigen wieder das Symbol aus der AppImage.
27. **Alte löschen über den Stift:** `Foo-1.4.AppImage` nach `~/Downloads` legen. Stift → **„Neue Version wählen …“** → Datei wählen, Namen ändern, Speichern. „Abbrechen“ führt zurück ins Formular, die Änderung ist noch da. Noch einmal speichern und „Alte löschen“ wählen. `Foo-1.3.AppImage` ist weg, `Foo-1.2.AppImage` noch da.
28. **Alte wird noch benutzt:** Vor dem Löschen einen Verweis anlegen, etwa `ln -s ~/Applications/Foo-1.4.AppImage ~/.local/bin/foo-test`. Danach auf 1.5 aktualisieren und „Alte löschen“ wählen. Die Meldung nennt den Verweis, und die Datei bleibt. Den Verweis wieder entfernen.
29. **Gleicher Name:** Eine AppImage ohne Nummer im Namen einrichten, dann über den Stift eine andere Datei mit demselben Namen wählen und verschieben. Es kommt die Frage zum Überschreiben, keine zweite Frage zur alten Datei.
30. **Einstellungen:** Die Suche ausschalten. Hinweise verschwinden sofort und bleiben nach einem Neustart weg. Wieder einschalten, einen anderen Ordner wählen und dort eine neuere Version ablegen. Sie wird nach „Neu einlesen“ gefunden.

## Kaputte Starter und Tastatur

31. **Ziel fehlt:** Eine Verknüpfung auf eine Testdatei anlegen, die Datei umbenennen und neu einlesen. Über der Liste steht „1 defekte Verknüpfung“, aufgeklappt mit „Entfernen“. Die Zeile der App zeigt „Nicht gefunden“ mit Pfad. Der Mülleimer fragt nach einem nicht verbundenen Laufwerk.
32. **App deinstalliert:** Eine entbehrliche App auf den Desktop legen, sie deinstallieren und neu einlesen. Die Zeile bleibt mit „App nicht gefunden, vermutlich deinstalliert“, hat einen Mülleimer und keinen Stift.

32a. **Veraltete Verknüpfung:** Eine App auf den Desktop legen. In der Kopie auf dem Schreibtisch die Zeile `Exec=` in einem Texteditor ändern, speichern und neu einlesen. Über der Liste steht „1 veraltete Verknüpfung“. „Erneuern“ stellt die Zeile wieder her, der Hinweis verschwindet.
33. **Strg+N** öffnet das Formular für eine neue Verknüpfung, auch wenn das Suchfeld aktiv ist. Bei offenem, halb ausgefülltem Formular ändert Strg+N nichts.

34. **Datei aufs Fenster ziehen**, jeweils aus COSMIC Dateien:
    - Eine AppImage, ein ausführbares Skript, eine PDF mit Leerzeichen und Umlaut im Namen und ein Ordner: Das Formular öffnet sich mit passender Art, Pfad und Namen. „Abbrechen“ legt nichts an, und die gezogene Datei bleibt, wo sie ist.
    - Zwei Dateien auf einmal und eine `.desktop`-Datei: nur ein Hinweis.
    - Bei offenem Formular ziehen: Das Formular bleibt unverändert.
    - Danach scrollen, filtern und einen Schalter betätigen. Alles reagiert wie vorher.

**Am Ende** alle Testeinträge mit AliaDesk entfernen und prüfen, dass in `~/Schreibtisch` und `~/.local/share/applications` keine `aliadesk-*`-Dateien übrig sind.
