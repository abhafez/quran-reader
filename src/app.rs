//! The picker window and everything that ties playback, timings and the reading window together.

use crate::{
    align::Mark,
    display::{Display, Page},
    hotkeys::{Action, Hotkeys},
    library::{self, Reciter},
    player::Player,
    settings::Settings,
    text::{NAMES, Riwaya, Surah, same_aya},
    timings::{Event, From, Target, Update, Worker},
};
use gtk4::{gdk, gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
    time::Duration,
};

const APP_ID: &str = "io.github.abhafez.QuranReader";
/// Start playing once this much is timed beyond the starting point.
const HEAD_START_MS: u32 = 5_000;
/// Begin a little before a word so its first sound is not cut.
const LEAD_IN_MS: u32 = 150;
/// An aya this many words beyond what is timed is worth waiting for rather than starting over.
const SOON_WORDS: usize = 150;

struct Widgets {
    window: gtk4::ApplicationWindow,
    sheikhs: gtk4::ListBox,
    surahs: gtk4::ListBox,
    surahs_scroll: gtk4::ScrolledWindow,
    search: gtk4::SearchEntry,
    ayat: gtk4::ListBox,
    ayat_scroll: gtk4::ScrolledWindow,
    aya_number: gtk4::SearchEntry,
    folder: gtk4::Button,
    play: gtk4::Button,
    now: gtk4::Label,
    status: gtk4::Label,
    screens: gtk4::DropDown,
}

/// The surah being read.
struct Reading {
    target: Target,
    surah: Rc<Surah>,
    marks: Vec<Mark>,
    covered: u32,
    start: u32,
    /// An aya to begin from as soon as its time is known.
    cue: Option<usize>,
    /// The aya this was opened at, in case it turns out to be somewhere else.
    asked: Option<usize>,
    job: u64,
    next_prepared: bool,
}

struct App {
    app: gtk4::Application,
    ui: Widgets,
    display: Display,
    player: RefCell<Player>,
    worker: Worker,
    reciters: RefCell<Vec<Reciter>>,
    /// Riwaya and surah that the list of ayas shows.
    listed: Cell<Option<(Riwaya, usize)>>,
    /// The lists should show the aya and the surah being read.
    scroll_due: Cell<bool>,
    reading: RefCell<Option<Reading>>,
    settings: RefCell<Settings>,
    hotkeys: RefCell<Option<Hotkeys>>,
    /// The user wants sound; it may still be waiting for the first timings.
    wants_play: Cell<bool>,
    playing: Cell<bool>,
    shown: Cell<Option<(usize, Option<usize>, bool)>>,
    inhibit: Cell<u32>,
}

pub fn run() -> glib::ExitCode {
    let app = gtk4::Application::builder().application_id(APP_ID).build();
    let running: Rc<RefCell<Option<Rc<App>>>> = Rc::default();
    app.connect_startup(|_| load_style());
    app.connect_activate(glib::clone!(
        #[strong]
        running,
        move |app| {
            if let Some(app) = &*running.borrow() {
                app.ui.window.present();
                return;
            }
            match App::start(app) {
                Ok(started) => {
                    running.replace(Some(started));
                }
                Err(e) => show_error(app, &format!("{e:#}")),
            }
        }
    ));
    app.connect_shutdown(move |_| {
        if let Some(app) = running.take() {
            app.remember();
            app.hotkeys.take();
        }
    });
    app.run_with_args::<&str>(&[])
}

fn show_error(app: &gtk4::Application, message: &str) {
    let label = gtk4::Label::builder()
        .label(message)
        .wrap(true)
        .margin_top(40)
        .margin_bottom(40)
        .margin_start(40)
        .margin_end(40)
        .build();
    gtk4::ApplicationWindow::builder().application(app).title("Quran Reader").child(&label).build().present();
}

