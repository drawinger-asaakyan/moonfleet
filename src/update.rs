//! Обновление игры с GitHub в отдельном потоке: проверка, загрузка, замена файлов рядом с игрой.
//! Скачивает и распаковывает сама система (curl и tar есть в Windows 10+ и почти в любом Linux).

use crate::config::DEFAULT;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Адрес без `https://`, чтобы показать игроку.
pub const HOME: &str = "github.com/drawinger-asaakyan/moonfleet";
/// Для проверки обновления на своём сервере адрес меняют при сборке, не при запуске.
const RELEASES: &str = match option_env!("MOONFLEET_RELEASES") {
    Some(url) => url,
    None => "https://github.com/drawinger-asaakyan/moonfleet/releases",
};
const ARCHIVE: &str = if cfg!(windows) {
    "moonfleet-windows.zip"
} else {
    "moonfleet-linux.tar.gz"
};
/// Имя игры внутри архива.
const INSIDE: &str = if cfg!(windows) {
    "moonfleet.exe"
} else {
    "moonfleet"
};
/// Временная папка рядом с игрой: замена файлов в пределах одного диска мгновенна.
const WORKSHOP: &str = ".moonfleet-update-";
const SUMS: &str = "SHA256SUMS.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.trim().trim_start_matches('v').split('.');
        let mut next = || parts.next()?.parse().ok();
        let version = Version(next()?, next()?, next()?);
        parts.next().is_none().then_some(version)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Что известно об обновлении.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum News {
    /// Ещё не проверяли.
    #[default]
    Unknown,
    Checking,
    /// Новее ничего нет.
    Latest,
    Found(Version),
    /// Скачано байт.
    Loading(Version, u64),
    Installing(Version),
    /// Файлы заменены, нужен перезапуск. Второе поле: что стало с `config.toml`, если его правили.
    Ready(Version, String),
    /// Не вышло; версия есть, если её уже нашли.
    Failed(String, Option<Version>),
}

impl News {
    pub fn busy(&self) -> bool {
        matches!(
            self,
            News::Checking | News::Loading(..) | News::Installing(_)
        )
    }
}

pub struct Updater {
    pub news: News,
    /// Путь к игре при запуске: после замены система может назвать уже старый файл.
    pub exe: Option<PathBuf>,
    inbox: Option<Receiver<News>>,
    worker: Option<JoinHandle<()>>,
    stop: Arc<AtomicBool>,
}

impl Updater {
    pub fn new() -> Updater {
        let exe = std::env::current_exe().ok();
        if let Some(exe) = &exe {
            sweep(exe);
        }
        Updater {
            news: News::Unknown,
            exe,
            inbox: None,
            worker: None,
            stop: Arc::default(),
        }
    }

    /// Забирает новости из потока. Звать каждый кадр.
    pub fn poll(&mut self) {
        if let Some(news) = self.inbox.as_ref().and_then(|i| i.try_iter().last()) {
            self.news = news;
        }
    }

    pub fn check(&mut self) {
        if self.news.busy() || matches!(self.news, News::Ready(..)) {
            return;
        }
        self.news = News::Checking;
        let stop = self.stop.clone();
        self.spawn(move |out| {
            let found = latest(RELEASES, &stop);
            let mine = Version::parse(VERSION);
            let _ = out.send(match found {
                Ok(v) if Some(v) > mine => News::Found(v),
                Ok(_) => News::Latest,
                Err(why) => News::Failed(why, None),
            });
        });
    }

    /// Скачать и поставить найденную версию.
    pub fn install(&mut self) {
        let (News::Found(version) | News::Failed(_, Some(version))) = self.news else {
            return;
        };
        let Some(exe) = self.exe.clone() else {
            self.news = News::Failed("Не нашлась папка игры".into(), Some(version));
            return;
        };
        self.news = News::Loading(version, 0);
        let stop = self.stop.clone();
        self.spawn(move |out| {
            let _ = out.send(match fetch(RELEASES, version, &exe, &out, &stop) {
                Ok(note) => News::Ready(version, note),
                Err(why) => News::Failed(why, Some(version)),
            });
        });
    }

    fn spawn(&mut self, work: impl FnOnce(Sender<News>) + Send + 'static) {
        let (send, receive) = mpsc::channel();
        self.inbox = Some(receive);
        self.worker = Some(thread::spawn(move || work(send)));
    }
}

impl Default for Updater {
    fn default() -> Self {
        Updater::new()
    }
}

