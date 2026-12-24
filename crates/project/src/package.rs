//! Makes a finished game out of a project, for somebody who has nothing of the engine: the engine packs the project's files,
//! and beside them goes a program that plays them. That was built before, with `tools/player.sh`, so no compiler is needed
//! here, but for scripts in Rust.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf, absolute};
use std::process::{Command, Stdio};
use std::{env, fmt};

use serde::Deserialize;
use serde_json::json;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// A kind of machine that games are made for.
pub struct Target {
    pub name: &'static str,
    /// What its GPUs take, by the names that the cooker has.
    cook: &'static str,
    /// As Rust calls it. The directory of its program has that name.
    system: &'static str,
    program: &'static str,
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    /// A directory with the program, whose name ends so.
    Directory(&'static str),
    /// An APK, by what Android calls the processor.
    Apk(&'static str),
}

pub const TARGETS: [Target; 4] = [
    Target {
        name: "linux",
        cook: "linux",
        system: "x86_64-unknown-linux-gnu",
        program: "locus-player",
        kind: Kind::Directory(""),
    },
    Target {
        name: "windows",
        cook: "windows",
        system: "x86_64-pc-windows-msvc",
        program: "locus-player.exe",
        kind: Kind::Directory(".exe"),
    },
    Target {
        name: "android",
        cook: "android",
        system: "aarch64-linux-android",
        program: "liblocus_engine.so",
        kind: Kind::Apk("arm64-v8a"),
    },
    // For emulators.
    Target {
        name: "android-x86_64",
        cook: "android",
        system: "x86_64-linux-android",
        program: "liblocus_engine.so",
        kind: Kind::Apk("x86_64"),
    },
];

/// The project's file that says what the game is called. It may be missing, and each of its fields too.
const FILE: &str = "game.json";

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Game {
    /// Else that of the project's directory.
    name: String,
    /// What Android knows it by, for ever, such as "com.example.runner".
    id: String,
    scene: String,
    /// One more for each that is given away.
    version: u32,
}

impl Default for Game {
    fn default() -> Self {
        Self {
            name: String::new(),
            id: String::new(),
            scene: "scenes/main.bsn".into(),
            version: 1,
        }
    }
}

/// The directory beside a player with the licences of all that is in it. Every game has it.
const NOTICES: &str = "notices";

/// How the names of NVIDIA's libraries begin, which nobody gets by accident (`crates/engine/DLSS.md`, Packing a game).
pub const DLSS: [&str; 2] = ["libnvidia-ngx-", "nvngx_"];
/// What an engine with DLSS says when it starts, so that it stands in the program of each that was built so.
pub const WITH_DLSS: &str = "locus: this engine was built with NVIDIA's DLSS";
/// Beside a project's `assets/`, for a game with DLSS: the notices that NVIDIA asks for, and what it knows the game by.
const DLSS_NOTICE: &str = "dlss-notice.txt";
const DLSS_FILE: &str = "dlss.json";
/// What NVIDIA knows the engine by.
const ENGINE: &str = "369ae124-3b44-4508-a5d2-572fdc6e7e43";

/// How it is wanted.
pub struct Wish<'a> {
    pub target: &'a Target,
    /// Where it goes, or None for the project's `.locus/packages`.
    pub out: Option<&'a Path>,
    /// To be tried out: it takes commands as an engine does.
    pub trial: bool,
    /// The keystore that an APK is signed with. Else that is done with a key that proves nothing.
    pub key: Option<&'a Path>,
}

fn wrong(text: impl fmt::Display) -> io::Error {
    io::Error::other(text.to_string())
}

/// Letters and digits alone, as Android wants it for a part of an id.
fn plain(name: &str) -> String {
    let letters = name.chars().filter(char::is_ascii_alphanumeric);
    let plain: String = letters.collect::<String>().to_ascii_lowercase();
    match plain.starts_with(|c: char| c.is_ascii_alphabetic()) {
        true => plain,
        false => format!("game{plain}"),
    }
}

impl Game {
    fn read(project: &Path) -> io::Result<Self> {
        let file = project.join(FILE);
        let mut game: Self = match fs::read(&file) {
            Err(error) if error.kind() == ErrorKind::NotFound => Self::default(),
            read => serde_json::from_slice(&read?)
                .map_err(|error| wrong(format!("{}: {error}", file.display())))?,
        };
        if game.name.is_empty() {
            let name = project.file_name().unwrap_or_default();
            game.name = name.to_string_lossy().into_owned();
        }
        if game.id.is_empty() {
            game.id = format!("dev.locus3d.game.{}", plain(&game.name));
        }
        let is_part = |part: &str| {
            part.starts_with(|c: char| c.is_ascii_alphabetic())
                && (part.chars()).all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        let parts = game.id.split('.');
        let rows = [
            (
                !game.name.contains(['/', '\\', '"', '<', '>', '&', ':'])
                    && !game.name.starts_with('.'),
                "the name is that of a file too: without / \\ : < > & \" and no dot at its beginning",
            ),
            (
                parts.clone().count() > 1 && parts.clone().all(is_part),
                "an id is two or more words with dots between, such as \"com.example.runner\"",
            ),
            (game.version > 0, "the version is 1 or more"),
        ];
        match rows.into_iter().find(|(fits, _)| !fits) {
            Some((_, right)) => Err(wrong(format!("{FILE}: {right}"))),
            None => Ok(game),
        }
    }
}

/// Where the programs that play games are, a directory for each system: `LOCUS_PLAYERS`, or `players` beside ours or, in a
/// checkout, beside its directory.
fn player(target: &Target) -> io::Result<PathBuf> {
    let own = env::current_exe()?;
    let beside = own.ancestors().skip(1).take(2);
    let mut places: Vec<PathBuf> = env::var_os("LOCUS_PLAYERS")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    places.extend(beside.map(|directory| directory.join("players")));
    let mut all = places.iter().map(|place| place.join(target.system));
    all.find(|place| place.join(target.program).exists()).ok_or_else(|| {
        wrong(format!(
            "there is no program that plays games on {}: no {}/{} in {places:?}. In a checkout of the engine `tools/player.sh {}` builds it",
            target.name, target.system, target.program, target.name
        ))
    })
}

/// What of NVIDIA has to go along with a player that was built with DLSS; an error if the project is not ready for that.
fn dlss(project: &Path, player: &Path, target: &Target) -> io::Result<Vec<PathBuf>> {
    let mut along = Vec::new();
    for entry in fs::read_dir(player)? {
        let entry = entry?;
        let name = entry.file_name();
        if DLSS
            .iter()
            .any(|start| name.to_string_lossy().starts_with(start))
        {
            along.push(entry.path());
        }
    }
    let program = fs::read(player.join(target.program))?;
    let mark = WITH_DLSS.as_bytes();
    let is_in = program.windows(mark.len()).any(|part| part == mark);
    if along.is_empty() && !is_in {
        return Ok(along);
    }
    let notice = project.join(DLSS_NOTICE);
    let said = fs::read_to_string(&notice).unwrap_or_default();
    let file = fs::read(project.join(DLSS_FILE)).unwrap_or_default();
    let file: serde_json::Value = serde_json::from_slice(&file).unwrap_or_default();
    let known_by = file["project"].as_str().unwrap_or_default();
    let rows = [
        (
            along.is_empty(),
            format!(
                "NVIDIA's libraries are missing: put those of its SDK into {}",
                player.display()
            ),
        ),
        (
            said.trim().is_empty(),
            format!(
                "{DLSS_NOTICE} is missing: put it beside assets/, with the notices and licences that NVIDIA asks for"
            ),
        ),
        (
            known_by.is_empty() || known_by.eq_ignore_ascii_case(ENGINE),
            format!(
                "{DLSS_FILE} beside assets/ needs a \"project\" of the game's own, a UUID; that of the engine is not for games"
            ),
        ),
    ];
    let missing: Vec<String> = (rows.into_iter())
        .filter_map(|(is_missing, what)| is_missing.then_some(what))
        .collect();
    if !missing.is_empty() {
        return Err(wrong(format!(
            "the program that plays it was built with DLSS, and the project is not ready for that. {}. Or use one without: `tools/player.sh`",
            missing.join(". ")
        )));
    }
    along.push(notice);
    Ok(along)
}

/// Makes the game, and gives its path.
pub fn package(engine: &Path, project: &Path, wish: &Wish) -> io::Result<PathBuf> {
    let project = absolute(project)?;
    let game = Game::read(&project)?;
    let target = wish.target;
    let player = player(target)?;
    let along = dlss(&project, &player, target)?;
    let packages = project.join(".locus/packages");
    let out = wish.out.unwrap_or(&packages);
    fs::create_dir_all(out)?;
    let out = out.canonicalize()?;
    // Beside where it goes, so that it only has to be renamed.
    let stage = tempfile::Builder::new()
        .prefix(".packing")
        .tempdir_in(&out)?;
    let files = stage.path().join("data");
    let packed = json!({"name": game.name, "scene": game.scene, "commands": wish.trial});
    let place = files
        .to_str()
        .ok_or_else(|| wrong("the path is not in Unicode"))?;
    let arguments = [
        "--pack",
        target.cook,
        target.system,
        place,
        &packed.to_string(),
    ];
    if !crate::ask(engine, &project, &arguments, Stdio::inherit)?
        .status
        .success()
    {
        return Err(wrong("the project can't be packed"));
    }
    let program = player.join(target.program);
    let notices = player.join(NOTICES);
    match target.kind {
        Kind::Directory(ending) => {
            fs::copy(program, stage.path().join(game.name.clone() + ending))?;
            for file in along {
                fs::copy(
                    &file,
                    stage.path().join(file.file_name().expect("it has one")),
                )?;
            }
            copy(&notices, &stage.path().join(NOTICES))?;
            let place = out.join(format!("{}-{}", game.name, target.name));
            if place.exists() {
                fs::remove_dir_all(&place)?;
            }
            fs::rename(stage.keep(), &place)?;
            Ok(place)
        }
        Kind::Apk(processor) => {
            copy(&notices, &files.join(NOTICES))?;
            let place = out.join(format!("{}-{}.apk", game.name, target.name));
            apk(
                &project,
                &game,
                wish,
                processor,
                stage.path(),
                &program,
                &place,
            )?;
            Ok(place)
        }
    }
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir(to)?;
    let files = below(from)?;
    (files.iter()).try_for_each(|file| fs::copy(from.join(file), to.join(file)).map(drop))
}

/// The newest of what is in a directory of the Android SDK.
fn newest(sdk: &Path, what: &str) -> io::Result<PathBuf> {
    let directory = sdk.join(what);
    let number = |path: &PathBuf| -> Vec<u32> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let numbers = name.split(|c: char| !c.is_ascii_digit());
        numbers.filter_map(|part| part.parse().ok()).collect()
    };
    let all = fs::read_dir(&directory).into_iter().flatten().flatten();
    all.map(|entry| entry.path())
        .max_by_key(number)
        .ok_or_else(|| {
            wrong(format!(
                "the Android SDK has no {}; ANDROID_HOME names another",
                directory.display()
            ))
        })
}

fn run(program: &Path, arguments: &[&dyn AsRef<OsStr>]) -> io::Result<()> {
    let mut command = Command::new(program);
    command.args(arguments.iter().map(AsRef::as_ref));
    let failed = |why: String| wrong(format!("{}: {why}", program.display()));
    let status = command.stdout(Stdio::null()).status();
    match status.map_err(|error| failed(error.to_string()))? {
        status if status.success() => Ok(()),
        status => Err(failed(status.to_string())),
    }
}

/// All files below a directory, by their paths in it, in the order of their names.
fn below(directory: &Path) -> io::Result<Vec<String>> {
    let (mut found, mut left) = (Vec::new(), vec![directory.to_owned()]);
    while let Some(next) = left.pop() {
        for entry in fs::read_dir(next)? {
            let path = entry?.path();
            if path.is_dir() {
                left.push(path);
                continue;
            }
            let name = path.strip_prefix(directory).expect("it is in there");
            let name = name
                .to_str()
                .ok_or_else(|| wrong("a name is not in Unicode"))?;
            found.push(name.to_owned());
        }
    }
    found.sort();
    Ok(found)
}

/// The engine is a library that a NativeActivity loads, so there is no Java and no Gradle. It unpacks the files, which are
/// the assets, and goes by their list (`crates/engine/src/unpack.rs`).
fn apk(
    project: &Path,
    game: &Game,
    wish: &Wish,
    processor: &str,
    stage: &Path,
    library: &Path,
    place: &Path,
) -> io::Result<()> {
    /// Android 12.
    const LEAST: u32 = 31;
    let home = || Some(PathBuf::from(env::var_os("HOME")?).join("Android/Sdk"));
    let sdk = (env::var_os("ANDROID_HOME").map(PathBuf::from)).or_else(home);
    let sdk = sdk.ok_or_else(|| wrong("ANDROID_HOME does not say where the Android SDK is"))?;
    let tools = newest(&sdk, "build-tools")?;
    let platform = newest(&sdk, "platforms")?.join("android.jar");
    // Commands reach it only by `adb shell run-as`, for which it has to be one that may be debugged.
    let manifest = format!(
        r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="{id}"
    android:versionCode="{version}" android:versionName="{version}">
  <uses-sdk android:minSdkVersion="{LEAST}" android:targetSdkVersion="35" />
  <uses-feature android:name="android.hardware.vulkan.version" android:version="0x401000" android:required="true" />
  <application android:label="{name}" android:hasCode="false" android:debuggable="{trial}"
      android:extractNativeLibs="false" android:allowBackup="false">
    <activity android:name="android.app.NativeActivity" android:exported="true" android:launchMode="singleTask"
        android:screenOrientation="sensorLandscape" android:theme="@android:style/Theme.NoTitleBar.Fullscreen"
        android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|keyboard|keyboardHidden|navigation|uiMode|density|locale|layoutDirection|fontScale|colorMode|touchscreen|mcc|mnc">
      <meta-data android:name="android.app.lib_name" android:value="locus_engine" />
      <meta-data android:name="android.app.func_name" android:value="locus_activity" />
      <intent-filter>
        <action android:name="android.intent.action.MAIN" />
        <category android:name="android.intent.category.LAUNCHER" />
      </intent-filter>
    </activity>
  </application>
</manifest>
"#,
        id = game.id,
        version = game.version,
        name = game.name,
        trial = wish.trial,
    );
    let (written, loose) = (stage.join("AndroidManifest.xml"), stage.join("loose.apk"));
    // The activity is told of changes in `configChanges`, as a new one for each would start the game again.
    fs::write(&written, manifest)?;
    run(
        &tools.join("aapt2"),
        &[
            &"link",
            &"-o",
            &loose,
            &"--manifest",
            &written,
            &"-I",
            &platform,
        ],
    )?;

    let files = stage.join("data");
    let mut zip = ZipWriter::new_append(File::options().read(true).write(true).open(&loose)?)?;
    let small = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut list = String::new();
    for file in below(&files)? {
        let bytes = fs::read(files.join(&file))?;
        list += &format!("{}  {file}\n", blake3::hash(&bytes).to_hex());
        zip.start_file(format!("assets/project/{file}"), small)?;
        zip.write_all(&bytes)?;
    }
    zip.start_file("assets/files", small)?;
    zip.write_all(list.as_bytes())?;
    // Android maps it from the APK as it is; stores compress what they send.
    let plain = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file(format!("lib/{processor}/liblocus_engine.so"), plain)?;
    io::copy(&mut File::open(library)?, &mut zip)?;
    zip.finish()?;

    let aligned = stage.join("aligned.apk");
    run(
        &tools.join("zipalign"),
        &[&"-P", &"16", &"4", &loose, &aligned],
    )?;
    let sign = tools.join("apksigner");
    match wish.key {
        // It asks for the password itself.
        Some(key) => run(&sign, &[&"sign", &"--ks", &key, &aligned])?,
        None => {
            let key = debug_key(project)?;
            run(
                &sign,
                &[
                    &"sign",
                    &"--ks",
                    &key,
                    &"--ks-pass",
                    &"pass:android",
                    &aligned,
                ],
            )?;
        }
    }
    fs::rename(aligned, place)
}

/// A key that proves nothing, with a password that everybody knows. The project keeps it, or Android would refuse the next
/// APK.
fn debug_key(project: &Path) -> io::Result<PathBuf> {
    let key = project.join(".locus/debug.keystore");
    if !key.exists() {
        let mut arguments: Vec<&dyn AsRef<OsStr>> = vec![&"-genkeypair", &"-keystore", &key];
        arguments.extend([
            &"-storepass" as &dyn AsRef<OsStr>,
            &"android",
            &"-alias",
            &"debug",
        ]);
        arguments.extend([
            &"-keyalg" as &dyn AsRef<OsStr>,
            &"RSA",
            &"-keysize",
            &"2048",
        ]);
        arguments.extend([
            &"-validity" as &dyn AsRef<OsStr>,
            &"10000",
            &"-dname",
            &"CN=Debug",
        ]);
        run(Path::new("keytool"), &arguments)?;
    }
    Ok(key)
}
