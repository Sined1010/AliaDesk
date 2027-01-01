// SPDX-License-Identifier: GPL-3.0-or-later
//! The "+ Neu / AppImage" form: its state, the pure rules and its view. Also used for editing.

use super::app::Message;
use crate::core::appimage::{
    ImportOptions, OldFile, Placement, Placing, ReplaceOptions, ReplaceProbe,
};
use crate::core::entry::{Kind, NewEntry};
use crate::core::fsops::Overwrite;
use crate::core::generator::CATEGORIES;
use crate::core::integration::{Location, Managed};
use crate::core::sanitize::validate_url;
use crate::fl;
use cosmic::iced::{Length, Padding};
use cosmic::prelude::*;
use cosmic::widget;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    AppImage,
    Program,
    Open,
    Url,
}

impl Type {
    pub const ALL: [Type; 4] = [Type::AppImage, Type::Program, Type::Open, Type::Url];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickTarget {
    File,
    /// Editing an AppImage: the file that takes the place of the current one.
    NewVersion,
    Folder,
    Workdir,
    Icon,
    AppImageDir,
    DownloadDir,
}

/// Switching an AppImage to a new version; the draft's `file` is then the new one.
#[derive(Debug, Clone)]
pub struct Replace {
    pub old: PathBuf,
    /// Opened from the list: only the question is shown, there is no form behind it.
    pub quick: bool,
    /// `None` until the background probe finished.
    pub probe: Option<ReplaceProbe>,
    /// The question about the old file is open.
    pub asking: bool,
    pub choice: Option<OldFile>,
    /// The files are being replaced: no cancelling any more.
    pub running: bool,
}

#[derive(Debug, Clone)]
pub struct Draft {
    pub ty: Type,
    /// Editing: the files carried by the row. Type, target and placement are fixed then.
    pub edit: Option<Vec<Managed>>,
    pub file: Option<PathBuf>,
    pub replace: Option<Replace>,
    pub url: String,
    pub name: String,
    /// Not editable, only kept when editing.
    pub comment: Option<String>,
    pub icon: Option<String>,
    pub categories: Vec<String>,
    pub terminal: bool,
    pub workdir: Option<PathBuf>,
    pub desktop: bool,
    pub menu: bool,
    pub placement: Placement,
    pub make_executable: bool,
    /// From the background probe: the picked file has no execute bit.
    pub needs_exec: bool,
    /// From the background probe: `check_icon` said Unsupported or Missing.
    pub icon_warning: bool,
    /// Import target that already exists, waiting for the overwrite confirmation.
    pub overwrite: Option<PathBuf>,
    pub error: Option<String>,
}

/// Form edits; `Probed` carries the background check for the file and icon it was made for.
#[derive(Debug, Clone)]
pub enum Field {
    Type(usize),
    Name(String),
    Url(String),
    Placement(Placement),
    Exec(bool),
    Desktop(bool),
    Menu(bool),
    Terminal(bool),
    Category(usize),
    ClearWorkdir,
    ClearIcon,
    Probed(Option<PathBuf>, Option<String>, bool, bool),
}

/// What Save does.
#[derive(Debug, Clone)]
pub enum Plan {
    /// Carried files, entry, chmod +x on the program first.
    Update(Vec<Managed>, NewEntry, bool),
    Replace {
        row: Vec<Managed>,
        entry: NewEntry,
        old: PathBuf,
        new: PathBuf,
        options: ReplaceOptions,
    },
    Import(PathBuf, ImportOptions),
    /// Entry, desktop, menu, chmod +x on the program first.
    Create(NewEntry, bool, bool, bool),
}

/// `Confirmed` only if the user confirmed exactly the path the import will now write.
pub fn overwrite_for(confirmed: Option<&Path>, target: Option<&Path>) -> Overwrite {
    match (confirmed, target) {
        (Some(c), Some(t)) if c == t => Overwrite::Confirmed,
        _ => Overwrite::Never,
    }
}

/// Name suggestion from a picked file: the file name, without `.AppImage` for AppImages.
pub fn name_from(p: &Path, ty: Type) -> String {
    let n = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cut = n.len().saturating_sub(".appimage".len());
    match n.get(cut..) {
        Some(tail) if ty == Type::AppImage && cut > 0 && tail.eq_ignore_ascii_case(".appimage") => {
            n[..cut].to_owned()
        }
        _ => n,
    }
}

impl Draft {
    pub fn new(ty: Type) -> Self {
        Draft {
            ty,
            edit: None,
            file: None,
            replace: None,
            url: String::new(),
            name: String::new(),
            comment: None,
            icon: None,
            categories: Vec::new(),
            terminal: false,
            workdir: None,
            desktop: true,
            menu: ty == Type::AppImage,
            placement: Placement::InPlace,
            // AppImages are meant to run; a script stays as the user left it unless ticked
            make_executable: ty == Type::AppImage,
            needs_exec: false,
            icon_warning: false,
            overwrite: None,
            error: None,
        }
    }

    pub fn edit(e: NewEntry, managed: Vec<Managed>) -> Self {
        let (ty, file, url) = match e.kind {
            Kind::AppImage(p) => (Type::AppImage, Some(p), String::new()),
            Kind::Executable(p) => (Type::Program, Some(p), String::new()),
            Kind::Open(p) => (Type::Open, Some(p), String::new()),
            Kind::Url(u) => (Type::Url, None, u),
        };
        let has = |l| managed.iter().any(|m| m.location == l);
        Draft {
            file,
            url,
            name: e.name,
            comment: e.comment,
            icon: e.icon,
            categories: e.categories,
            terminal: e.terminal,
            workdir: e.workdir,
            desktop: has(Location::Desktop),
            menu: has(Location::Menu),
            edit: Some(managed),
            ..Draft::new(ty)
        }
    }