fn load_style() {
    let css = gtk4::CssProvider::new();
    css.load_from_string(include_str!("style.css"));
    let display = gdk::Display::default().expect("a display");
    gtk4::style_context_add_provider_for_display(&display, &css, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
}

/// Make the mushaf fonts available to this process without installing them.
fn load_fonts(widget: &impl IsA<gtk4::Widget>) -> anyhow::Result<()> {
    let dir = crate::data_home().join("fonts");
    std::fs::create_dir_all(&dir)?;
    let map = widget.pango_context().font_map().ok_or_else(|| anyhow::anyhow!("no font map"))?;
    let fonts: [(&str, &[u8]); 3] = [
        ("hafs.ttf", include_bytes!("../assets/hafs.ttf")),
        ("warsh.ttf", include_bytes!("../assets/warsh.ttf")),
        ("soosi.ttf", include_bytes!("../assets/soosi.ttf")),
    ];
    for (name, bytes) in fonts {
        let path = dir.join(name);
        if std::fs::metadata(&path).map_or(0, |m| m.len()) != bytes.len() as u64 {
            std::fs::write(&path, bytes)?;
        }
        map.add_font_file(&path)?;
    }
    Ok(())
}

fn monitors() -> Vec<gdk::Monitor> {
    let list = gdk::Display::default().expect("a display").monitors();
    list.iter::<gdk::Monitor>().filter_map(Result::ok).collect()
}

fn connector(monitor: &gdk::Monitor) -> String {
    monitor.connector().map(Into::into).unwrap_or_default()
}

fn clock(ms: u32) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn row(title: &str, detail: &str) -> gtk4::ListBoxRow {
    let line = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    let title = gtk4::Label::builder()
        .label(title)
        .hexpand(true)
        .xalign(0.0)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .build();
    let detail = gtk4::Label::builder().label(detail).css_classes(["dim"]).build();
    line.append(&title);
    line.append(&detail);
    gtk4::ListBoxRow::builder().child(&line).build()
}

fn aya_row(text: &str, number: &str, riwaya: Riwaya) -> gtk4::ListBoxRow {
    let line = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    let attributes = gtk4::pango::AttrList::new();
    attributes.insert(gtk4::pango::AttrString::new_family(riwaya.font()));
    attributes.insert(gtk4::pango::AttrFloat::new_scale(1.5));
    let text = gtk4::Label::builder()
        .label(text)
        .attributes(&attributes)
        .hexpand(true)
        .xalign(1.0)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .build();
    let number = gtk4::Label::builder().label(number).css_classes(["dim"]).width_chars(3).build();
    line.append(&text);
    line.append(&number);
    gtk4::ListBoxRow::builder().child(&line).build()
}

/// Scroll a list to its selected row, unless the pointer is on the list. False while the row has
/// no place yet.
fn reveal(list: &gtk4::ListBox, scroll: &gtk4::ScrolledWindow) -> bool {
    let Some(row) = list.selected_row() else { return true };
    if scroll.state_flags().contains(gtk4::StateFlags::PRELIGHT) {
        return true;
    }
    let Some(place) = row.compute_bounds(list).filter(|b| b.height() > 0.0) else { return false };
    let (top, height, view) = (f64::from(place.y()), f64::from(place.height()), scroll.vadjustment());
    if top < view.value() || top + height > view.value() + view.page_size() {
        view.set_value(top - (view.page_size() - height) / 2.0);
    }
    true
}

impl Widgets {
    fn build(app: &gtk4::Application) -> Self {
        let sheikhs = gtk4::ListBox::builder().css_classes(["list"]).build();
        let surahs = gtk4::ListBox::builder().css_classes(["list"]).build();
        for (i, name) in NAMES.iter().enumerate() {
            surahs.append(&row(name, &(i + 1).to_string()));
        }
        let search = gtk4::SearchEntry::builder().placeholder_text("Surah name or number").build();

        let scroll =
            |child: &gtk4::ListBox| gtk4::ScrolledWindow::builder().child(child).vexpand(true).hexpand(true).build();
        let column = |heading: &str| {
            let b = gtk4::Box::builder().orientation(gtk4::Orientation::Vertical).spacing(8).hexpand(true).build();
            b.append(&gtk4::Label::builder().label(heading).xalign(0.0).css_classes(["heading"]).build());
            b
        };
        let folder = gtk4::Button::builder()
            .label("Choose folder…")
            .tooltip_text("Folder with one sub-folder of recordings per sheikh")
            .build();
        let left = column("Sheikh");
        left.append(&folder);
        left.append(&scroll(&sheikhs));
        let right = column("Surah");
        right.append(&search);
        let surahs_scroll = scroll(&surahs);
        right.append(&surahs_scroll);
        let ayat = gtk4::ListBox::builder().css_classes(["list"]).build();
        let ayat_scroll = scroll(&ayat);
        let aya_number = gtk4::SearchEntry::builder().placeholder_text("Aya number").build();
        let last = column("Aya");
        last.append(&aya_number);
        last.append(&ayat_scroll);
        let columns = gtk4::Box::builder().spacing(20).homogeneous(true).vexpand(true).build();
        columns.append(&left);
        columns.append(&right);
        columns.append(&last);

        let play = gtk4::Button::builder().label("Play").css_classes(["play"]).sensitive(false).build();
        let now = gtk4::Label::builder()
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .label("Choose a sheikh and a surah")
            .build();
        let names: Vec<String> =
            monitors().iter().map(|m| format!("{} ({})", m.model().unwrap_or_default(), connector(m))).collect();
        let screens = gtk4::DropDown::from_strings(&names.iter().map(String::as_str).collect::<Vec<_>>());
        screens.set_tooltip_text(Some("Screen that shows the ayas"));
        let bar = gtk4::Box::builder().spacing(14).build();
        bar.append(&play);
        bar.append(&now);
        bar.append(&gtk4::Label::builder().label("Show on").css_classes(["dim"]).build());
        bar.append(&screens);

        let status = gtk4::Label::builder().xalign(0.0).wrap(true).css_classes(["dim"]).build();
        let root =
            gtk4::Box::builder().orientation(gtk4::Orientation::Vertical).spacing(14).css_classes(["root"]).build();
        root.append(&columns);
        root.append(&bar);
        root.append(&status);
        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title("Quran Reader")
            .default_width(1120)
            .default_height(680)
            .child(&root)
            .build();
        Self {
            window,
            sheikhs,
            surahs,
            surahs_scroll,
            search,
            ayat,
            ayat_scroll,
            aya_number,
            folder,
            play,
            now,
            status,
            screens,
        }
    }
}

impl App {
    fn start(app: &gtk4::Application) -> anyhow::Result<Rc<Self>> {
        let settings = Settings::load();
        let (updates, inbox) = async_channel::unbounded();
        let this = Rc::new(Self {
            app: app.clone(),
            ui: Widgets::build(app),
            display: Display::new(),
            player: RefCell::new(Player::new()?),
            worker: Worker::start(updates),
            reciters: RefCell::default(),
            listed: Cell::default(),
            scroll_due: Cell::default(),
            reading: RefCell::default(),
            settings: RefCell::new(settings),
            hotkeys: RefCell::default(),
            wants_play: Cell::default(),
            playing: Cell::default(),
            shown: Cell::default(),
            inhibit: Cell::default(),
        });
        load_fonts(&this.display.window)?;
        this.connect();
        this.ui.window.present();
        this.register_hotkeys();
        let library = this.settings.borrow().library.clone();
        match this.load_library(&library) {
            Ok(()) => this.restore(),
            Err(_) => this.ui.now.set_label("Choose the folder that holds your recordings"),
        }
        glib::spawn_future_local(glib::clone!(
            #[weak]
            this,
            async move {
                while let Ok(update) = inbox.recv().await {
                    this.timed(update);
                }
            }
        ));
        glib::timeout_add_local(
            Duration::from_millis(25),
            glib::clone!(
                #[weak]
                this,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    this.tick();
                    glib::ControlFlow::Continue
                }
            ),
        );
        Ok(this)
    }

    fn connect(self: &Rc<Self>) {
        let this = self;
        self.ui.surahs.set_filter_func(glib::clone!(
            #[weak(rename_to = search)]
            self.ui.search,
            #[upgrade_or]
            true,
            move |row| {
                let query = search.text();
                let i = row.index() as usize;
                let query = query.trim();
                NAMES[i].contains(query) || (i + 1).to_string() == query
            }
        ));
        self.ui.search.connect_search_changed(glib::clone!(
            #[weak]
            this,
            move |_| this.ui.surahs.invalidate_filter()
        ));
        self.ui.search.connect_activate(glib::clone!(
            #[weak]
            this,
            move |_| {
                let first = (0..114).filter_map(|i| this.ui.surahs.row_at_index(i)).find(|r| r.is_child_visible());
                if let Some(row) = first {
                    this.ui.surahs.select_row(Some(&row));
                    this.open_selected();
                }
            }
        ));
        self.ui.sheikhs.connect_row_selected(glib::clone!(
            #[weak]
            this,
            move |_, row| {
                let reciters = this.reciters.borrow();
                let Some(reciter) = row.and_then(|r| reciters.get(r.index() as usize)) else { return };
                for (i, file) in reciter.files.iter().enumerate() {
                    if let Some(row) = this.ui.surahs.row_at_index(i as i32) {
                        row.set_sensitive(file.is_some());
                    }
                }
                drop(reciters);
                this.list_ayat();
            }
        ));
        self.ui.sheikhs.connect_row_activated(glib::clone!(
            #[weak]
            this,
            move |_, row| this.switch_sheikh(row.index() as usize)
        ));
        self.ui.surahs.connect_row_selected(glib::clone!(
            #[weak]
            this,
            move |_, _| this.list_ayat()
        ));
        self.ui.ayat.connect_row_activated(glib::clone!(
            #[weak]
            this,
            move |_, row| this.open_aya(row.index() as usize)
        ));
        self.ui.aya_number.connect_activate(glib::clone!(
            #[weak]
            this,
            move |entry| {
                let Some(target) = this.selected() else { return };
                // Arabic digits are as likely here as Latin ones.
                let number: String = entry
                    .text()
                    .chars()
                    .filter_map(|c| c.to_digit(10).or_else(|| ('٠'..='٩').position(|d| d == c).map(|d| d as u32)))
                    .map(|d| d.to_string())
                    .collect();
                let surah = Surah::load(target.reciter.riwaya, target.surah);
                match surah.ayat.iter().position(|a| a.number > 0 && a.number.to_string() == number) {
                    Some(aya) => {
                        entry.set_text("");
                        this.open_aya(aya);
                    }
                    None => {
                        let last = surah.ayat.last().map_or(0, |a| a.number);
                        this.ui.status.set_label(&format!("This surah has ayas 1 to {last}"));
                    }
                }
            }
        ));
        self.ui.folder.connect_clicked(glib::clone!(
            #[weak]
            this,
            move |_| this.choose_folder()
        ));
        self.ui.surahs.connect_row_activated(glib::clone!(
            #[weak]
            this,
            move |_, _| this.open_selected()
        ));
        self.ui.play.connect_clicked(glib::clone!(
            #[weak]
            this,
            move |_| this.act(Action::Toggle)
        ));
        self.ui.screens.connect_selected_notify(glib::clone!(
            #[weak]
            this,
            move |list| {
                if let Some(m) = monitors().get(list.selected() as usize) {
                    this.settings.borrow_mut().screen = connector(m);
                    if this.display.window.is_visible() {
                        this.show_display();
                    }
                }
            }
        ));
        self.ui.window.connect_close_request(glib::clone!(
            #[weak]
            this,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                this.app.quit();
                glib::Propagation::Proceed
            }
        ));
    }

    fn register_hotkeys(self: &Rc<Self>) {
        let this = self;
        let result = Hotkeys::register(glib::clone!(
            #[weak]
            this,
            move |action| this.act(action)
        ));
        let keys = "Meta+Ctrl+Space pauses and resumes. Meta+Alt+N moves to the next aya, Meta+Alt+B goes back one.";
        match result {
            Ok(ref h) if h.missing.is_empty() => self.ui.status.set_label(keys),
            Ok(ref h) => self.ui.status.set_label(&format!(
                "Already used by another app: {}. Choose other keys in System Settings, Shortcuts, Quran Reader.",
                h.missing.join(", ")
            )),
            Err(ref e) => self.ui.status.set_label(&format!("Global hotkeys are off: {e:#}")),
        }
        self.hotkeys.replace(result.ok());
    }

    /// Select what was open last time, ready to resume.
    fn restore(self: &Rc<Self>) {
        let s = self.settings.borrow().clone();
        let reciters = self.reciters.borrow().clone();
        let Some(i) = reciters.iter().position(|r| r.id == s.reciter) else { return };
        self.ui.sheikhs.select_row(self.ui.sheikhs.row_at_index(i as i32).as_ref());
        if (1..=114).contains(&s.surah) && reciters[i].files[s.surah - 1].is_some() {
            self.ui.surahs.select_row(self.ui.surahs.row_at_index(s.surah as i32 - 1).as_ref());
            self.open(Target { reciter: reciters[i].clone(), surah: s.surah }, From::Ms(s.position), false);
        }
    }

    fn load_library(&self, folder: &Path) -> anyhow::Result<()> {
        let reciters = library::scan(folder)?;
        anyhow::ensure!(
            !reciters.is_empty(),
            "No recordings found in {}. It should hold one folder per sheikh, with files such as 018.mp3.",
            folder.display()
        );
        self.ui.sheikhs.remove_all();
        self.reciters.replace(reciters);
        for r in &*self.reciters.borrow() {
            self.ui.sheikhs.append(&row(&r.name, r.riwaya.name()));
        }
        Ok(())
    }

    fn choose_folder(self: &Rc<Self>) {
        let current = self.settings.borrow().library.clone();
        let dialog = gtk4::FileDialog::builder().title("Choose the folder that holds the sheikhs").build();
        if current.is_dir() {
            dialog.set_initial_folder(Some(&gio::File::for_path(current)));
        }
        let this = self;
        dialog.select_folder(
            Some(&self.ui.window),
            gio::Cancellable::NONE,
            glib::clone!(
                #[weak]
                this,
                move |chosen| {
                    // An error here means the dialog was closed.
                    if let Some(folder) = chosen.ok().and_then(|f| f.path()) {
                        this.use_folder(&folder);
                    }
                }
            ),
        );
    }

    /// What is playing goes on until something from the new folder is opened.
    fn use_folder(&self, folder: &Path) {
        match self.load_library(folder) {
            Ok(()) => {
                let mut settings = self.settings.borrow_mut();
                settings.library = folder.to_owned();
                settings.save();
                self.ui.status.set_label(&format!("Reading from {}", folder.display()));
                if self.reading.borrow().is_none() {
                    self.ui.now.set_label("Choose a sheikh and a surah");
                }
            }
            Err(e) => self.ui.status.set_label(&format!("{e:#}")),
        }
    }

    /// The recording chosen in the lists.
    fn selected(&self) -> Option<Target> {
        let (sheikh, surah) = (self.ui.sheikhs.selected_row()?, self.ui.surahs.selected_row()?);
        let reciter = self.reciters.borrow().get(sheikh.index() as usize)?.clone();
        Some(Target { reciter, surah: surah.index() as usize + 1 })
    }

    fn open_selected(&self) {
        match self.selected() {
            Some(target) => self.open(target, From::Beginning, true),
            None => self.ui.now.set_label("Choose a sheikh first"),
        }
    }

    /// Show the ayas of the selected surah, numbered as the selected sheikh's riwaya does.
    fn list_ayat(&self) {
        let Some(target) = self.selected() else { return };
        let wanted = Some((target.reciter.riwaya, target.surah));
        if self.listed.replace(wanted) == wanted {
            return;
        }
        self.ui.ayat.remove_all();
        for aya in &Surah::load(target.reciter.riwaya, target.surah).ayat {
            let text = aya.words.iter().take(12).map(String::as_str).collect::<Vec<_>>().join(" ");
            let number = if aya.number > 0 { aya.number.to_string() } else { String::new() };
            self.ui.ayat.append(&aya_row(&text, &number, target.reciter.riwaya));
        }
        self.ui.ayat_scroll.vadjustment().set_value(0.0);
    }

    /// Recite the selected surah from an aya.
    fn open_aya(&self, aya: usize) {
        let Some(target) = self.selected() else { return };
        let current = self.reading.borrow().as_ref().is_some_and(|r| r.target.same(&target));
        if current {
            self.wants_play.set(true);
            self.show_display();
            self.go_to(aya);
        } else {
            self.open(target, From::Aya(aya), true);
        }
    }

    /// Carry on from the same aya with another sheikh.
    fn switch_sheikh(&self, index: usize) {
        let Some(reciter) = self.reciters.borrow().get(index).cloned() else { return };
        let place = self.reading.borrow().as_ref().map(|r| {
            let (aya, _) = r.at(self.player.borrow().position());
            (r.target.clone(), r.surah.clone(), aya)
        });
        let Some((old, surah, aya)) = place else { return };
        let target = Target { reciter, surah: old.surah };
        if target.same(&old) {
            return;
        }
        if target.reciter.files[target.surah - 1].is_none() {
            let message = format!("{} has no recording of سورة {}", target.reciter.name, NAMES[target.surah - 1]);
            self.ui.status.set_label(&message);
            return;
        }
        let aya = same_aya(&surah, aya, &Surah::load(target.reciter.riwaya, target.surah));
        self.ui.surahs.select_row(self.ui.surahs.row_at_index(target.surah as i32 - 1).as_ref());
        self.open(target, From::Aya(aya), self.wants_play.get());
    }

    fn open(&self, target: Target, from: From, play: bool) {
        self.set_playing(false);
        let Some(path) = target.reciter.files[target.surah - 1].clone() else { return };
        let (start, cue) = match from {
            From::Beginning | From::Aya(0) => (0, None),
            From::Aya(aya) => (0, Some(aya)),
            From::Ms(ms) => (ms, None),
        };
        if let Err(e) = self.player.borrow_mut().open(&path, start) {
            self.ui.now.set_label(&format!("{e:#}"));
            return;
        }
        let surah = Rc::new(Surah::load(target.reciter.riwaya, target.surah));
        let from = if start == 0 && cue.is_none() { From::Beginning } else { from };
        let job = self.worker.show(target.clone(), from);
        self.reading.replace(Some(Reading {
            target,
            surah,
            marks: Vec::new(),
            covered: 0,
            start,
            cue,
            asked: cue,
            job,
            next_prepared: false,
        }));
        self.wants_play.set(play);
        self.shown.set(None);
        self.ui.play.set_sensitive(true);
        self.remember();
        if play {
            self.show_display();
        }
        self.refresh();
    }

    fn timed(&self, update: Update) {
        let mut found_wrong_place = false;
        {
            let mut reading = self.reading.borrow_mut();
            let Some(reading) = reading.as_mut().filter(|r| r.job == update.job) else { return };
            match update.event {
                Event::Marks { marks, covered } => {
                    if covered == 0 && reading.asked.is_some() {
                        reading.cue = reading.asked;
                        found_wrong_place = true;
                    }
                    reading.marks = marks;
                    reading.covered = covered;
                }
                Event::Failed(e) => {
                    self.ui.status.set_label(&format!("Word timing failed, playing without colours: {e}"));
                    reading.covered = u32::MAX;
                }
            }
        }
        if found_wrong_place {
            self.set_playing(false);
        }
        self.shown.set(None);
        self.refresh();
    }

    fn set_playing(&self, playing: bool) {
        self.player.borrow().set_playing(playing);
        self.playing.set(playing);
        // Keep the screens awake while reciting.
        if playing && self.inhibit.get() == 0 {
            let flags = gtk4::ApplicationInhibitFlags::IDLE;
            self.inhibit.set(self.app.inhibit(Some(&self.display.window), flags, Some("Reciting Quran")));
        } else if !playing && self.inhibit.get() != 0 {
            self.app.uninhibit(self.inhibit.replace(0));
        }
    }

    fn act(&self, action: Action) {
        if self.reading.borrow().is_none() {
            return;
        }
        match action {
            Action::Toggle => {
                let play = !self.wants_play.get();
                self.wants_play.set(play);
                if play {
                    self.show_display();
                } else {
                    self.set_playing(false);
                    self.remember();
                }
            }
            Action::NextAya => self.jump(1),
            Action::PreviousAya => self.jump(-1),
        }
        self.shown.set(None);
        self.refresh();
    }

    /// Go to a neighbouring aya.
    fn jump(&self, by: isize) {
        let wanted = self.reading.borrow().as_ref().and_then(|r| {
            let (aya, _) = r.at(self.player.borrow().position());
            aya.checked_add_signed(by).filter(|a| *a < r.surah.ayat.len())
        });
        if let Some(aya) = wanted {
            self.go_to(aya);
        }
    }

    /// Go to an aya of the surah being read, finding its time first if it is not known.
    fn go_to(&self, aya: usize) {
        let mut reading = self.reading.borrow_mut();
        let Some(r) = &mut *reading else { return };
        if r.time_of(aya).is_some() || r.will_reach(aya) {
            r.cue = Some(aya);
            drop(reading);
            self.set_playing(false);
            self.follow_cue();
            self.shown.set(None);
            self.refresh();
        } else {
            let target = r.target.clone();
            drop(reading);
            self.open(target, From::Aya(aya), self.wants_play.get());
        }
    }

    /// Move to the awaited aya once its time is known.
    fn follow_cue(&self) {
        if let Some(r) = self.reading.borrow_mut().as_mut()
            && let Some(aya) = r.cue
        {
            if let Some(ms) = r.time_of(aya) {
                r.start = ms.saturating_sub(LEAD_IN_MS);
                r.cue = None;
                self.player.borrow().seek(r.start);
            } else if r.covered == u32::MAX {
                // The recording ends before this aya, or timing failed and said so already.
                if !r.marks.is_empty() {
                    let number = r.surah.ayat[aya].number;
                    self.ui.status.set_label(&format!("This recording does not contain aya {number}"));
                }
                r.cue = None;
                self.wants_play.set(false);
            }
        }
    }

    fn tick(&self) {
        if self.scroll_due.get() {
            let seen = [(&self.ui.ayat, &self.ui.ayat_scroll), (&self.ui.surahs, &self.ui.surahs_scroll)]
                .into_iter()
                .all(|(list, scroll)| reveal(list, scroll));
            self.scroll_due.set(!seen);
        }
        self.follow_cue();
        if self.wants_play.get() && !self.playing.get() {
            let ready = self
                .reading
                .borrow()
                .as_ref()
                .is_some_and(|r| r.cue.is_none() && r.covered >= r.start.saturating_add(HEAD_START_MS));
            if ready {
                self.set_playing(true);
                self.shown.set(None);
            }
        }
        if self.playing.get()
            && let Some(r) = self.reading.borrow_mut().as_mut()
            && !r.next_prepared
            && r.past_halfway(self.player.borrow().position())
        {
            r.next_prepared = true;
            if let Some(next) = next_surah(&r.target) {
                self.worker.prepare(next);
            }
        }
        if self.playing.get() && self.player.borrow().finished() {
            let next = self.reading.borrow().as_ref().and_then(|r| next_surah(&r.target));
            match next {
                Some(next) => {
                    self.ui.surahs.select_row(self.ui.surahs.row_at_index(next.surah as i32 - 1).as_ref());
                    self.open(next, From::Beginning, true);
                }
                None => {
                    self.set_playing(false);
                    self.wants_play.set(false);
                }
            }
        }
        self.refresh();
    }

    /// Redraw whatever changed.
    fn refresh(&self) {
        let reading = self.reading.borrow();
        let Some(r) = &*reading else { return };
        let position = self.player.borrow().position();
        let (aya, word) = r.at(position);
        let behind = r.cue.is_none() && position > r.covered;
        let word = word.filter(|_| !behind);
        let waiting = self.wants_play.get() && !self.playing.get();

        let name = format!("{}  سورة {}", r.target.reciter.name, NAMES[r.target.surah - 1]);
        let state = if waiting && r.cue.is_some() {
            "looking for the aya".to_owned()
        } else if waiting {
            "preparing the word timing".to_owned()
        } else {
            clock(position)
        };
        self.ui.now.set_label(&format!("{name}  {state}"));
        self.ui.play.set_label(if self.wants_play.get() { "Pause" } else { "Play" });

        if self.shown.replace(Some((aya, word, behind))) == Some((aya, word, behind)) {
            return;
        }
        if self.listed.get() == Some((r.target.reciter.riwaya, r.target.surah)) {
            self.ui.ayat.select_row(self.ui.ayat.row_at_index(aya as i32).as_ref());
            self.scroll_due.set(true);
        }
        let note = match () {
            _ if waiting && r.cue.is_some() => "Looking for the aya",
            _ if waiting => "Preparing the word timing",
            _ if behind => "The word timing will catch up in a moment",
            _ if !self.wants_play.get() => "Paused",
            _ => "",
        };
        self.display.set_page(Page {
            title: format!("سورة {}  ·  {}", NAMES[r.target.surah - 1], r.target.reciter.name),
            riwaya: r.target.reciter.riwaya,
            surah: r.surah.clone(),
            aya,
            word,
            note: note.to_owned(),
        });
    }

    fn show_display(&self) {
        let all = monitors();
        let chosen = self.settings.borrow().screen.clone();
        let here = self.ui.window.surface().and_then(|s| gdk::Display::default()?.monitor_at_surface(&s));
        let index = all
            .iter()
            .position(|m| connector(m) == chosen)
            .or_else(|| all.iter().position(|m| Some(m) != here.as_ref()))
            .unwrap_or(0);
        self.ui.screens.set_selected(index as u32);
        // With a single screen, a full-screen page would hide the picker.
        self.display.show_on(all.get(index).filter(|_| all.len() > 1));
    }

    fn remember(&self) {
        if let Some(r) = &*self.reading.borrow() {
            let mut s = self.settings.borrow_mut();
            s.reciter = r.target.reciter.id.clone();
            s.surah = r.target.surah;
            s.position = self.player.borrow().position();
        }
        self.settings.borrow().save();
    }
}

