//! Writes every specimen side by side as a PPM image, to look at them outside the prototypes.
use std::io::Write as _;

use modan3_demo::{PICTURE, Study};

fn main() {
    let path = std::env::args().nth(1).expect("the file to write");
    let study = Study::new();
    let [w, h] = PICTURE.map(|v| v / 5);
    let across = 12;
    let start = std::time::Instant::now();
    let mut sheet = vec![0; across * w * study.entries.len().div_ceil(across) * h * 3];
    for (i, entry) in study.entries.iter().enumerate() {
        let picture = entry.form.scaled(0.2).picture([w, h]);
        for (k, pixel) in picture.as_chunks::<4>().0.iter().enumerate() {
            let x = i % across * w + k % w;
            let y = i / across * h + k / w;
            let at = 3 * (y * across * w + x);
            sheet[at..at + 3].copy_from_slice(&pixel[..3]);
        }
    }
    println!("{} pictures in {:?}", study.entries.len(), start.elapsed());
    let mut file = std::fs::File::create(path).expect("a writable path");
    let rows = sheet.len() / (3 * across * w);
    writeln!(file, "P6 {} {rows} 255", across * w).expect("written");
    file.write_all(&sheet).expect("written");
}