    /// Menu entries are offered for AppImages and programs only.
    pub fn menu_shown(&self) -> bool {
        matches!(self.ty, Type::AppImage | Type::Program)
    }

    /// "Ausführbar machen" is offered for a file without execute bit: a new AppImage, or a
    /// program, also when edited (it can get a new file then; an AppImage keeps its file).
    pub fn exec_offered(&self) -> bool {
        self.needs_exec
            && match self.ty {
                Type::AppImage => self.edit.is_none() || self.replace.is_some(),
                Type::Program => true,
                Type::Open | Type::Url => false,
            }
    }

    pub fn update(&mut self, f: Field) {
        match f {
            Field::Type(i) => {
                if self.edit.is_none()
                    && let Some(&ty) = Type::ALL.get(i)
                {
                    *self = Draft::new(ty);
                }
            }
            Field::Name(n) => self.name = n,
            Field::Url(u) => self.url = u,
            Field::Placement(p) => self.placement = p,
            Field::Exec(b) => self.make_executable = b,
            Field::Desktop(b) => self.desktop = b,
            Field::Menu(b) => self.menu = b,
            Field::Terminal(b) => self.terminal = b,
            Field::Category(i) => {
                self.categories = match i.checked_sub(1).and_then(|i| CATEGORIES.get(i)) {
                    Some(c) => vec![(*c).to_owned()],
                    None => Vec::new(),
                };
            }
            Field::ClearWorkdir => self.workdir = None,
            Field::ClearIcon => {
                self.icon = None;
                self.icon_warning = false;
            }
            Field::Probed(file, icon, needs_exec, icon_warning) => {
                if file == self.file && icon == self.icon {
                    self.needs_exec = needs_exec;
                    self.icon_warning = icon_warning;
                }
            }
        }
    }

    /// The form for a file dragged onto the window.
    pub fn dropped(k: Kind) -> Option<Self> {
        let (ty, path) = match k {
            Kind::AppImage(p) => (Type::AppImage, p),
            Kind::Executable(p) => (Type::Program, p),
            Kind::Open(p) => (Type::Open, p),
            Kind::Url(_) => return None,
        };
        let mut d = Self::new(ty);
        d.set_path(PickTarget::File, path);
        Some(d)
    }

    /// File and Folder set the target and refresh an untouched name suggestion.
    pub fn set_path(&mut self, t: PickTarget, p: PathBuf) {
        match t {
            PickTarget::File | PickTarget::Folder => {
                let untouched = self.name.is_empty()
                    || self.file.as_deref().map(|f| name_from(f, self.ty))
                        == Some(self.name.clone());
                if untouched {
                    self.name = name_from(&p, self.ty);
                }
                self.file = Some(p);
                self.needs_exec = false;
                self.make_executable = self.ty == Type::AppImage;
            }
            PickTarget::NewVersion => {
                let Some(old) = self.file.clone().filter(|_| self.edit.is_some()) else {
                    return;
                };
                if self.name == name_from(&old, self.ty) {
                    self.name = name_from(&p, self.ty);
                }
                let r = self.replace.get_or_insert(Replace {
                    old,
                    quick: false,
                    probe: None,
                    asking: false,
                    choice: None,
                    running: false,
                });
                if p == r.old {
                    self.replace = None;
                    self.file = Some(p);
                    self.make_executable = false;
                    return;
                }
                r.probe = None;
                self.file = Some(p);
                self.needs_exec = false;
                self.make_executable = true;
            }
            PickTarget::Workdir => self.workdir = Some(p),
            // shortcut: a non-UTF-8 icon path is ignored; a .desktop value must be UTF-8 anyway
            PickTarget::Icon => {
                self.icon = p.to_str().map(str::to_owned);
                self.icon_warning = false;
            }
            PickTarget::AppImageDir | PickTarget::DownloadDir => {}
        }
    }

    /// Result of the background probe for `new`; `false` if another file was picked meanwhile.
    pub fn set_probe(&mut self, new: &Path, probe: ReplaceProbe) -> bool {
        let Some(r) = &mut self.replace else {
            return false;
        };
        if self.file.as_deref() != Some(new) {
            return false;
        }
        self.placement = match probe.placing {
            // there is no choice of the place without the form: tidy up the download folder
            p if r.quick && !p.fixed => Placement::Move,
            p => p.default,
        };
        r.probe = Some(probe);
        true
    }

    /// The question about the old file is due. Not if the new file overwrites it anyway,
    /// which has a question of its own.
    pub fn needs_answer(&self) -> bool {
        let open = self.replace.as_ref().is_some_and(|r| r.choice.is_none());
        open && !self.overwrites_old()
    }

    fn overwrites_old(&self) -> bool {
        let over = self
            .replace
            .as_ref()
            .is_some_and(|r| r.probe.is_some_and(|p| p.over_old));
        over && self.placement != Placement::InPlace
    }

    pub fn is_replacing(&self) -> bool {
        self.replace.as_ref().is_some_and(|r| r.running)
    }

