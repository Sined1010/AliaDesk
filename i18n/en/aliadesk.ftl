app-title = AliaDesk
app-comment = Offline shortcut manager for the COSMIC desktop
app-keywords = shortcut;desktop;launcher;appimage;

search-placeholder = Search apps
loading-apps = Loading apps…
filter-all = All
filter-on-desktop = On desktop
filter-system = System
filter-flatpak = Flatpak
filter-snap = Snap
filter-appimage = AppImage
filter-own = Own
badge-system = System
badge-flatpak = Flatpak
badge-snap = Snap
badge-appimage = AppImage
badge-user = User
hint-hidden = hidden
toggle-desktop = On desktop
list-empty = No matching entries
banner-desktop-missing = Desktop folder not found
banner-desktop-missing-path = Desktop folder not found: { $path }
banner-desktop-readonly = Desktop folder is read-only: { $path }
overwrite-title = Overwrite file?
overwrite-body = This file already exists and will be replaced: { $path }
overwrite-confirm = Overwrite
cancel = Cancel
reload = Reload
error-exists = File already exists: { $path }
error-not-managed = File is not managed by AliaDesk: { $path }
error-unsafe-path = Unsafe path or program: { $path }
error-unsafe-rename = A program path must not contain % or =. Please rename the file: { $path }
error-not-appimage = The file is not an AppImage.
error-invalid = The entry is invalid.
error-invalid-detail = The entry is invalid: { $detail }
error-same-file = This is the same file.
error-unfinished = Not all shortcuts were switched. The new version is at { $path }. Please save again. Reason: { $reason }
error-kept = That did not work. Your file is now at { $path }. Reason: { $reason }
error-launcher = This shortcut cannot be switched to the new location: { $path }. Nothing was moved. Please check this file. Reason: { $reason }
error-desktop-unavailable = The desktop folder is not available.
error-io = The file could not be read or written: { $reason }
new-button = + New / AppImage
settings = Settings
about = About AliaDesk
about-comments = Offline shortcut manager for the COSMIC desktop. License: GPL-3.0-or-later. Source code: https://github.com/Sined1010/AliaDesk
new-title = New shortcut
edit-title = Edit entry
type = Type
type-appimage = AppImage
type-program = Program or script
type-open = File or folder
type-url = Web link
target = Target
no-file = Nothing selected
pick-title = Select
pick-file = Choose file …
pick-folder = Choose folder …
pick-failed = The file chooser is not available.
drop-one-only = Please drag exactly one file or folder onto the window.
drop-not-local = This is not a file on this computer, or it cannot be reached.
drop-launcher = This is already a shortcut. Please drag the program or file itself.
reset = Reset
url = Address
url-placeholder = https://
url-invalid = Only http:// and https:// with a host name, without spaces.
name = Name
icon = Icon
icon-default = Default icon
icon-auto = Use the embedded PNG icon if available
icon-warning = This icon cannot be shown. Allowed are .svg, .png and .xpm.
icon-filter = Icons (SVG, PNG, XPM)
placement = Location
placement-in-place = Leave in place
placement-move = Move to the AppImage folder
placement-copy = Copy to the AppImage folder
make-executable = Make executable
not-executable-warning = Without “Make executable” the shortcut will not start, because the file is not executable.
terminal = Run in terminal
workdir = Working folder
workdir-none = None
check-desktop = Desktop shortcut
check-menu = COSMIC app menu
category = Category
category-none = None
cat-audiovideo = Audio and video
cat-audio = Audio
cat-video = Video
cat-development = Development
cat-education = Education
cat-game = Games
cat-graphics = Graphics
cat-network = Internet
cat-office = Office
cat-science = Science
cat-settings = Settings
cat-system = System
cat-utility = Accessories
save = Save
edit = Edit
remove = Remove
remove-title = Remove “{ $name }”?
remove-body = The AliaDesk app menu entry and desktop shortcut are deleted. The target itself stays unchanged.
remove-appimage-body =
    This affects all entries AliaDesk created for this AppImage: { $path }
    “Remove app menu entry only” deletes their app menu entries. “Remove everything” also deletes their desktop shortcuts and the file, if it lies in the AppImage folder and nothing else uses it.
remove-menu-only = Remove app menu entry only
remove-everything = Remove everything
remove-everything-title = Remove everything?
remove-everything-body =
    All entries (app menu and desktop) that AliaDesk created for this AppImage are deleted: { $path }
    The file itself is only deleted if it lies in the AppImage folder and nothing else uses it, such as an autostart entry. Otherwise it is kept.
kept-file = File was kept: { $path }
kept-file-used = File was kept: { $path }. It is still used by: { $by }
pick-new-version = Choose new version …
replace-title = Update “{ $name }”?
replace-old = Old file: { $path }
replace-new = New file: { $path }
replace-moves = It is moved to the AppImage folder and made executable if needed.
replace-makes-executable = It stays where it is and is made executable if needed.
replace-running = Updating …
replace-unchecked = AliaDesk does not check where the new file came from or whether it starts.
replace-question = Delete the old version afterwards? This cannot be undone.
replace-stays = The old file stays, because AliaDesk only deletes real AppImages in an AppImage folder that not everyone can write to.
replace-keep = Keep old
replace-delete = Delete old
replace-confirm = Update
replace-kept = The old file was kept.
replace-kept-used = The old file was kept because it is still used by: { $path }
update-found = New version { $version } found: { $path }
update-found-unversioned = Another file with the same name found, probably newer: { $path }
notices-updates =
    { $count ->
        [one] 1 new version
       *[other] { $count } new versions
    }
notices-open = expanded
notices-closed = collapsed
target-missing = Not found: { $path }
app-not-installed = App not found, probably uninstalled
notices-problems =
    { $count ->
        [one] 1 broken shortcut
       *[other] { $count } broken shortcuts
    }
copy-outdated = The desktop shortcut starts the app in another way than its own launcher. “Renew” aligns it and overwrites changes of your own.
copy-refresh = Renew
notices-outdated =
    { $count ->
        [one] 1 outdated shortcut
       *[other] { $count } outdated shortcuts
    }
remove-missing-target = The target was not found. Is it on a drive that is not connected right now?
remove-not-installed = The app was not found. Is it on a drive that is not connected right now?
update-search = Look for new AppImage versions at start
download-dir = Folder searched as well: { $path }
setting-not-stored = The setting could not be saved. It only applies until AliaDesk is closed.
download-dir-none = No download folder set up
appimage-dir = AppImage folder
appimage-dir-default = ~/Applications (default)
appimage-dir-refused = This folder cannot be the AppImage folder. Please choose neither / nor your home folder nor a folder above it.
appimage-dir-ignored = The stored folder is not allowed, so the default applies: { $path }
appimage-dir-reset = Restore default
show-hidden = Show hidden apps
scan = Search AppImages in folder
scan-empty = No new AppImages found.
integrate = Integrate