impl Drop for Updater {
    /// Загрузку обрываем, но начатую замену файлов ждём до конца.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Убирает за прошлым обновлением: прежнюю игру и брошенные папки.
fn sweep(exe: &Path) {
    // Прежняя игра может ещё работать в другом окне: тогда в следующий раз.
    let _ = fs::remove_file(retired(exe));
    let Some(files) = exe.parent().and_then(|d| fs::read_dir(d).ok()) else {
        return;
    };
    for file in files.flatten() {
        let ours = file.file_name().to_string_lossy().starts_with(WORKSHOP);
        let age = (file.metadata().and_then(|m| m.modified()).ok())
            .and_then(|t| SystemTime::now().duration_since(t).ok());
        // В свежей, может быть, прямо сейчас работает вторая открытая игра.
        if ours && age.is_some_and(|a| a > Duration::from_secs(3600)) {
            let _ = fs::remove_dir_all(file.path());
        }
    }
}

/// Имя, под которым прежняя игра ждёт удаления.
fn retired(exe: &Path) -> PathBuf {
    let name = exe.file_name().unwrap_or_default().to_string_lossy();
    exe.with_file_name(format!("{name}.old"))
}

/// Программа самой системы. Полный путь, чтобы не запустить случайный файл из папки игры.
fn system(name: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let root = std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into());
        let mut command = Command::new(Path::new(&root).join("System32").join(name));
        command.creation_flags(NO_WINDOW);
        command
    }
    #[cfg(not(windows))]
    Command::new(name)
}

/// Ждёт программу и отдаёт её вывод. `each` зовётся, пока она работает.
fn run(mut command: Command, stop: &AtomicBool, mut each: impl FnMut()) -> Result<String, String> {
    let name = Path::new(command.get_program()).file_stem();
    let name = name.unwrap_or_default().to_string_lossy().into_owned();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Не запустилась программа {name}: {e}"))?;
    // Вывод у всех короткий и в трубу помещается целиком, поэтому читаем его в конце.
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(_) => break,
            None if stop.load(Ordering::Relaxed) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Прервано".into());
            }
            None => thread::sleep(Duration::from_millis(50)),
        }
        each();
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let code = out.status.code().unwrap_or(-1);
        return Err(format!("{name}: ошибка {code}"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn curl(url: &str) -> Command {
    let mut command = system(if cfg!(windows) { "curl.exe" } else { "curl" });
    // Ни сам адрес, ни перенаправление не уведут с https.
    let scheme = url.split(':').next().unwrap_or("https");
    command.args(["-q", "-sS", "--proto", &format!("={scheme}")]);
    command.args(["--connect-timeout", "10", url]);
    command
}

/// Страница последнего выпуска перенаправляет на его метку. Так не нужен API с его пределом запросов.
fn latest(releases: &str, stop: &AtomicBool) -> Result<Version, String> {
    let mut ask = curl(&format!("{releases}/latest"));
    ask.args(["--max-time", "20", "-o"]);
    ask.arg(if cfg!(windows) { "NUL" } else { "/dev/null" });
    ask.args(["-w", "%{redirect_url}"]);
    let answer = run(ask, stop, || ()).map_err(|e| format!("Нет связи с GitHub ({e})"))?;
    let tag = answer.trim().rsplit_once("/tag/").map(|t| t.1);
    tag.and_then(Version::parse)
        .ok_or("GitHub ответил непонятно, попробуйте позже".into())
}

/// Скачивает, сверяет сумму, пробует запустить и только потом трогает файлы игры.
fn fetch(
    releases: &str,
    version: Version,
    exe: &Path,
    out: &Sender<News>,
    stop: &AtomicBool,
) -> Result<String, String> {
    let home = exe.parent().ok_or("Не нашлась папка игры")?;
    let shop = home.join(format!("{WORKSHOP}{}", std::process::id()));
    let _ = fs::remove_dir_all(&shop);
    fs::create_dir(&shop).map_err(|e| format!("В папку игры нельзя писать: {e}"))?;
    let done = (|| {
        let archive = shop.join(ARCHIVE);
        let base = format!("{releases}/download/v{version}");
        let load = |name: &str, to: &Path, each: &mut dyn FnMut()| {
            let mut get = curl(&format!("{base}/{name}"));
            // Медленная связь не мешает, обрываем только застывшую.
            get.args(["-f", "-L", "--speed-limit", "100", "--speed-time", "60"]);
            get.arg("-o").arg(to);
            run(get, stop, each).map_err(|e| format!("Не скачалось ({e})"))
        };
        load(SUMS, &shop.join(SUMS), &mut || ())?;
        load(ARCHIVE, &archive, &mut || {
            let bytes = fs::metadata(&archive).map_or(0, |m| m.len());
            let _ = out.send(News::Loading(version, bytes));
        })?;
        let _ = out.send(News::Installing(version));
        let sums = fs::read_to_string(shop.join(SUMS)).map_err(|e| e.to_string())?;
        let expected = listed(&sums, ARCHIVE).ok_or("В выпуске нет контрольной суммы")?;
        if digest(&archive, stop)? != expected {
            return Err("Архив скачался с ошибкой: не сошлась контрольная сумма".into());
        }
        let mut unpack = system(if cfg!(windows) { "tar.exe" } else { "tar" });
        unpack.arg("-xf").arg(&archive).arg("-C").arg(&shop);
        // В нерусской Windows tar пропускает памятку и ярлыки с русскими именами и жалуется ошибкой.
        // Поэтому смотрим на результат: целость архива уже сверена, а игру ниже пробуем запустить.
        let unpacked = run(unpack, stop, || ());
        if [INSIDE, "config.toml"]
            .iter()
            .any(|f| !shop.join("moonfleet").join(f).is_file())
        {
            let why = unpacked.err().unwrap_or("архив пуст".into());
            return Err(format!("Не распаковалось ({why})"));
        }
        replace(&shop.join("moonfleet"), exe, version, stop)
    })();
    let _ = fs::remove_dir_all(&shop);
    done
}

/// Сумма файла из списка `sha256sum`.
fn listed(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (sum, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| sum.to_lowercase())
    })
}