impl Reading {
    /// Late enough that the next surah will probably be wanted, early enough to prepare it.
    fn past_halfway(&self, ms: u32) -> bool {
        self.covered == u32::MAX && self.marks.last().is_none_or(|m| ms >= m.ms / 2)
    }

    /// When an aya begins, if that is settled.
    fn time_of(&self, aya: usize) -> Option<u32> {
        let word = self.surah.ayat[aya].first_word;
        let mark = self.marks.iter().find(|m| m.word == word).or_else(|| {
            // Some recordings leave out the basmala.
            self.marks.iter().find(|m| m.word > word).filter(|_| self.covered == u32::MAX && word == 0)
        })?;
        Some(mark.ms)
    }

    /// Whether the timing under way gets to an aya soon.
    fn will_reach(&self, aya: usize) -> bool {
        let word = self.surah.ayat[aya].first_word;
        self.covered != u32::MAX && self.marks.last().is_some_and(|m| m.word <= word && word - m.word < SOON_WORDS)
    }

    /// Aya and word (within it) being recited at a moment.
    fn at(&self, ms: u32) -> (usize, Option<usize>) {
        if let Some(aya) = self.cue {
            return (aya, None);
        }
        let next = self.marks.partition_point(|m| m.ms <= ms);
        match next.checked_sub(1).map(|i| self.marks[i].word) {
            Some(w) => {
                let aya = self.surah.words[w].aya;
                (aya, Some(w - self.surah.ayat[aya].first_word))
            }
            // Before the text begins, show the aya that comes first in this recording.
            None => (self.marks.first().map_or(0, |m| self.surah.words[m.word].aya), None),
        }
    }
}

fn next_surah(target: &Target) -> Option<Target> {
    let surah = (target.surah + 1..=114).find(|s| target.reciter.files[s - 1].is_some())?;
    Some(Target { reciter: target.reciter.clone(), surah })
}
