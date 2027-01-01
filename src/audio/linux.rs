//! Вывод под Linux: PulseAudio (его же изображает PipeWire), а без него ALSA.
//! Библиотеки открываются на ходу: без них игра тоже запускается, только молчит.

use super::{Mixer, RATE, SAMPLES};
use std::ffi::{c_char, c_int, c_long, c_void, CStr};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// Запас звука в карте: больше куска, но на слух без задержки.
const LATENCY_MS: u32 = 80;

extern "C" {
    fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}
const RTLD_NOW: c_int = 2;

/// Библиотека остаётся открытой до конца игры.
fn library(name: &CStr) -> Option<*mut c_void> {
    // SAFETY: строка заканчивается нулём; это системная библиотека звука.
    let library = unsafe { dlopen(name.as_ptr(), RTLD_NOW) };
    (!library.is_null()).then_some(library)
}

/// Функция из библиотеки.
///
/// # Safety
/// `F` должен быть указателем на функцию с той же сигнатурой, что в библиотеке.
unsafe fn symbol<F: Copy>(library: *mut c_void, name: &CStr) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<*mut c_void>()) };
    let found = dlsym(library, name.as_ptr());
    (!found.is_null()).then(|| std::mem::transmute_copy(&found))
}

#[repr(C)]
struct Spec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct Queue {
    max: u32,
    target: u32,
    before_start: u32,
    request: u32,
    record: u32,
}

type PulseNew = unsafe extern "C" fn(
    server: *const c_char,
    name: *const c_char,
    direction: c_int,
    device: *const c_char,
    stream: *const c_char,
    spec: *const Spec,
    map: *const c_void,
    queue: *const Queue,
    error: *mut c_int,
) -> *mut c_void;
type PulseWrite = unsafe extern "C" fn(*mut c_void, *const c_void, usize, *mut c_int) -> c_int;
type PulseFlush = unsafe extern "C" fn(*mut c_void, *mut c_int) -> c_int;
type PulseFree = unsafe extern "C" fn(*mut c_void);

type AlsaOpen = unsafe extern "C" fn(*mut *mut c_void, *const c_char, c_int, c_int) -> c_int;
type AlsaParams = unsafe extern "C" fn(*mut c_void, c_int, c_int, u32, u32, c_int, u32) -> c_int;
type AlsaWrite = unsafe extern "C" fn(*mut c_void, *const c_void, usize) -> c_long;
type AlsaRecover = unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int;
type AlsaEnd = unsafe extern "C" fn(*mut c_void) -> c_int;
type AlsaHandler = unsafe extern "C" fn(*const c_char, c_int, *const c_char, c_int, *const c_char);
type AlsaSetHandler = unsafe extern "C" fn(Option<AlsaHandler>) -> c_int;

pub enum Device {
    Pulse {
        stream: *mut c_void,
        write: PulseWrite,
        flush: PulseFlush,
        free: PulseFree,
    },
    Alsa {
        pcm: *mut c_void,
        write: AlsaWrite,
        recover: AlsaRecover,
        drop: AlsaEnd,
        close: AlsaEnd,
    },
}

// SAFETY: устройством владеет один поток, обе библиотеки к потоку не привязаны.
unsafe impl Send for Device {}

/// None: ни звукового сервера, ни карты.
pub fn open() -> Option<Device> {
    pulse().or_else(alsa)
}

fn pulse() -> Option<Device> {
    const PLAYBACK: c_int = 1;
    const S16LE: c_int = 3;
    const AUTO: u32 = u32::MAX;
    let spec = Spec {
        format: S16LE,
        rate: RATE,
        channels: 2,
    };
    let queue = Queue {
        max: AUTO,
        target: RATE * 4 / 1000 * LATENCY_MS,
        before_start: AUTO,
        request: AUTO,
        record: AUTO,
    };
    let library = library(c"libpulse-simple.so.0")?;
    // SAFETY: сигнатуры и структуры повторяют pulse/simple.h, указатели живут до конца вызова.
    unsafe {
        let new: PulseNew = symbol(library, c"pa_simple_new")?;
        let (write, flush, free) = (
            symbol(library, c"pa_simple_write")?,
            symbol(library, c"pa_simple_flush")?,
            symbol(library, c"pa_simple_free")?,
        );
        let stream = new(
            null(),
            c"moonfleet".as_ptr(),
            PLAYBACK,
            null(),
            c"game".as_ptr(),
            &spec,
            null(),
            &queue,
            null_mut(),
        );
        // Устройство создаём только с настоящим потоком: при удалении оно его закрывает.
        if stream.is_null() {
            return None;
        }
        Some(Device::Pulse {
            stream,
            write,
            flush,
            free,
        })
    }
}