fn digest(file: &Path, stop: &AtomicBool) -> Result<String, String> {
    let mut count;
    if cfg!(windows) {
        count = system("certutil.exe");
        count.arg("-hashfile").arg(file).arg("SHA256");
    } else {
        count = system("sha256sum");
        count.arg(file);
    }
    let text = run(count, stop, || ()).map_err(|e| format!("Архив не проверился ({e})"))?;
    // certutil старых Windows ставит пробелы между байтами.
    let sum = |line: &str| {
        let line = line.split("  ").next().unwrap_or_default();
        let hex: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        (hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| hex.to_lowercase())
    };
    text.lines()
        .find_map(sum)
        .ok_or("Архив не проверился".into())
}

/// Новая игра запускается на этой системе, это та версия, и настройки ей подходят.
fn works(game: &Path, version: Version, config: &Path, stop: &AtomicBool) -> bool {
    let mut probe = Command::new(game);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        probe.creation_flags(0x0800_0000);
    }
    probe.arg("--check").arg("--config").arg(config);
    run(probe, stop, || ()).is_ok_and(|out| out.trim() == version.to_string())
}

/// Меняет файлы игры на распакованные. Возвращает, что сказать игроку про `config.toml`.
fn replace(
    fresh: &Path,
    exe: &Path,
    version: Version,
    stop: &AtomicBool,
) -> Result<String, String> {
    let home = exe.parent().ok_or("Не нашлась папка игры")?;
    let game = fresh.join(INSIDE);
    let (new_config, config) = (fresh.join("config.toml"), home.join("config.toml"));
    if !works(&game, version, &new_config, stop) {
        return Err("Новая версия не запустилась на этом компьютере, оставляю прежнюю".into());
    }
    let read = |path: &Path| fs::read_to_string(path).map_err(|e| e.to_string());
    let text = read(&new_config)?;
    let mut note = String::new();
    // `None`: файл игрока остаётся как есть.
    let mut settled = Some(text.clone());
    if config.exists() {
        // Не прочитался: считаем, что игрок его правил.
        let mine = read(&config).unwrap_or_default();
        settled = carry(&mine, DEFAULT, &text);
        if settled.is_none() {
            if works(&game, version, &config, stop) {
                note = "Ваш config.toml не тронут, новый рядом: config.new.toml.".into();
            } else {
                settled = Some(text.clone());
                note = "Ваш config.toml новой версии не подошёл и отложен рядом, со словом old в имени."
                    .into();
            }
        }
    }
    if stop.load(Ordering::Relaxed) {
        return Err("Прервано".into());
    }

    // Отсюда не прерываемся. Сначала игра: не заменилась она, значит, и остальное не тронуто.
    let fail = |e: std::io::Error| format!("Файл игры не заменился: {e}");
    let old = retired(exe);
    let _ = fs::remove_file(&old);
    patient(|| fs::rename(exe, &old)).map_err(fail)?;
    if let Err(e) = patient(|| fs::rename(&game, exe)) {
        let _ = patient(|| fs::rename(&old, exe));
        return Err(fail(e));
    }
    let result = (|| {
        match settled {
            Some(text) => {
                if !note.is_empty() {
                    crate::save::set_aside(&config)?;
                }
                let draft = home.join("config.new.toml");
                fs::write(&draft, text)
                    .and_then(|()| fs::rename(&draft, &config))
                    .map_err(|e| e.to_string())?;
            }
            None => {
                fs::write(home.join("config.new.toml"), &text).map_err(|e| e.to_string())?;
            }
        }
        Ok::<(), String>(())
    })();
    if let Err(e) = result {
        // С прежним config.toml новая игра может не запуститься: возвращаем прежнюю.
        let _ = patient(|| fs::rename(exe, &game));
        let _ = patient(|| fs::rename(&old, exe));
        return Err(format!("config.toml не обновился: {e}"));
    }
    // Лицензии, памятка, ярлыки: игре они не нужны, поэтому ошибки не важны.
    for file in fs::read_dir(fresh).into_iter().flatten().flatten() {
        let name = file.file_name();
        if name != INSIDE && name != "config.toml" && file.path().is_file() {
            let _ = fs::copy(file.path(), home.join(name));
        }
    }
    Ok(note)
}

