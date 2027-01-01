app-title = AliaDesk
app-comment = Offline-Verwaltung für Verknüpfungen auf dem COSMIC-Desktop
app-keywords = Verknüpfung;Desktop;Starter;AppImage;

search-placeholder = Apps suchen
loading-apps = Apps werden geladen …
filter-all = Alle
filter-on-desktop = Auf Desktop
filter-system = System
filter-flatpak = Flatpak
filter-snap = Snap
filter-appimage = AppImage
filter-own = Eigene
badge-system = System
badge-flatpak = Flatpak
badge-snap = Snap
badge-appimage = AppImage
badge-user = Benutzer
hint-hidden = versteckt
toggle-desktop = Auf Desktop
list-empty = Keine passenden Einträge
banner-desktop-missing = Desktop-Ordner nicht gefunden
banner-desktop-missing-path = Desktop-Ordner nicht gefunden: { $path }
banner-desktop-readonly = Desktop-Ordner ist schreibgeschützt: { $path }
overwrite-title = Datei überschreiben?
overwrite-body = Diese Datei existiert bereits und wird ersetzt: { $path }
overwrite-confirm = Überschreiben
cancel = Abbrechen
reload = Neu einlesen
error-exists = Datei existiert bereits: { $path }
error-not-managed = Datei wird nicht von AliaDesk verwaltet: { $path }
error-unsafe-path = Unsicherer Pfad oder unsicheres Programm: { $path }
error-unsafe-rename = Ein Programmpfad darf weder % noch = enthalten. Bitte Datei umbenennen: { $path }
error-not-appimage = Die Datei ist kein AppImage.
error-invalid = Der Eintrag ist ungültig.
error-invalid-detail = Der Eintrag ist ungültig: { $detail }
error-same-file = Das ist dieselbe Datei.
error-unfinished = Nicht alle Verknüpfungen wurden umgestellt. Die neue Version liegt unter { $path }. Bitte noch einmal speichern. Grund: { $reason }
error-kept = Das hat nicht geklappt. Deine Datei liegt jetzt unter { $path }. Grund: { $reason }
error-launcher = Diese Verknüpfung lässt sich nicht auf den neuen Ort umstellen: { $path }. Es wurde nichts verschoben. Bitte diese Datei prüfen. Grund: { $reason }
error-desktop-unavailable = Der Desktop-Ordner ist nicht verfügbar.
error-io = Datei konnte nicht gelesen oder geschrieben werden: { $reason }
new-button = + Neu / AppImage
settings = Einstellungen
about = Über AliaDesk
about-comments = Offline-Verwaltung für Verknüpfungen auf dem COSMIC-Desktop. Lizenz: GPL-3.0-or-later. Quelltext: https://github.com/Sined1010/AliaDesk
new-title = Neue Verknüpfung
edit-title = Eintrag bearbeiten
type = Art
type-appimage = AppImage
type-program = Programm oder Skript
type-open = Datei oder Ordner
type-url = Web-Link
target = Ziel
no-file = Nichts gewählt
pick-title = Auswählen
pick-file = Datei wählen …
pick-folder = Ordner wählen …
pick-failed = Die Dateiauswahl ist nicht verfügbar.
drop-one-only = Bitte genau eine Datei oder einen Ordner auf das Fenster ziehen.
drop-not-local = Das ist keine Datei auf diesem Rechner, oder sie ist nicht erreichbar.
drop-launcher = Das ist schon eine fertige Verknüpfung. Bitte das Programm oder die Datei selbst ziehen.
reset = Zurücksetzen
url = Adresse
url-placeholder = https://
url-invalid = Erlaubt sind nur http:// und https:// mit einem Rechnernamen, ohne Leerzeichen.
name = Name
icon = Symbol
icon-default = Standard-Symbol
icon-auto = Eingebettetes PNG-Symbol verwenden, falls vorhanden
icon-warning = Dieses Symbol kann nicht angezeigt werden. Erlaubt sind .svg, .png und .xpm.
icon-filter = Symbole (SVG, PNG, XPM)
placement = Speicherort
placement-in-place = Am Ort lassen
placement-move = In den AppImage-Ordner verschieben
placement-copy = In den AppImage-Ordner kopieren
make-executable = Ausführbar machen
not-executable-warning = Ohne „Ausführbar machen“ startet die Verknüpfung nicht, weil die Datei nicht ausführbar ist.
terminal = Im Terminal ausführen
workdir = Arbeitsordner
workdir-none = Keiner
check-desktop = Desktop-Verknüpfung
check-menu = COSMIC-App-Menü
category = Kategorie
category-none = Keine
cat-audiovideo = Audio und Video
cat-audio = Audio
cat-video = Video
cat-development = Entwicklung
cat-education = Bildung
cat-game = Spiele
cat-graphics = Grafik
cat-network = Internet
cat-office = Büro
cat-science = Wissenschaft
cat-settings = Einstellungen
cat-system = System
cat-utility = Zubehör
save = Speichern
edit = Bearbeiten
remove = Entfernen
remove-title = „{ $name }“ entfernen?
remove-body = Der App-Menü-Eintrag und die Desktop-Verknüpfung von AliaDesk werden gelöscht. Das Ziel selbst bleibt unverändert.
remove-appimage-body =
    Betroffen sind alle Einträge, die AliaDesk für diese AppImage angelegt hat: { $path }
    „Nur App-Menü-Eintrag entfernen“ löscht ihre App-Menü-Einträge. „Alles entfernen“ löscht auch ihre Desktop-Verknüpfungen und die Datei, sofern sie im AppImage-Ordner liegt und nichts anderes sie benutzt.