    /// The question offers to delete the old file.
    pub fn can_delete_old(&self) -> bool {
        let deletable = self
            .replace
            .as_ref()
            .is_some_and(|r| r.probe.is_some_and(|p| p.old_deletable));
        deletable && !self.overwrites_old()
    }

    /// The question is shown instead of the form.
    pub fn shows_question(&self) -> bool {
        self.replace.as_ref().is_some_and(|r| r.quick || r.asking)
    }

    /// Back to the form after an error. `kept`: the new file is already in its place, so
    /// the next try starts from there.
    pub fn replace_failed(&mut self, kept: Option<&Path>) {
        let overwrote = self.overwrites_old();
        let Some(r) = &mut self.replace else {
            return;
        };
        (r.quick, r.asking, r.choice, r.running) = (false, false, None, false);
        if let Some(kept) = kept {
            self.file = Some(kept.to_owned());
            self.placement = Placement::InPlace;
            if overwrote {
                self.replace = None; // the old file is gone: a normal save does the rest
            } else if let Some(p) = &mut r.probe {
                p.placing = Placing {
                    fixed: true,
                    default: Placement::InPlace,
                };
                p.over_old = false;
            }
        }
    }

    /// Dropdown index: 0 = none, `None` when the entry has several categories.
    pub fn category_index(&self) -> Option<usize> {
        match self.categories.as_slice() {
            [] => Some(0),
            [c] => CATEGORIES.iter().position(|x| x == c).map(|i| i + 1),
            _ => None,
        }
    }

    pub fn url_invalid(&self) -> bool {
        !self.url.is_empty() && validate_url(&self.url).is_err()
    }

    pub fn entry(&self) -> Option<NewEntry> {
        let name = self.name.trim();
        if name.is_empty() {
            return None;
        }
        let kind = match self.ty {
            Type::AppImage => Kind::AppImage(self.file.clone()?),
            Type::Program => Kind::Executable(self.file.clone()?),
            Type::Open => Kind::Open(self.file.clone()?),
            Type::Url => Kind::Url(validate_url(&self.url).ok()?),
        };
        let program = self.ty == Type::Program;
        Some(NewEntry {
            kind,
            name: name.to_owned(),
            comment: self.comment.clone(),
            icon: self.icon.clone(),
            categories: self.categories.clone(),
            terminal: program && self.terminal,
            workdir: self.workdir.clone().filter(|_| program),
        })
    }

    /// `None` keeps Save disabled.
    pub fn plan(&self) -> Option<Plan> {
        let e = self.entry()?;
        let chmod = self.exec_offered() && self.make_executable;
        if let (Some(ms), Some(r)) = (&self.edit, &self.replace) {
            r.probe?; // the place of the new file is not known yet
            return Some(Plan::Replace {
                row: ms.clone(),
                entry: e,
                old: r.old.clone(),
                new: self.file.clone()?,
                options: ReplaceOptions {
                    placement: self.placement,
                    make_executable: self.make_executable,
                    overwrite_appimage: Overwrite::Never,
                    old_file: r.choice.unwrap_or(OldFile::Keep),
                },
            });
        }
        if let Some(ms) = &self.edit {
            return Some(Plan::Update(ms.clone(), e, chmod));
        }
        let menu = self.menu && self.menu_shown();
        if !self.desktop && !menu {
            return None;
        }
        Some(match e.kind {
            Kind::AppImage(src) => Plan::Import(
                src,
                ImportOptions {
                    placement: self.placement,
                    make_executable: chmod,
                    desktop: self.desktop,
                    menu,
                    name: e.name,
                    icon: e.icon,
                    categories: e.categories,
                    overwrite_appimage: Overwrite::Never,
                },
            ),
            _ => Plan::Create(e, self.desktop, menu, chmod),
        })
    }
}

/// Text in the warning style of the desktop banner.
pub fn warning<'a>(text: String) -> Element<'a, Message> {
    widget::container(widget::text::body(text))
        .class(cosmic::theme::Container::custom(
            widget::warning::warning_container,
        ))
        .padding(cosmic::theme::spacing().space_xs)
        .width(Length::Fill)
        .into()
}

fn path_text(p: Option<&Path>, none: String) -> String {
    p.map_or(none, |p| p.display().to_string())
}

fn pick(label: String, t: PickTarget) -> Element<'static, Message> {
    widget::button::standard(label)
        .on_press(Message::PickFile(t))
        .into()
}

fn check(label: String, on: bool, f: fn(bool) -> Field) -> Element<'static, Message> {
    widget::checkbox(on)
        .label(label)
        .on_toggle(move |b| Message::Form(f(b)))
        .into()
}