/// Антивирус держит новый файл доли секунды, поэтому пробуем несколько раз.
fn patient(mut work: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    for _ in 0..20 {
        if work().is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    work()
}

/// Строка со списком дорожек: их меняют чаще всего.
fn track(line: &str) -> Option<&str> {
    let (name, value) = line.split_once('=')?;
    let name = name.trim();
    let known = ["menu", "forge", "battle", "boss"].contains(&name);
    (known && value.trim_start().starts_with('[')).then_some(name)
}

/// Новый `config.toml` со своими дорожками игрока. `None`: игрок менял и другое, файл не трогаем.
fn carry(mine: &str, old: &str, new: &str) -> Option<String> {
    let rest = |text: &str| -> Vec<String> {
        let lines = text.trim_start_matches('\u{feff}').lines();
        (lines.filter(|l| track(l).is_none()))
            .map(|l| l.trim_end().to_string())
            .collect()
    };
    if rest(mine) != rest(old) {
        return None;
    }
    let keep = |line: &str| {
        let name = track(line)?;
        mine.lines().find(|l| track(l) == Some(name))
    };
    Some(
        new.lines()
            .map(|l| keep(l).unwrap_or(l).to_string() + "\n")
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        let v = |t| Version::parse(t);
        assert!(v("v1.10.0") > v("1.9.9"));
        assert_eq!(v("v1.2.3").unwrap().to_string(), "1.2.3");
        for bad in ["", "1.2", "1.2.3.4", "1.2.x", "v1.2.3-rc1"] {
            assert_eq!(v(bad), None, "{bad}");
        }
        assert!(v(VERSION).is_some());
    }

    #[test]
    fn sum_is_found_by_exact_name() {
        let sums = "AB12  moonfleet-linux.tar.gz\ncd34 *moonfleet-windows.zip\n";
        assert_eq!(
            listed(sums, "moonfleet-windows.zip").as_deref(),
            Some("cd34")
        );
        assert_eq!(
            listed(sums, "moonfleet-linux.tar.gz").as_deref(),
            Some("ab12")
        );
        assert_eq!(listed(sums, "fleet-windows.zip"), None);
    }

    #[test]
    fn digest_matches_the_standard() {
        let dir = std::env::temp_dir().join(format!("moonfleet-sum-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("файл с пробелом.txt");
        fs::write(&file, "abc").unwrap();
        let sum = digest(&file, &AtomicBool::new(false)).unwrap();
        let known = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sum, known);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn config_keeps_own_tracks_and_own_edits() {
        let old = "a = 1\n[sound]\nmenu = [] # x\nboss = [\"Б\"]\n";
        let new = "a = 2\nb = 3\n[sound]\nmenu = []\nboss = []\n";
        let mine = "a = 1\r\n[sound]\r\nmenu = [\"Моя\"]\r\nboss = []\r\n";
        let got = carry(mine, old, new).unwrap();
        assert_eq!(got, "a = 2\nb = 3\n[sound]\nmenu = [\"Моя\"]\nboss = []\n");
        assert_eq!(carry(&mine.replace("a = 1", "a = 9"), old, new), None);
        // Настоящий файл из архива отличается от встроенного только дорожками.
        let packed: String = (DEFAULT.lines())
            .map(|l| match track(l) {
                Some(name) => format!("{name} = []\n"),
                None => format!("{l}\n"),
            })
            .collect();
        assert_eq!(
            carry(&packed, DEFAULT, &packed).as_deref(),
            Some(&packed[..])
        );
        assert!(crate::config::Config::parse(&packed).is_ok());
    }

    /// Не та игра внутри архива: прежняя остаётся на месте.
    #[test]
    fn broken_release_leaves_the_game_alone() {
        let dir = std::env::temp_dir().join(format!("moonfleet-swap-{}", std::process::id()));
        let fresh = dir.join("fresh");
        fs::create_dir_all(&fresh).unwrap();
        let exe = dir.join(INSIDE);
        fs::write(&exe, "прежняя").unwrap();
        fs::write(fresh.join(INSIDE), "мусор").unwrap();
        fs::write(fresh.join("config.toml"), DEFAULT).unwrap();
        let stop = AtomicBool::new(false);
        assert!(replace(&fresh, &exe, Version(9, 0, 0), &stop).is_err());
        assert_eq!(fs::read_to_string(&exe).unwrap(), "прежняя");
        assert!(!retired(&exe).exists() && !dir.join("config.toml").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
