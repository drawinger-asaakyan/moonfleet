//! Проверяет, что игра читает музыку: длина и громкость каждого файла из папки.
//! `cargo run --release --example tracks -- music`
use moonfleet::music::measure;
use std::time::Instant;

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "music".into());
    let mut files: Vec<_> = (std::fs::read_dir(dir).expect("папка").flatten())
        .map(|f| f.path())
        .collect();
    files.sort();
    for file in files {
        let start = Instant::now();
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        match measure(&file) {
            Some((seconds, mean, peak)) => println!(
                "{name}: {seconds:.1} с, средняя {:.1} дБ, пик {peak:.2}, прочитан за {:.1} с",
                20.0 * mean.log10(),
                start.elapsed().as_secs_f64()
            ),
            None => println!("{name}: не читается"),
        }
    }
}