/// The form dialog. `types` and `categories` are the dropdown labels (categories with "none" first).
pub fn view<'a>(
    d: &'a Draft,
    types: &'a [String],
    categories: &'a [String],
    busy: bool,
) -> Element<'a, Message> {
    let space = cosmic::theme::spacing();
    let new = d.edit.is_none();
    let mut col = widget::column::with_capacity(16).spacing(space.space_xs);
    if new {
        let i = Type::ALL.iter().position(|t| *t == d.ty);
        col = col
            .push(widget::text::heading(fl!("type")))
            .push(widget::dropdown(types, i, |i| {
                Message::Form(Field::Type(i))
            }));
    }
    col = match d.ty {
        Type::Url => col.push(
            widget::text_input(fl!("url-placeholder"), &d.url)
                .label(fl!("url"))
                .on_input(|u| Message::Form(Field::Url(u)))
                .helper_text(if d.url_invalid() {
                    fl!("url-invalid")
                } else {
                    String::new()
                }),
        ),
        ty => {
            let mut buttons = widget::row::with_capacity(2).spacing(space.space_xxs);
            // an AppImage entry only changes its file for a new version
            buttons = buttons.push(if new || ty != Type::AppImage {
                pick(fl!("pick-file"), PickTarget::File)
            } else {
                pick(fl!("pick-new-version"), PickTarget::NewVersion)
            });
            if ty == Type::Open {
                buttons = buttons.push(pick(fl!("pick-folder"), PickTarget::Folder));
            }
            col.push(widget::text::heading(fl!("target")))
                .push_maybe(d.replace.as_ref().map(|r| {
                    widget::text::body(fl!("replace-old", path = r.old.display().to_string()))
                }))
                .push(widget::text::body(path_text(
                    d.file.as_deref(),
                    fl!("no-file"),
                )))
                .push(buttons)
        }
    };
    col = col.push(
        widget::text_input("", &d.name)
            .label(fl!("name"))
            .on_input(|n| Message::Form(Field::Name(n))),
    );
    let icon_buttons = widget::row::with_capacity(2)
        .spacing(space.space_xxs)
        .push(pick(fl!("pick-file"), PickTarget::Icon))
        .push_maybe(d.icon.is_some().then(|| {
            widget::button::standard(fl!("reset")).on_press(Message::Form(Field::ClearIcon))
        }));
    col = col
        .push(widget::text::heading(fl!("icon")))
        .push(widget::text::body(d.icon.clone().unwrap_or_else(|| {
            if d.ty == Type::AppImage {
                fl!("icon-auto")
            } else {
                fl!("icon-default")
            }
        })))
        .push_maybe(d.icon_warning.then(|| warning(fl!("icon-warning"))))
        .push(icon_buttons);
    let movable = d
        .replace
        .as_ref()
        .is_some_and(|r| r.probe.is_some_and(|p| !p.placing.fixed));
    if (new && d.ty == Type::AppImage) || movable {
        let radio = |label: String, p: Placement| {
            widget::radio(widget::text::body(label), p, Some(d.placement), |p| {
                Message::Form(Field::Placement(p))
            })
        };
        col = col
            .push(widget::text::heading(fl!("placement")))
            .push(radio(fl!("placement-in-place"), Placement::InPlace))
            .push(radio(fl!("placement-move"), Placement::Move))
            .push(radio(fl!("placement-copy"), Placement::Copy));
    }
    if d.exec_offered() {
        col = col
            .push(check(
                fl!("make-executable"),
                d.make_executable,
                Field::Exec,
            ))
            .push_maybe(
                (d.ty == Type::Program && !d.make_executable)
                    .then(|| warning(fl!("not-executable-warning"))),
            );
    }
    if d.ty == Type::Program {
        let workdir_buttons = widget::row::with_capacity(2)
            .spacing(space.space_xxs)
            .push(pick(fl!("pick-folder"), PickTarget::Workdir))
            .push_maybe(d.workdir.is_some().then(|| {
                widget::button::standard(fl!("reset")).on_press(Message::Form(Field::ClearWorkdir))
            }));
        col = col
            .push(check(fl!("terminal"), d.terminal, Field::Terminal))
            .push(widget::text::heading(fl!("workdir")))
            .push(widget::text::body(path_text(
                d.workdir.as_deref(),
                fl!("workdir-none"),
            )))
            .push(workdir_buttons);
    }
    if new {
        col = col
            .push(check(fl!("check-desktop"), d.desktop, Field::Desktop))
            .push_maybe(
                d.menu_shown()
                    .then(|| check(fl!("check-menu"), d.menu, Field::Menu)),
            );
    }
    if d.menu && d.menu_shown() {
        col = col
            .push(widget::text::heading(fl!("category")))
            .push(widget::dropdown(categories, d.category_index(), |i| {
                Message::Form(Field::Category(i))
            }));
    }
    let save = d.plan().is_some() && !busy;
    let dialog = widget::dialog()
        .title(if new {
            fl!("new-title")
        } else {
            fl!("edit-title")
        })
        // Fill: the scroll area gets only what is left after the button row, so Save/Cancel
        // stay visible; right padding keeps the scrollbar off the inputs
        .control(
            widget::scrollable(col.padding(Padding {
                right: space.space_m.into(),
                ..Padding::ZERO
            }))
            .height(Length::Fill),
        );
    // below the scroll area: it would be out of sight at the end of a long form
    match d.error.clone() {
        Some(e) => dialog.control(warning(e)),
        None => dialog,
    }
    .max_height(720.0)
    .primary_action(
        widget::button::suggested(fl!("save")).on_press_maybe(save.then_some(Message::Submit)),
    )
    .secondary_action(
        widget::button::standard(fl!("cancel"))
            .on_press_maybe((!d.is_replacing()).then_some(Message::CloseDialog)),
    )
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn managed(path: &str, location: Location) -> Managed {
        Managed {
            path: path.into(),
            location,
            name: "x".into(),
            icon: None,
            source: None,
            appimage: false,
            exec_target: None,
        }
    }

    #[test]
    fn name_from_strips_appimage_suffix_only_for_appimages() {
        let p = Path::new("/h/Downloads/Krita-5.2.AppImage");
        assert_eq!(name_from(p, Type::AppImage), "Krita-5.2");
        assert_eq!(
            name_from(Path::new("/h/x/tool.appimage"), Type::AppImage),
            "tool"
        );
        assert_eq!(name_from(p, Type::Open), "Krita-5.2.AppImage");
        assert_eq!(
            name_from(Path::new("/h/bin/backup.sh"), Type::Program),
            "backup.sh"
        );
    }

    #[test]
    fn defaults_per_type() {
        let a = Draft::new(Type::AppImage);
        assert!(a.desktop && a.menu && a.menu_shown());
        assert_eq!(a.placement, Placement::InPlace);
        let p = Draft::new(Type::Program);
        assert!(p.desktop && !p.menu && p.menu_shown());
        for t in [Type::Open, Type::Url] {
            let d = Draft::new(t);
            assert!(d.desktop && !d.menu && !d.menu_shown());
        }
    }

    #[test]
    fn switching_type_reapplies_defaults() {
        let mut d = Draft::new(Type::Program);
        d.update(Field::Menu(true));
        d.update(Field::Desktop(false));
        d.update(Field::Type(0));
        assert_eq!(d.ty, Type::AppImage);
        assert!(d.desktop && d.menu);
        d.update(Field::Type(3));
        assert_eq!(d.ty, Type::Url);
        assert!(d.desktop && !d.menu);
    }

    #[test]
    fn type_is_fixed_when_editing() {
        let e = NewEntry {
            kind: Kind::Url("https://a.example".into()),
            name: "A".into(),
            comment: Some("c".into()),
            icon: None,
            categories: vec!["Office".into()],
            terminal: false,
            workdir: None,
        };
        let mut d = Draft::edit(
            e.clone(),
            vec![managed("/h/Desktop/aliadesk-a.desktop", Location::Desktop)],
        );
        assert_eq!(d.ty, Type::Url);
        assert_eq!(d.url, "https://a.example");
        assert!(d.desktop && !d.menu);
        d.update(Field::Type(0));
        assert_eq!(d.ty, Type::Url);
        assert_eq!(d.entry(), Some(e));
    }

    #[test]
    fn picking_suggests_a_name_until_the_user_types_one() {
        let mut d = Draft::new(Type::AppImage);
        d.set_path(PickTarget::File, "/h/a/One.AppImage".into());
        assert_eq!(d.name, "One");
        d.set_path(PickTarget::File, "/h/a/Two.AppImage".into());
        assert_eq!(d.name, "Two");
        d.update(Field::Name("Mine".into()));
        d.set_path(PickTarget::File, "/h/a/Three.AppImage".into());
        assert_eq!(d.name, "Mine");
        assert_eq!(d.file.as_deref(), Some(Path::new("/h/a/Three.AppImage")));
        d.set_path(PickTarget::Icon, "/h/i.png".into());
        assert_eq!(d.icon.as_deref(), Some("/h/i.png"));
        d.set_path(PickTarget::Workdir, "/h/w".into());
        assert_eq!(d.workdir.as_deref(), Some(Path::new("/h/w")));
    }

    #[test]
    fn stale_probe_results_are_ignored() {
        let mut d = Draft::new(Type::AppImage);
        d.set_path(PickTarget::File, "/h/new.AppImage".into());
        d.update(Field::Probed(
            Some("/h/old.AppImage".into()),
            None,
            true,
            true,
        ));
        assert!(!d.needs_exec && !d.icon_warning);
        d.update(Field::Probed(
            Some("/h/new.AppImage".into()),
            None,
            true,
            true,
        ));
        assert!(d.needs_exec && d.icon_warning);
    }

    #[test]
    fn categories_via_dropdown() {
        let mut d = Draft::new(Type::AppImage);
        assert_eq!(d.category_index(), Some(0));
        d.update(Field::Category(13));
        assert_eq!(d.categories, vec!["Utility".to_owned()]);
        assert_eq!(d.category_index(), Some(13));
        d.update(Field::Category(0));
        assert!(d.categories.is_empty());
        d.categories = vec!["Office".into(), "Utility".into()];
        assert_eq!(d.category_index(), None);
    }

    #[test]
    fn save_needs_name_target_and_an_entry() {
        let mut d = Draft::new(Type::Program);
        assert!(d.plan().is_none(), "no file");
        d.set_path(PickTarget::File, "/h/bin/run.sh".into());
        assert!(d.plan().is_some());
        d.update(Field::Name("  ".into()));
        assert!(d.plan().is_none(), "blank name");
        d.update(Field::Name("Run".into()));
        d.update(Field::Desktop(false));
        assert!(d.plan().is_none(), "neither desktop nor menu");
        d.update(Field::Menu(true));
        assert!(d.plan().is_some());
    }

    #[test]
    fn url_is_validated_live() {
        let mut d = Draft::new(Type::Url);
        d.update(Field::Name("Docs".into()));
        assert!(!d.url_invalid(), "empty field shows no error");
        assert!(d.plan().is_none());
        d.update(Field::Url("ftp://x".into()));
        assert!(d.url_invalid());
        assert!(d.plan().is_none());
        d.update(Field::Url("https://docs.example/x".into()));
        assert!(!d.url_invalid());
        let Some(Plan::Create(e, true, false, false)) = d.plan() else {
            panic!("expected a desktop-only create");
        };
        assert_eq!(e.kind, Kind::Url("https://docs.example/x".into()));
    }

    #[test]
    fn file_and_url_never_get_a_menu_entry() {
        let mut d = Draft::new(Type::Open);
        d.set_path(PickTarget::Folder, "/h/Docs".into());
        d.menu = true; // left over, the checkbox is hidden for this type
        let Some(Plan::Create(e, true, false, false)) = d.plan() else {
            panic!("expected a desktop-only create");
        };
        assert_eq!(e.kind, Kind::Open("/h/Docs".into()));
        assert_eq!(e.name, "Docs");
        d.update(Field::Desktop(false));
        assert!(d.plan().is_none());
    }

    #[test]
    fn program_entry_keeps_terminal_and_workdir() {
        let mut d = Draft::new(Type::Program);
        d.set_path(PickTarget::File, "/h/bin/run.sh".into());
        d.set_path(PickTarget::Workdir, "/h/work".into());
        d.update(Field::Terminal(true));
        let e = d.entry().unwrap();
        assert_eq!(e.kind, Kind::Executable("/h/bin/run.sh".into()));
        assert!(e.terminal);
        assert_eq!(e.workdir.as_deref(), Some(Path::new("/h/work")));
        d.update(Field::ClearWorkdir);
        assert_eq!(d.entry().unwrap().workdir, None);
        // terminal and workdir belong to programs only
        let mut u = Draft::new(Type::Url);
        u.terminal = true;
        u.workdir = Some("/h".into());
        u.update(Field::Url("https://a.example".into()));
        u.update(Field::Name("A".into()));
        let e = u.entry().unwrap();
        assert!(!e.terminal && e.workdir.is_none());
    }

    #[test]
    fn appimage_import_options() {
        let mut d = Draft::new(Type::AppImage);
        d.set_path(PickTarget::File, "/h/Downloads/Tool.AppImage".into());
        d.update(Field::Placement(Placement::Copy));
        d.update(Field::Category(4));
        d.update(Field::Menu(false));
        // not offered (file is executable): never chmod
        let Some(Plan::Import(src, o)) = d.plan() else {
            panic!("expected an import");
        };
        assert_eq!(src, PathBuf::from("/h/Downloads/Tool.AppImage"));
        assert_eq!(o.placement, Placement::Copy);
        assert!(!o.make_executable && o.desktop && !o.menu);
        assert_eq!(o.name, "Tool");
        assert_eq!(o.categories, vec!["Development".to_owned()]);
        assert_eq!(o.overwrite_appimage, Overwrite::Never);
        // offered and checked by default
        let file = d.file.clone();
        d.update(Field::Probed(file, None, true, false));
        let Some(Plan::Import(_, o)) = d.plan() else {
            panic!("expected an import");
        };
        assert!(o.make_executable);
        d.update(Field::Exec(false));
        let Some(Plan::Import(_, o)) = d.plan() else {
            panic!("expected an import");
        };
        assert!(!o.make_executable);
    }

    #[test]
    fn program_without_exec_bit_offers_chmod_unticked() {
        let mut d = Draft::new(Type::Program);
        d.set_path(PickTarget::File, "/h/bin/run.sh".into());
        assert!(!d.exec_offered(), "probe not back yet");
        let file = d.file.clone();
        d.update(Field::Probed(file, None, true, false));
        assert!(d.exec_offered());
        let Some(Plan::Create(_, true, false, false)) = d.plan() else {
            panic!("expected a create without chmod: unticked by default");
        };
        d.update(Field::Exec(true));
        let Some(Plan::Create(e, true, false, true)) = d.plan() else {
            panic!("expected a create with chmod");
        };
        assert_eq!(e.kind, Kind::Executable("/h/bin/run.sh".into()));
        // a new pick drops the tick given for the old file
        d.set_path(PickTarget::File, "/h/bin/other.sh".into());
        assert!(!d.make_executable && !d.exec_offered());
        let file = d.file.clone();
        d.update(Field::Probed(file, None, true, false));
        assert!(!d.make_executable && d.exec_offered());
        // ticked, but the file is already executable: no chmod
        d.update(Field::Exec(true));
        let file = d.file.clone();
        d.update(Field::Probed(file, None, false, false));
        let Some(Plan::Create(_, _, _, false)) = d.plan() else {
            panic!("expected a create without chmod");
        };
    }

    #[test]
    fn chmod_is_offered_only_for_new_programs_and_appimages() {
        for (ty, offered) in [
            (Type::AppImage, true),
            (Type::Program, true),
            (Type::Open, false),
            (Type::Url, false),
        ] {
            let mut d = Draft::new(ty);
            d.needs_exec = true;
            assert_eq!(d.exec_offered(), offered, "{ty:?}");
            // an edited program can get a new file; an edited AppImage keeps its file
            d.edit = Some(vec![managed("/h/Desktop/a.desktop", Location::Desktop)]);
            assert_eq!(d.exec_offered(), ty == Type::Program, "{ty:?} when editing");
        }
        // AppImages keep their ticked default
        assert!(Draft::new(Type::AppImage).make_executable);
        assert!(!Draft::new(Type::Program).make_executable);
    }

    #[test]
    fn editing_a_program_onto_a_non_executable_file_can_chmod_it() {
        let e = NewEntry {
            kind: Kind::Executable("/h/bin/old.sh".into()),
            name: "Run".into(),
            comment: None,
            icon: None,
            categories: vec![],
            terminal: false,
            workdir: None,
        };
        let ms = vec![managed(
            "/h/Desktop/aliadesk-run.desktop",
            Location::Desktop,
        )];
        let mut d = Draft::edit(e, ms);
        d.set_path(PickTarget::File, "/h/bin/new.sh".into());
        let file = d.file.clone();
        d.update(Field::Probed(file, None, true, false));
        assert!(d.exec_offered() && !d.make_executable);
        let Some(Plan::Update(_, _, false)) = d.plan() else {
            panic!("expected an update without chmod");
        };
        d.update(Field::Exec(true));
        let Some(Plan::Update(_, e, true)) = d.plan() else {
            panic!("expected an update with chmod");
        };
        assert_eq!(e.kind, Kind::Executable("/h/bin/new.sh".into()));
    }

    #[test]
    fn edit_updates_every_carried_file() {
        let ms = vec![
            managed(
                "/h/.local/share/applications/aliadesk-t.desktop",
                Location::Menu,
            ),
            managed("/h/Desktop/aliadesk-t.desktop", Location::Desktop),
        ];
        let e = NewEntry {
            kind: Kind::AppImage("/h/Applications/T.AppImage".into()),
            name: "T".into(),
            comment: None,
            icon: Some("/h/t.png".into()),
            categories: vec![],
            terminal: false,
            workdir: None,
        };
        let mut d = Draft::edit(e, ms.clone());
        assert!(d.desktop && d.menu);
        d.update(Field::Name("T2".into()));
        d.update(Field::ClearIcon);
        let Some(Plan::Update(got, e, false)) = d.plan() else {
            panic!("expected an update without chmod");
        };
        assert_eq!(got, ms);
        assert_eq!(e.name, "T2");
        assert_eq!(e.icon, None);
        assert_eq!(e.kind, Kind::AppImage("/h/Applications/T.AppImage".into()));
    }

    const OLD: &str = "/h/Applications/T-1.2.AppImage";
    const NEW: &str = "/h/Downloads/T-1.3.AppImage";

    /// The edit form of an AppImage named after its file, with the new version picked.
    fn replacing(name: &str) -> Draft {
        let e = NewEntry {
            kind: Kind::AppImage(OLD.into()),
            name: name.into(),
            comment: None,
            icon: None,
            categories: vec!["Game".into()],
            terminal: false,
            workdir: None,
        };
        let mut d = Draft::edit(e, vec![managed("/h/Desktop/t.desktop", Location::Desktop)]);
        d.set_path(PickTarget::NewVersion, NEW.into());
        d
    }

    fn probed(fixed: bool, default: Placement, over_old: bool) -> ReplaceProbe {
        ReplaceProbe {
            placing: Placing { fixed, default },
            old_deletable: true,
            old_stays: false,
            over_old,
        }
    }

    #[test]
    fn new_version_keeps_a_typed_name_and_updates_a_suggested_one() {
        assert_eq!(replacing("My tool").name, "My tool");
        let mut d = replacing("T-1.2");
        assert_eq!(d.name, "T-1.3");
        // picking once more still replaces the first file
        d.set_path(PickTarget::NewVersion, "/h/Downloads/T-1.4.AppImage".into());
        assert_eq!(d.name, "T-1.4");
        assert_eq!(d.replace.unwrap().old, Path::new(OLD));
    }

    #[test]
    fn new_version_plan_replaces_instead_of_updating() {
        let mut d = replacing("T");
        assert!(d.plan().is_none(), "the place is not known yet");
        let probe = probed(false, Placement::Move, false);
        assert!(!d.set_probe(Path::new("/h/other"), probe), "stale");
        assert!(d.set_probe(Path::new(NEW), probe));
        assert!(d.needs_answer());
        let Some(Plan::Replace {
            entry,
            old,
            new,
            options,
            ..
        }) = d.plan()
        else {
            panic!("expected a replacement");
        };
        assert_eq!((old, new), (OLD.into(), NEW.into()));
        assert_eq!(entry.categories, ["Game"]);
        assert_eq!(options.placement, Placement::Move);
        assert_eq!(options.old_file, OldFile::Keep, "never deletes unasked");
        d.replace.as_mut().unwrap().choice = Some(OldFile::Delete);
        assert!(!d.needs_answer());
        let Some(Plan::Replace { options, .. }) = d.plan() else {
            panic!("expected a replacement");
        };
        assert_eq!(options.old_file, OldFile::Delete);
    }

    /// The new file would take the place of the old one: the overwrite question covers it.
    #[test]
    fn no_question_about_the_old_file_if_it_is_overwritten() {
        let mut d = replacing("T");
        d.set_probe(Path::new(NEW), probed(false, Placement::Move, true));
        assert!(!d.needs_answer() && !d.can_delete_old());
        d.update(Field::Placement(Placement::InPlace));
        assert!(d.needs_answer() && d.can_delete_old());
    }

    #[test]
    fn from_the_list_a_download_is_moved_into_the_folder() {
        let mut d = replacing("T");
        d.replace.as_mut().unwrap().quick = true;
        d.set_probe(Path::new(NEW), probed(false, Placement::InPlace, false));
        assert_eq!(d.placement, Placement::Move);
        d.set_probe(Path::new(NEW), probed(true, Placement::InPlace, false));
        assert_eq!(d.placement, Placement::InPlace);
    }

    #[test]
    fn after_an_unfinished_replace_the_form_points_to_the_kept_file() {
        let mut d = replacing("T");
        let r = d.replace.as_mut().unwrap();
        (r.quick, r.choice) = (true, Some(OldFile::Delete));
        d.set_probe(Path::new(NEW), probed(false, Placement::Move, false));
        let kept = Path::new("/h/Applications/T-1.3.AppImage");
        d.replace_failed(Some(kept));
        assert!(!d.shows_question() && d.needs_answer());
        let Some(Plan::Replace {
            old, new, options, ..
        }) = d.plan()
        else {
            panic!("expected a replacement");
        };
        assert_eq!((old, new.as_path()), (OLD.into(), kept));
        assert_eq!(options.placement, Placement::InPlace);
        assert_eq!(options.old_file, OldFile::Keep);
    }

    #[test]
    fn a_dropped_file_only_fills_in_the_form() {
        let of = |k: Kind| Draft::dropped(k).unwrap();
        let d = of(Kind::AppImage("/h/Krita-5.2.AppImage".into()));
        assert_eq!((d.ty, d.name.as_str()), (Type::AppImage, "Krita-5.2"));
        assert!(
            matches!(d.plan(), Some(Plan::Import(p, _)) if p == Path::new("/h/Krita-5.2.AppImage"))
        );
        assert_eq!(of(Kind::Executable("/h/run.sh".into())).ty, Type::Program);
        let d = of(Kind::Open("/h/Docs".into()));
        assert_eq!((d.ty, d.name.as_str()), (Type::Open, "Docs"));
        assert!(Draft::dropped(Kind::Url("https://example.org".into())).is_none());
    }

    #[test]
    fn picking_the_old_file_again_takes_the_new_version_back() {
        let mut d = replacing("T-1.2");
        d.set_path(PickTarget::NewVersion, OLD.into());
        assert_eq!(d.name, "T-1.2");
        assert!(matches!(d.plan(), Some(Plan::Update(..))));
    }

    /// The new file already took the place of the old one: only the launchers are left.
    #[test]
    fn after_an_unfinished_overwrite_the_form_saves_normally() {
        let mut d = replacing("T");
        d.set_probe(Path::new(NEW), probed(false, Placement::Move, true));
        d.replace_failed(Some(Path::new(OLD)));
        let Some(Plan::Update(_, e, _)) = d.plan() else {
            panic!("expected a normal update");
        };
        assert_eq!(e.kind, Kind::AppImage(OLD.into()));
    }

    #[test]
    fn every_dialog_view_builds() {
        let labels: Vec<String> = (0..14).map(|i| i.to_string()).collect();
        for ty in Type::ALL {
            let mut d = Draft::new(ty);
            d.needs_exec = true;
            d.icon_warning = true;
            d.error = Some("e".into());
            d.url = "x".into();
            let _ = view(&d, &labels[..4], &labels, false);
            d.edit = Some(vec![managed("/h/Desktop/a.desktop", Location::Desktop)]);
            let _ = view(&d, &labels[..4], &labels, true);
        }
        let mut d = replacing("T");
        for deletable in [false, true] {
            let mut probe = probed(false, Placement::Move, false);
            probe.old_deletable = deletable;
            probe.old_stays = !deletable;
            let _ = super::super::update_dialog::view(&d, false);
            d.set_probe(Path::new(NEW), probe);
            let _ = super::super::update_dialog::view(&d, false);
            d.replace.as_mut().unwrap().quick = true;
            let _ = super::super::update_dialog::view(&d, false);
            d.replace.as_mut().unwrap().running = true;
            let _ = super::super::update_dialog::view(&d, true);
            let _ = view(&d, &labels[..4], &labels, false);
        }
        let row = super::super::list::Row {
            handle: Default::default(),
            app: crate::core::entry::AppEntry {
                id: "a".into(),
                name: "A".into(),
                comment: None,
                icon: None,
                format: crate::core::entry::Format::AppImage,
                hidden: false,
                path: "/h/a.desktop".into(),
            },
            icon: "x".into(),
            own: true,
            menu: Some(managed("/h/m.desktop", Location::Menu)),
            update: None,
            problem: Some(super::super::list::Problem::NotInstalled),
            desktop: None,
        };
        use super::super::manage_dialog::{Manage, view as manage};
        let _ = manage(&Manage::Remove(Box::new(row.clone())), false);
        let _ = manage(
            &Manage::AppImage(Box::new(row), "/h/a.AppImage".into()),
            false,
        );
        let _ = manage(&Manage::Everything("/h/a.AppImage".into()), true);
        let mut cfg = super::super::config::Config::default();
        let found = vec![PathBuf::from("/h/Applications/x.AppImage")];
        let dl = Some(Path::new("/h/Downloads"));
        let _ = super::super::settings::view(&cfg, false, Some(&found), Some("e"), dl, true);
        let _ = super::super::settings::view(&cfg, false, Some(&[]), None, None, false);
        cfg.appimage_dir = Some("/".into());
        cfg.download_dir = Some("/d".into());
        let _ = super::super::settings::view(&cfg, true, None, None, dl, false);
        cfg.skip_update_search = true;
        let _ = super::super::settings::view(&cfg, false, None, None, dl, false);
    }

    #[test]
    fn overwrite_confirmation_is_bound_to_its_path() {
        let a = Path::new("/h/Applications/A.AppImage");
        let b = Path::new("/h/Other/A.AppImage");
        assert_eq!(overwrite_for(Some(a), Some(a)), Overwrite::Confirmed);
        assert_eq!(
            overwrite_for(Some(a), Some(b)),
            Overwrite::Never,
            "folder changed"
        );
        assert_eq!(
            overwrite_for(Some(a), None),
            Overwrite::Never,
            "now in place"
        );
        assert_eq!(
            overwrite_for(None, Some(a)),
            Overwrite::Never,
            "nothing confirmed"
        );
    }
}
