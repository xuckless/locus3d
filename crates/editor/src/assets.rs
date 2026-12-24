//! The asset browser: the project's files in folders, with a search, to open, drag into the scene, rename and throw away.

use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

use image::{Frame, ImageReader, RgbaImage, imageops};
use locus_protocol::{Command, Made, Reply};
use parallax::{
    gpui::{Point, RenderImage, img},
    icons::icon,
    prelude::*,
    widgets::{
        ContextMenu, ControlSize, MenuItem, ScrollView, Tooltip,
        actions::Cancel,
        text_field::{TextField, TextFieldEvent},
    },
};

use serde_json::json;

use crate::{
    actions::{Act, Do},
    files::{self, File, Kind, Listing},
    look::{FIELD, ICON, INNER, LARGE_ICON, PICTURE, SMALL_ICON, TILE, Tone, WORDS},
    making,
    model::{Model, Refused},
    panel::{bar, carried, dock_panel, empty, small_field, small_search},
    project,
    source::Spot,
};

/// How long after one look at the disk comes the next. The engine looks for changed scripts in the same way.
const LOOK: Duration = Duration::from_secs(1);
/// How long after its last change a file has a new thumbnail.
const CALM: Duration = Duration::from_secs(2);
/// The most pixels a thumbnail has on a side, for screens of twice the density.
const THUMBNAIL: u32 = 112;
/// The rows of a file's menu that not all have: only texts, and only images.
const EXTERNAL: &str = "Open in External Editor";
const FROM_IMAGE: &str = "Make a Model from It";

/// The buttons that make something in the folder that is shown.
type Make = fn(&mut Assets, &mut Window, &mut Context<Assets>);
const NEW: [(&str, &str, Make); 3] = [
    ("Make a Model from Words", "sparkles", Assets::make_model),
    ("New Material", "palette", Assets::new_material),
    ("New Folder", "folder-plus", Assets::new_folder),
];

/// A file on its way into the scene, and what the pointer carries.
#[derive(Clone)]
pub struct Asset {
    /// From the project's directory.
    pub path: PathBuf,
    pub kind: Kind,
    label: SharedString,
    grabbed: Point<Pixels>,
}

impl Render for Asset {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        carried(self.label.clone(), self.grabbed, cx)
    }
}

/// A file or folder has another name now. Both from the project's directory.
pub struct Renamed {
    pub from: PathBuf,
    pub to: PathBuf,
}

impl EventEmitter<Renamed> for Assets {}

struct Renaming {
    path: PathBuf,
    field: Entity<TextField>,
    _done: Subscription,
}

/// A picture of what is in a file, as it was at a time; none when there can't be one.
type Thumbnail = (Option<SystemTime>, Option<Arc<RenderImage>>);

pub struct Assets {
    model: Entity<Model>,
    /// The folder that is shown, from the project's directory.
    folder: PathBuf,
    search: Entity<TextField>,
    selected: Option<PathBuf>,
    renaming: Option<Renaming>,
    thumbnails: HashMap<PathBuf, Thumbnail>,
    /// The models that the engine was asked to make.
    made: Vec<Made>,
    /// Whether thumbnails are being made, one after the other.
    drawing: bool,
    focus: FocusHandle,
}

dock_panel!(Assets, "assets", "Assets");