remove-menu-only = Nur App-Menü-Eintrag entfernen
remove-everything = Alles entfernen
remove-everything-title = Alles entfernen?
remove-everything-body =
    Alle Einträge (App-Menü und Desktop), die AliaDesk für diese AppImage angelegt hat, werden gelöscht: { $path }
    Die Datei selbst wird nur gelöscht, wenn sie im AppImage-Ordner liegt und nichts anderes sie benutzt, etwa der Autostart. Sonst bleibt sie erhalten.
kept-file = Datei wurde behalten: { $path }
kept-file-used = Datei wurde behalten: { $path }. Sie wird noch benutzt von: { $by }
pick-new-version = Neue Version wählen …
replace-title = „{ $name }“ aktualisieren?
replace-old = Alte Datei: { $path }
replace-new = Neue Datei: { $path }
replace-moves = Sie wird in den AppImage-Ordner verschoben und, falls nötig, ausführbar gemacht.
replace-makes-executable = Sie bleibt an ihrem Ort und wird, falls nötig, ausführbar gemacht.
replace-running = Wird aktualisiert …
replace-unchecked = AliaDesk prüft nicht, woher die neue Datei stammt und ob sie startet.
replace-question = Soll die alte Version danach gelöscht werden? Gelöscht wird endgültig.
replace-stays = Die alte Datei bleibt liegen, denn AliaDesk löscht nur echte AppImages in einem AppImage-Ordner, in den nicht jeder schreiben darf.
replace-keep = Alte behalten
replace-delete = Alte löschen
replace-confirm = Aktualisieren
replace-kept = Die alte Datei wurde behalten.
replace-kept-used = Die alte Datei wurde behalten, weil sie noch benutzt wird von: { $path }
update-found = Neue Version { $version } gefunden: { $path }
update-found-unversioned = Andere Datei gleichen Namens gefunden, vermutlich neuer: { $path }
notices-updates =
    { $count ->
        [one] 1 neue Version
       *[other] { $count } neue Versionen
    }
notices-open = aufgeklappt
notices-closed = zugeklappt
target-missing = Nicht gefunden: { $path }
app-not-installed = App nicht gefunden, vermutlich deinstalliert
notices-problems =
    { $count ->
        [one] 1 defekte Verknüpfung
       *[other] { $count } defekte Verknüpfungen
    }
copy-outdated = Die Desktop-Verknüpfung startet die App anders, als sie es selbst vorsieht. „Erneuern“ gleicht sie an und überschreibt eigene Änderungen.
copy-refresh = Erneuern
notices-outdated =
    { $count ->
        [one] 1 veraltete Verknüpfung
       *[other] { $count } veraltete Verknüpfungen
    }
remove-missing-target = Das Ziel wurde nicht gefunden. Liegt es auf einem Laufwerk, das gerade nicht verbunden ist?
remove-not-installed = Die App wurde nicht gefunden. Liegt sie auf einem Laufwerk, das gerade nicht verbunden ist?
update-search = Beim Start nach neuen AppImage-Versionen suchen
download-dir = Zusätzlich durchsuchter Ordner: { $path }
setting-not-stored = Die Einstellung konnte nicht gespeichert werden. Sie gilt nur, bis AliaDesk geschlossen wird.
download-dir-none = Kein Download-Ordner eingerichtet
appimage-dir = AppImage-Ordner
appimage-dir-default = ~/Applications (Standard)
appimage-dir-refused = Dieser Ordner geht nicht als AppImage-Ordner. Bitte weder / noch den persönlichen Ordner noch einen Ordner darüber wählen.
appimage-dir-ignored = Der gespeicherte Ordner ist nicht erlaubt, deshalb gilt der Standard: { $path }
appimage-dir-reset = Standard wiederherstellen
show-hidden = Versteckte Apps anzeigen
scan = AppImages im Ordner suchen
scan-empty = Keine neuen AppImages gefunden.
integrate = Integrieren
