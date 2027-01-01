use crate::physics::Command;
use crate::vec2::v2;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, ModifierKeyCode};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Up,
    Left,
    Down,
    Right,
    Boost,
    Computer,
    Restart,
    Pause,
    NextShip,
    Quit,
    Engine(usize),
    ZoomIn,
    ZoomOut,
    Pixels,
    Fire,
    Training,
    PrevShip,
    Missile,
    Mute,
    Mono,
    /// Дальше, купить.
    Confirm,
    NewGame,
    Fps,
    /// Меню с любого экрана.
    Menu,
    /// Верфь: сборка своего корабля.
    Yard,
    /// Мостик: прогулка по кораблю.
    Bridge,
    /// Варп-прыжок к прицелу.
    Warp,
    /// Ctrl+C: выход с любого экрана.
    Abort,
}

/// Клавиши узнаются в обеих раскладках: игрок может забыть переключить русскую.
fn map(code: KeyCode) -> Option<Key> {
    Some(match code {
        KeyCode::Char(c) => match c.to_lowercase().next()? {
            'w' | 'ц' => Key::Up,
            'a' | 'ф' => Key::Left,
            's' | 'ы' => Key::Down,
            'd' | 'в' => Key::Right,
            ' ' => Key::Boost,
            'f' | 'а' => Key::Computer,
            'r' | 'к' => Key::Restart,
            'p' | 'з' => Key::Pause,
            'e' | 'у' => Key::Fire,
            't' | 'е' => Key::Training,
            'q' | 'й' => Key::Missile,
            'm' | 'ь' => Key::Mute,
            'v' | 'м' => Key::Mono,
            'g' | 'п' => Key::Pixels,
            'n' | 'т' => Key::NewGame,
            'c' | 'с' => Key::Yard,
            'b' | 'и' => Key::Bridge,
            'x' | 'ч' => Key::Warp,
            '+' | '=' => Key::ZoomIn,
            '-' | '_' => Key::ZoomOut,
            // С зажатым Shift цифры приходят знаками.
            '1' | '!' => Key::Engine(0),
            '2' | '@' | '"' => Key::Engine(1),
            '3' | '#' | '№' => Key::Engine(2),
            '4' | '$' | ';' => Key::Engine(3),
            _ => return None,
        },
        KeyCode::Up => Key::Up,
        KeyCode::Left => Key::Left,
        KeyCode::Down => Key::Down,
        KeyCode::Right => Key::Right,
        KeyCode::Modifier(ModifierKeyCode::LeftShift | ModifierKeyCode::RightShift) => Key::Boost,
        KeyCode::Tab => Key::NextShip,
        KeyCode::BackTab => Key::PrevShip,
        KeyCode::Esc => Key::Quit,
        KeyCode::Enter => Key::Confirm,
        KeyCode::F(1) => Key::Menu,
        KeyCode::F(3) => Key::Fps,
        _ => return None,
    })
}

/// Набор зажатых клавиш, собранный из событий нажатия и отпускания.
pub struct Input {
    held: HashMap<Key, Instant>,
    /// Терминал сообщает об отпускании клавиш.
    releases: bool,
    shift: bool,
}

/// Без событий отпускания клавиша считается отпущенной через это время после последнего повтора.
const FALLBACK_HOLD: Duration = Duration::from_millis(600);

impl Input {
    pub fn new(releases: bool) -> Input {
        Input {
            held: HashMap::new(),
            releases,
            shift: false,
        }
    }

    /// Возвращает клавишу только в момент нажатия, автоповтор молчит.
    pub fn key(&mut self, ev: KeyEvent, now: Instant) -> Option<Key> {
        if ev.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(ev.code, KeyCode::Char('c' | 'с'))
        {
            return Some(Key::Abort);
        }
        let key = map(ev.code)?;
        if ev.kind == KeyEventKind::Release {
            self.held.remove(&key);
            return None;
        }
        self.expire(now);
        self.held.insert(key, now).is_none().then_some(key)
    }

    pub fn expire(&mut self, now: Instant) {
        if !self.releases {
            self.held
                .retain(|_, t| now.duration_since(*t) < FALLBACK_HOLD);
        }
    }

    /// Состояние Shift, если его удалось узнать помимо событий терминала.
    pub fn set_shift(&mut self, down: bool) {
        self.shift = down;
    }

    /// Окно потеряло фокус: отпускания уже не придут.
    pub fn clear(&mut self) {
        self.held.clear();
        self.shift = false;
    }

    pub fn firing(&self) -> bool {
        self.held.contains_key(&Key::Fire)
    }

    pub fn command(&self) -> Command {
        let axis = |plus, minus| {
            self.held.contains_key(&plus) as i32 as f64
                - self.held.contains_key(&minus) as i32 as f64
        };
        Command {
            thrust: v2(axis(Key::Right, Key::Left), axis(Key::Up, Key::Down)),
            boost: self.shift || self.held.contains_key(&Key::Boost),
        }
    }
}

/// Windows-консоль не присылает Shift отдельным событием, поэтому спрашиваем систему.
#[cfg(windows)]
pub fn shift_down() -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
    }
    const VK_SHIFT: i32 = 0x10;
    // SAFETY: функция без указателей и побочных эффектов, принимает любой код клавиши.
    unsafe { GetAsyncKeyState(VK_SHIFT) < 0 }
}

#[cfg(not(windows))]
pub fn shift_down() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec2::Vec2;

    fn ev(c: char, kind: KeyEventKind) -> KeyEvent {
        KeyEvent::new_with_kind(KeyCode::Char(c), KeyModifiers::NONE, kind)
    }

    #[test]
    fn simultaneous_keys_and_instant_release() {
        let (mut i, t) = (Input::new(true), Instant::now());
        for c in ['w', 'd', ' '] {
            assert!(i.key(ev(c, KeyEventKind::Press), t).is_some());
        }
        assert_eq!(
            i.command(),
            Command {
                thrust: v2(1.0, 1.0),
                boost: true
            }
        );
        i.key(ev('W', KeyEventKind::Release), t);
        assert_eq!(i.command().thrust, v2(1.0, 0.0));
        // Зажатая клавиша не «протухает», даже если автоповтора нет.
        i.expire(t + Duration::from_secs(60));
        assert_eq!(i.command().thrust, v2(1.0, 0.0));
        i.clear();
        assert_eq!(i.command(), Command::default());
    }

    #[test]
    fn repeat_does_not_toggle_twice() {
        let (mut i, t) = (Input::new(true), Instant::now());
        assert_eq!(i.key(ev('f', KeyEventKind::Press), t), Some(Key::Computer));
        assert_eq!(i.key(ev('f', KeyEventKind::Press), t), None);
        i.key(ev('f', KeyEventKind::Release), t);
        assert_eq!(i.key(ev('а', KeyEventKind::Press), t), Some(Key::Computer));
    }

    #[test]
    fn russian_layout_and_fallback_expiry() {
        let (mut i, t) = (Input::new(false), Instant::now());
        i.key(ev('ц', KeyEventKind::Press), t);
        i.key(ev('ф', KeyEventKind::Press), t);
        assert_eq!(i.command().thrust, v2(-1.0, 1.0));
        i.expire(t + Duration::from_secs(1));
        assert_eq!(i.command().thrust, Vec2::ZERO);
    }
}