impl Assets {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            TextField::new("search-assets", cx)
                .label("Search files")
                .placeholder("Search")
        });
        cx.subscribe(&search, |assets, _, event, cx| {
            if matches!(event, TextFieldEvent::Change) {
                // What is not seen must not be renamed or thrown away by a key.
                assets.selected = None;
                cx.notify();
            }
        })
        .detach();
        // It tells of its changes only when a person types them.
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        let project = model.read(cx).project.clone();
        cx.spawn(async move |assets, cx| {
            loop {
                let project = project.clone();
                let scan = cx
                    .background_executor()
                    .spawn(async move { files::scan(&project) });
                let listing = scan.await;
                let asked = assets.update(cx, |assets, cx| {
                    let asked = Command::ModelsMade { wait: false };
                    assets.model.read(cx).quietly(asked, None)
                });
                let Ok(asked) = asked else {
                    return;
                };
                let made = match asked.await {
                    Some(Ok(Reply::ModelsMade(made))) => made.models,
                    _ => Vec::new(),
                };
                let seen = assets.update(cx, |assets, cx| {
                    assets.saw(listing, cx);
                    if assets.made != made {
                        assets.made = made;
                        cx.notify();
                    }
                    // The engine may have come up since.
                    assets.draw(cx);
                });
                if seen.is_err() {
                    return;
                }
                cx.background_executor().timer(LOOK).await;
            }
        })
        .detach();
        Self {
            model,
            folder: PathBuf::new(),
            search,
            selected: None,
            renaming: None,
            thumbnails: HashMap::new(),
            made: Vec::new(),
            drawing: false,
            focus: cx.focus_handle(),
        }
    }

    /// What the disk holds now.
    fn saw(&mut self, listing: Listing, cx: &mut Context<Self>) {
        if self.model.read(cx).files == listing {
            return;
        }
        let is_there = |path: &Path| listing.files.iter().any(|file| file.path == path);
        while !self.folder.as_os_str().is_empty() && !is_there(&self.folder) {
            self.folder.pop();
        }
        self.selected = self.selected.take().filter(|path| is_there(path));
        let gone: Vec<PathBuf> = (self.thumbnails.keys().filter(|path| !is_there(path)))
            .cloned()
            .collect();
        for path in gone {
            self.discard(&path, cx);
        }
        self.model.update(cx, |model, cx| {
            model.files = listing;
            // Its file or one of its pictures may be another.
            model.read_materials(cx);
            cx.notify();
        });
        cx.notify();
    }

    /// Lets go of a thumbnail, also in the GPU's memory.
    fn discard(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some((_, Some(image))) = self.thumbnails.remove(path) {
            cx.drop_image(image, None);
        }
    }

    /// Makes the first thumbnail that is missing or old among what is shown, and then the next.
    fn draw(&mut self, cx: &mut Context<Self>) {
        if self.drawing {
            return;
        }
        let words = self.search.read(cx).text().to_string();
        let model = self.model.read(cx);
        let missing = |file: &&&File| {
            let can = match file.kind {
                Kind::Image => true,
                // The engine draws these.
                Kind::Model | Kind::Material | Kind::Scene => model.known.status.is_some(),
                _ => false,
            };
            // One that someone is just changing is drawn when they are done: every picture takes the engine a while.
            let calm = |at: SystemTime| at.elapsed().is_ok_and(|since| since > CALM);
            can && match self.thumbnails.get(&file.path) {
                Some((of, _)) => *of != file.changed && file.changed.is_none_or(calm),
                None => true,
            }
        };
        let shown = model.files.shown(&self.folder, &words);
        let Some(file) = shown.iter().find(missing).map(|file| (*file).clone()) else {
            return;
        };
        let path = model.project.join(&file.path);
        let drawn = (file.kind != Kind::Image).then(|| {
            let file = file.path.to_string_lossy().into_owned();
            model.quietly(Command::Preview { file }, None)
        });
        self.drawing = true;
        cx.spawn(async move |assets, cx| {
            let path = match drawn {
                None => Some(path),
                Some(drawn) => match drawn.await {
                    Some(Ok(Reply::Picture(path))) => Some(path),
                    Some(answer) => {
                        log::info!("no preview of {}: {answer:?}", path.display());
                        None
                    }
                    // The engine is gone. The next one is asked again.
                    None => return assets.update(cx, |assets, _| assets.drawing = false),
                },
            };
            let made = cx
                .background_executor()
                .spawn(async move { path.and_then(|path| thumbnail(&path, THUMBNAIL)) });
            let image = made.await;
            assets.update(cx, |assets, cx| {
                assets.drawing = false;
                assets.discard(&file.path, cx);
                assets.thumbnails.insert(file.path, (file.changed, image));
                // Drawing asks for the next.
                cx.notify();
            })
        })
        .detach();
    }

    fn enter(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.folder = folder;
        self.selected = None;
        self.search
            .update(cx, |search, cx| search.set_text("", window, cx));
        cx.notify();
    }

    fn refuse(&self, why: impl ToString, cx: &mut Context<Self>) {
        let why = Refused::Because(why.to_string());
        self.model.update(cx, |_, cx| cx.emit(why));
    }

    fn open(&mut self, file: &File, window: &mut Window, cx: &mut Context<Self>) {
        match file.kind {
            Kind::Folder => self.enter(file.path.clone(), window, cx),
            _ => (self.model).update(cx, |model, cx| model.open(&file.path, cx)),
        }
    }

    /// The path of a file that may be renamed or thrown away: not the open scene, whose next save would bring it back.
    fn movable(&self, path: &Path, cx: &mut Context<Self>) -> Option<PathBuf> {
        let model = self.model.read(cx);
        let path = model.project.join(path);
        if model.scene().is_some_and(|scene| scene.starts_with(&path)) {
            self.refuse("The open scene is there. Open another one first.", cx);
            return None;
        }
        Some(path)
    }

    fn rename(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(from) = self.movable(&path, cx) else {
            return;
        };
        let file = File::new(path.clone());
        let (kind, (name, end)) = (file.kind, file.title());
        let field = small_field("Name", &name, window, cx);
        let done = cx.subscribe(&field, move |assets, field, event, cx| {
            if matches!(event, TextFieldEvent::Submit | TextFieldEvent::Blur)
                && assets.renaming.take().is_some()
            {
                let name = field.read(cx).text().trim().to_string();
                match files::rename(&from, &(name + &end)) {
                    Ok(to) => {
                        let project = &assets.model.read(cx).project;
                        let within =
                            |path: &Path| path.strip_prefix(project).map(Path::to_path_buf);
                        if let (Ok(from), Ok(to)) = (within(&from), within(&to)) {
                            if kind == Kind::Material {
                                (assets.model).update(cx, |model, cx| model.open(&to, cx));
                            }
                            cx.emit(Renamed { from, to });
                        }
                    }
                    Err(error) => assets.refuse(error, cx),
                }
                assets.look(cx);
            }
        });
        self.renaming = Some(Renaming {
            path,
            field,
            _done: done,
        });
        cx.notify();
    }

    fn make_model(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        making::ask(&self.model, &self.folder, None, window, cx);
    }

    fn new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.model.read(cx).project.clone();
        match files::new_folder(&project.join(&self.folder)) {
            Ok(path) => {
                self.look(cx);
                let path = path
                    .strip_prefix(&project)
                    .expect("it is in it")
                    .to_path_buf();
                self.selected = Some(path.clone());
                self.rename(path, window, cx);
            }
            Err(error) => self.refuse(error, cx),
        }
    }

    /// Has the engine write a material that says nothing yet, so that undo takes it away again, and opens it.
    fn new_material(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let folder = match self.folder.starts_with(project::ASSETS) {
            true => self.folder.clone(),
            // The engine finds it nowhere else.
            false => Path::new(project::ASSETS).join("materials"),
        };
        let path = files::new_material(&model.project.join(&folder));
        let name = path.file_name().unwrap_or_default();
        let (path, file) = (folder.join(name), folder.join(name));
        let file = file.strip_prefix(project::ASSETS).expect("it is in it");
        let write = Command::SetMaterial {
            file: file.to_string_lossy().into_owned(),
            path: String::new(),
            value: json!({}),
        };
        let written = self.model.update(cx, |model, cx| model.ask(write, cx));
        cx.spawn_in(window, async move |assets, cx| {
            if written.await.is_none() {
                return Ok(());
            }
            assets.update_in(cx, |assets, window, cx| {
                if assets.folder != folder {
                    assets.enter(folder, window, cx);
                }
                assets.look(cx);
                assets.selected = Some(path.clone());
                assets.model.update(cx, |model, cx| model.open(&path, cx));
                assets.rename(path, window, cx);
            })
        })
        .detach();
    }

    /// Looks at the disk at once, after a change of ours.
    fn look(&mut self, cx: &mut Context<Self>) {
        let listing = files::scan(&self.model.read(cx).project);
        self.saw(listing, cx);
        cx.notify();
    }

    /// Nothing is ever deleted for good.
    fn throw_away(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(path) = self.movable(path, cx) else {
            return;
        };
        let thrown = cx
            .background_executor()
            .spawn(async move { trash::delete(path) });
        cx.spawn(async move |assets, cx| {
            let thrown = thrown.await;
            assets.update(cx, |assets, cx| {
                if let Err(error) = thrown {
                    assets.refuse(format!("It was not moved to the trash: {error}"), cx);
                }
                assets.look(cx);
            })
        })
        .detach();
    }

    /// The editor's own keys mean the chosen file while the browser has the focus.
    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        match (act, self.selected.clone()) {
            (Act::Rename, Some(path)) => self.rename(path, window, cx),
            (Act::Delete, Some(path)) => self.throw_away(&path, cx),
            // Else the key would delete what is chosen in the scene.
            (Act::Rename | Act::Delete, None) => {}
            _ => cx.propagate(),
        }
    }

    fn menu(&self, file: &File, cx: &mut Context<Self>) -> Vec<MenuItem> {
        type Does = fn(&mut Assets, &File, &mut Window, &mut Context<Assets>);
        let rows: [(&str, &str, Does); 8] = [
            ("Open", "file-input", |assets, file, window, cx| {
                assets.open(file, window, cx);
            }),
            (EXTERNAL, "external-link", |assets, file, _, cx| {
                let place = Spot::of_file(&file.path);
                (assets.model).update(cx, |model, cx| model.open_external(&place, cx));
            }),
            (FROM_IMAGE, "sparkles", |assets, file, window, cx| {
                let image = Some(file.path.clone());
                making::ask(&assets.model, &assets.folder, image, window, cx);
            }),
            ("Rename", "pencil", |assets, file, window, cx| {
                assets.rename(file.path.clone(), window, cx);
            }),
            (
                "Show in File Manager",
                "folder-open",
                |assets, file, _, cx| {
                    cx.reveal_path(&assets.model.read(cx).project.join(&file.path));
                },
            ),
            ("New Folder", "folder-plus", |assets, _, window, cx| {
                assets.new_folder(window, cx);
            }),
            ("New Material", "palette", |assets, _, window, cx| {
                assets.new_material(window, cx);
            }),
            ("Move to Trash", "trash-2", |assets, file, _, cx| {
                assets.throw_away(&file.path, cx);
            }),
        ];
        let is_text = matches!(
            file.kind,
            Kind::Script | Kind::Material | Kind::Pose | Kind::Text
        );
        (rows.into_iter())
            .filter(|(title, ..)| match *title {
                EXTERNAL => is_text,
                FROM_IMAGE => file.kind == Kind::Image,
                _ => true,
            })
            .map(|(title, image, does)| {
                let (assets, file) = (cx.entity(), file.clone());
                MenuItem::new(title)
                    .leading(move |_, _| icon(image).size(ICON))
                    .on_select(move |window, cx| {
                        assets.update(cx, |assets, cx| does(assets, &file, window, cx));
                    })
            })
            .collect()
    }

    fn tile(&self, file: &File, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.selected.as_ref() == Some(&file.path);
        let name = SharedString::from(file.title().0);
        let id = SharedString::from(file.path.to_string_lossy().into_owned());
        let picture = (self.thumbnails.get(&file.path)).and_then(|(_, image)| image.clone());
        let picture = match picture {
            Some(image) => img(image)
                .max_w_full()
                .max_h_full()
                .rounded(INNER)
                .into_any_element(),
            None => {
                let (image, tone) = file.kind.icon();
                (icon(image).size(LARGE_ICON))
                    .color(tone.of(cx))
                    .into_any_element()
            }
        };
        let renaming = self
            .renaming
            .as_ref()
            .filter(|renaming| renaming.path == file.path);
        let (opened, chosen) = (file.clone(), file.path.clone());
        let tile = div()
            .id(id.clone())
            .w(TILE)
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .p_1()
            .rounded(FIELD)
            .map(|this| match selected {
                true => this.bg(Tone::Accent.faint(cx)),
                false => this.hover(|style| style.bg(Tone::Raised.of(cx))),
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .h(PICTURE)
                    .rounded(INNER)
                    .when(file.kind != Kind::Folder, |this| {
                        this.bg(Tone::Ground.of(cx))
                    })
                    .child(picture),
            )
            .child(match renaming {
                Some(renaming) => div()
                    .w_full()
                    .on_action(cx.listener(|assets, _: &Cancel, window, cx| {
                        assets.renaming = None;
                        assets.focus.focus(window, cx);
                        cx.notify();
                    }))
                    .child(renaming.field.clone()),
                None => div()
                    .w_full()
                    .text_xs()
                    .text_center()
                    .truncate()
                    .child(name.clone()),
            })
            .on_any_mouse_down(cx.listener(move |assets, _, window, cx| {
                if assets.renaming.is_none() {
                    assets.selected = Some(chosen.clone());
                    assets.focus.focus(window, cx);
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |assets, event: &ClickEvent, window, cx| {
                if event.click_count() == 2 && assets.renaming.is_none() {
                    assets.open(&opened, window, cx);
                }
            }))
            .when(renaming.is_none() && file.kind != Kind::Folder, |this| {
                let asset = Asset {
                    path: file.path.clone(),
                    kind: file.kind,
                    label: name,
                    grabbed: Point::default(),
                };
                this.on_drag(asset, |asset, grabbed, _, cx| {
                    cx.new(|_| Asset {
                        grabbed,
                        ..asset.clone()
                    })
                })
            });
        ContextMenu::new(SharedString::from(format!("{id}-menu")))
            .child(tile)
            .items(self.menu(file, cx))
            .into_any_element()
    }

    /// The way to the folder that is shown, each step a button.
    fn way(&self, cx: &mut Context<Self>) -> Vec<Button> {
        let project = project::name(&self.model.read(cx).project);
        let mut steps: Vec<&Path> = self.folder.ancestors().collect();
        steps.reverse();
        let button = |(index, step): (usize, &Path)| {
            let label = match step.file_name() {
                Some(name) => name.to_string_lossy().into_owned(),
                None => project.clone(),
            };
            let folder = step.to_path_buf();
            Button::new(("step", index))
                .when(index > 0, |button| {
                    button.icon(icon("chevron-right").size(SMALL_ICON))
                })
                .label(label)
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Small)
                .on_click(cx.listener(move |assets, _, window, cx| {
                    assets.enter(folder.clone(), window, cx);
                }))
        };
        steps.into_iter().enumerate().map(button).collect()
    }
}

/// An image file, small, in the bytes GPUI draws from.
pub fn thumbnail(path: &Path, most: u32) -> Option<Arc<RenderImage>> {
    let read = || -> io::Result<RgbaImage> {
        let reader = ImageReader::open(path)?.with_guessed_format()?;
        let image = reader.decode().map_err(io::Error::other)?;
        Ok(match image.width().max(image.height()) > most {
            true => image.resize(most, most, imageops::FilterType::Triangle),
            false => image,
        }
        .into_rgba8())
    };
    let mut small = read()
        .inspect_err(|error| log::info!("no thumbnail of {}: {error}", path.display()))
        .ok()?;
    for pixel in small.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![Frame::new(small)])))
}