/// ALSA пишет об ошибках прямо в терминал, поверх игры. Лишние аргументы вызова
/// (он с переменным их числом) нам не нужны.
unsafe extern "C" fn quiet(
    _file: *const c_char,
    _line: c_int,
    _function: *const c_char,
    _error: c_int,
    _format: *const c_char,
) {
}

fn alsa() -> Option<Device> {
    const PLAYBACK: c_int = 0;
    const S16LE: c_int = 2;
    const INTERLEAVED: c_int = 3;
    let library = library(c"libasound.so.2")?;
    // SAFETY: сигнатуры повторяют alsa/pcm.h и alsa/error.h, указатели живут до конца вызова.
    unsafe {
        let hush: AlsaSetHandler = symbol(library, c"snd_lib_error_set_handler")?;
        let open: AlsaOpen = symbol(library, c"snd_pcm_open")?;
        let params: AlsaParams = symbol(library, c"snd_pcm_set_params")?;
        let close: AlsaEnd = symbol(library, c"snd_pcm_close")?;
        let (write, recover, drop) = (
            symbol(library, c"snd_pcm_writei")?,
            symbol(library, c"snd_pcm_recover")?,
            symbol(library, c"snd_pcm_drop")?,
        );
        hush(Some(quiet));
        let mut pcm = null_mut();
        if open(&mut pcm, c"default".as_ptr(), PLAYBACK, 0) < 0 {
            return None;
        }
        if params(pcm, S16LE, INTERLEAVED, 2, RATE, 1, LATENCY_MS * 1000) < 0 {
            close(pcm);
            return None;
        }
        Some(Device::Alsa {
            pcm,
            write,
            recover,
            drop,
            close,
        })
    }
}

impl Device {
    /// Ждёт места в очереди и отдаёт кусок. false: устройство пропало.
    fn write(&self, samples: &[i16]) -> bool {
        let data = samples.as_ptr().cast::<c_void>();
        // SAFETY: устройство открыто до `drop`, длина передана в тех единицах, которых ждут:
        // PulseAudio в байтах, ALSA в парах отсчётов.
        unsafe {
            match *self {
                Device::Pulse { stream, write, .. } => {
                    write(stream, data, size_of_val(samples), null_mut()) >= 0
                }
                Device::Alsa {
                    pcm,
                    write,
                    recover,
                    ..
                } => {
                    let done = write(pcm, data, samples.len() / 2);
                    done >= 0 || recover(pcm, done as c_int, 1) >= 0
                }
            }
        }
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: закрываем один раз, после этого устройством никто не пользуется.
        unsafe {
            match *self {
                Device::Pulse {
                    stream,
                    flush,
                    free,
                    ..
                } => {
                    flush(stream, null_mut());
                    free(stream);
                }
                Device::Alsa {
                    pcm, drop, close, ..
                } => {
                    drop(pcm);
                    close(pcm);
                }
            }
        }
    }
}

/// Подливает звук, пока не попросят остановиться. Пропавшее устройство (перезапуск
/// звукового сервера, вынутые наушники) раз в секунду открывает снова.
pub fn pump(device: Device, mixer: &Mutex<Mixer>, stop: &AtomicBool) {
    let mut device = Some(device);
    let mut samples = [0i16; SAMPLES];
    let mut rest = 0;
    while !stop.load(Ordering::Relaxed) {
        if let Some(open) = &device {
            mixer
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .render(&mut samples);
            if !open.write(&samples) {
                device = None;
                rest = 50;
            }
        } else if rest == 0 {
            device = open();
            rest = 50;
        } else {
            rest -= 1;
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(test)]
mod tests {
    /// Без звука игра должна молчать, а не падать. На машине сборки карты может и не быть.
    #[test]
    fn opens_or_stays_silent() {
        drop(super::open());
        drop(super::alsa());
    }
}