impl Render for Assets {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draw(cx);
        let words = self.search.read(cx).text().to_string();
        let files = &self.model.read(cx).files;
        let shown = files.shown(&self.folder, &words);
        let (shown, cut) = (shown.into_iter().cloned().collect::<Vec<File>>(), files.cut);
        let bar = bar()
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .children(self.way(cx)),
            )
            .when(cut, |this| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(Tone::Quiet.of(cx))
                        .child("Too many files: not all are here"),
                )
            })
            .children(NEW.map(|(name, image, make)| {
                Tooltip::new(SharedString::from(format!("{name}-tip")), name).trigger(
                    Button::new(name)
                        .icon(icon(image).size(ICON))
                        .accessibility_label(name)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Small)
                        .on_click(
                            cx.listener(move |assets, _, window, cx| make(assets, window, cx)),
                        ),
                )
            }))
            .child(small_search("search", &self.search, cx).w(WORDS * 0.75));
        let nothing = match words.trim().is_empty() {
            true => (
                "folder-open",
                "This folder is empty. Copy models, pictures, sounds and scripts into it.",
            ),
            false => ("search", "No file here has that in its name"),
        };
        let content = match shown.is_empty() {
            true => empty(nothing.0, nothing.1, cx).into_any_element(),
            false => ScrollView::new("files")
                .size_full()
                .child(
                    (div().flex().flex_wrap().gap_1().p_1())
                        .children(shown.iter().map(|file| self.tile(file, cx))),
                )
                .into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .on_action(cx.listener(|assets, Do(act), window, cx| assets.act(*act, window, cx)))
            .child(bar)
            .children(making::under_way(&self.model, &self.made, cx))
            .child(div().flex_1().min_h_0().child(content))
    }
}
