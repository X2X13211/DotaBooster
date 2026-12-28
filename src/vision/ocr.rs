use crate::coach::heroes::ALL_HEROES;
use super::CapturedRgba;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct OcrLine {
    pub y_norm: f32,
    pub text: String,
}

#[cfg(windows)]
mod win_ocr {
    use super::OcrLine;
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
    use std::sync::{Mutex, OnceLock};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    struct PersistentOcr {
        child: Child,
        stdin: ChildStdin,
        stdout: BufReader<ChildStdout>,
    }

    impl PersistentOcr {
        fn spawn() -> Option<Self> {
            let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
[Console]::InputEncoding = [System.Text.Encoding]::UTF8
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.SoftwareBitmap, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Storage.StorageFile, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Globalization.Language, Windows.Globalization, ContentType=WindowsRuntime]
$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -match 'IAsyncOperation'
})[0]
$engEn = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage([Windows.Globalization.Language]::new('en-US'))
if (-not $engEn) { $engEn = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages() }
$engRu = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage([Windows.Globalization.Language]::new('ru'))
while ($true) {
    $path = [Console]::In.ReadLine()
    if ($null -eq $path -or $path -eq 'EXIT') { break }
    if (-not (Test-Path $path) -or -not $engEn) {
        [Console]::Out.WriteLine('DONE')
        [Console]::Out.Flush()
        continue
    }
    try {
        $f = $asTask.MakeGenericMethod([Windows.Storage.StorageFile]).Invoke($null, @([Windows.Storage.StorageFile]::GetFileFromPathAsync($path))).Result
        $s = $asTask.MakeGenericMethod([Windows.Storage.Streams.IRandomAccessStream]).Invoke($null, @($f.OpenAsync([Windows.Storage.FileAccessMode]::Read))).Result
        $d = $asTask.MakeGenericMethod([Windows.Graphics.Imaging.BitmapDecoder]).Invoke($null, @([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($s))).Result
        $sb = $asTask.MakeGenericMethod([Windows.Graphics.Imaging.SoftwareBitmap]).Invoke($null, @($d.GetSoftwareBitmapAsync())).Result
        $res = $asTask.MakeGenericMethod([Windows.Media.Ocr.OcrResult]).Invoke($null, @($engEn.RecognizeAsync($sb))).Result
        foreach ($ln in $res.Lines) {
            $y = 0
            if ($ln.Words.Count -gt 0) { $y = [int][Math]::Round($ln.Words[0].BoundingRect.Y) }
            [Console]::Out.WriteLine("LINE|$y|$($ln.Text)")
        }
        if ($engRu) {
            $resRu = $asTask.MakeGenericMethod([Windows.Media.Ocr.OcrResult]).Invoke($null, @($engRu.RecognizeAsync($sb))).Result
            foreach ($ln in $resRu.Lines) {
                $t = $ln.Text
                if ($t -match '[а-яА-ЯёЁ]') {
                    $y = 0
                    if ($ln.Words.Count -gt 0) { $y = [int][Math]::Round($ln.Words[0].BoundingRect.Y) }
                    [Console]::Out.WriteLine("LINE|$y|$t")
                }
            }
        }
        $s.Dispose()
    } catch {}
    [Console]::Out.WriteLine('DONE')
    [Console]::Out.Flush()
}
"#;
            let mut child = Command::new("powershell")
                .args([
                    "-NoLogo",
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    script,
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .ok()?;

            let stdin = child.stdin.take()?;
            let stdout = BufReader::new(child.stdout.take()?);
            Some(Self {
                child,
                stdin,
                stdout,
            })
        }

        fn recognize(&mut self, img_path: &Path, img_h: usize) -> Option<Vec<OcrLine>> {
            let line = format!("{}\n", img_path.display());
            self.stdin.write_all(line.as_bytes()).ok()?;
            self.stdin.flush().ok()?;

            let mut out = Vec::new();
            let mut buf = String::new();
            let h_f = img_h.max(1) as f32;
            loop {
                buf.clear();
                let n = self.stdout.read_line(&mut buf).ok()?;
                if n == 0 {
                    return None;
                }
                let trimmed = buf.trim_end_matches(&['\r', '\n'][..]);
                if trimmed == "DONE" {
                    break;
                }
                if let Some(rest) = trimmed.strip_prefix("LINE|") {
                    if let Some((y_str, text)) = rest.split_once('|') {
                        let y_px: f32 = y_str.parse().unwrap_or(0.0);
                        let clean = text.trim();
                        if !clean.is_empty() {
                            out.push(OcrLine {
                                y_norm: (y_px / h_f).clamp(0.0, 1.0),
                                text: clean.to_string(),
                            });
                        }
                    }
                }
            }
            Some(out)
        }
    }

    impl Drop for PersistentOcr {
        fn drop(&mut self) {
            let _ = self.stdin.write_all(b"EXIT\n");
            let _ = self.stdin.flush();
            let _ = self.child.kill();
        }
    }

    static OCR_WORKER: OnceLock<Mutex<Option<PersistentOcr>>> = OnceLock::new();

    pub fn run_ocr_on_png(path: &PathBuf, scaled_h: usize) -> Vec<OcrLine> {
        let lock = OCR_WORKER.get_or_init(|| Mutex::new(None));
        let Ok(mut guard) = lock.lock() else {
            return Vec::new();
        };
        if guard.is_none() {
            *guard = PersistentOcr::spawn();
        }
        if let Some(worker) = guard.as_mut() {
            if let Some(lines) = worker.recognize(path, scaled_h) {
                return lines;
            }
        }
        // Respawn once if pipe closed
        *guard = PersistentOcr::spawn();
        guard
            .as_mut()
            .and_then(|w| w.recognize(path, scaled_h))
            .unwrap_or_default()
    }
}

#[cfg(not(windows))]
mod win_ocr {
    use super::OcrLine;
    use std::path::PathBuf;
    pub fn run_ocr_on_png(_path: &PathBuf, _scaled_h: usize) -> Vec<OcrLine> {
        Vec::new()
    }
}

fn ocr_temp_png_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("DotaBuster").join("logs").join("ocr_crop.png")
}

/// Upscales a small HUD crop 2x with contrast sharpening and runs native Windows OCR.
pub fn recognize_scoreboard_crop(frame: &CapturedRgba) -> Vec<OcrLine> {
    if frame.w < 16 || frame.h < 16 {
        return Vec::new();
    }
    let scale = 2usize;
    let out_w = frame.w * scale;
    let out_h = frame.h * scale;
    let mut rgb = Vec::with_capacity(out_w * out_h * 3);

    for dy in 0..out_h {
        let sy = dy / scale;
        for dx in 0..out_w {
            let sx = dx / scale;
            let i = (sy * frame.w + sx) * 4;
            // Emphasize bright white/light-gray HUD text on dark panels
            let luma = (0.299 * frame.rgba[i] as f32
                + 0.587 * frame.rgba[i + 1] as f32
                + 0.114 * frame.rgba[i + 2] as f32) as i32;
            let boosted = if luma > 105 {
                ((luma - 80) * 255 / 175).clamp(0, 255) as u8
            } else {
                (luma / 3).clamp(0, 255) as u8
            };
            rgb.push(boosted);
            rgb.push(boosted);
            rgb.push(boosted);
        }
    }

    let path = ocr_temp_png_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Some(img) = image::RgbImage::from_raw(out_w as u32, out_h as u32, rgb) else {
        return Vec::new();
    };
    if img
        .save_with_format(&path, image::ImageFormat::Png)
        .is_err()
    {
        return Vec::new();
    }

    win_ocr::run_ocr_on_png(&path, out_h)
}

fn normalize_ocr_tokens(raw: &str) -> String {
    raw.to_lowercase()
        .replace('\'', "")
        .replace('&', " ")
        .replace('-', " ")
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn fix_ocr_digit_homoglyphs(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '0' => 'o',
            '1' => 'l',
            '5' => 's',
            _ => c,
        })
        .collect()
}

fn edit_distance_leq_one(a: &str, b: &str) -> bool {
    let ab: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    if ab.len().abs_diff(bb.len()) > 1 {
        return false;
    }
    if ab.len() == bb.len() {
        return ab.iter().zip(bb.iter()).filter(|(x, y)| x != y).count() <= 1;
    }
    let (shorter, longer) = if ab.len() < bb.len() {
        (&ab, &bb)
    } else {
        (&bb, &ab)
    };
    let (mut i, mut j, mut diffs) = (0, 0, 0);
    while i < shorter.len() && j < longer.len() {
        if shorter[i] == longer[j] {
            i += 1;
            j += 1;
        } else {
            diffs += 1;
            if diffs > 1 {
                return false;
            }
            j += 1;
        }
    }
    true
}

/// Strips level prefixes (`LVL 14`, `14 УР.`, `LV. 8`) and matches exact Dota 2 hero names.
/// Deliberately avoids short 2-3 letter clan/player tags (`am`, `sf`, `bb`) to prevent false triggers.
pub fn match_hero_in_ocr_line(raw_line: &str) -> Option<&'static str> {
    let cleaned = normalize_ocr_tokens(raw_line);
    if cleaned.len() < 2 {
        return None;
    }
    // Strip leading level words/numbers
    let words: Vec<&str> = cleaned
        .split_whitespace()
        .skip_while(|w| {
            w.chars().all(|c| c.is_ascii_digit())
                || matches!(*w, "lv" | "lvl" | "level" | "ур" | "ур." | "уровень")
        })
        .collect();
    if words.is_empty() {
        return None;
    }
    let candidate = words.join(" ");
    let candidate_homo = fix_ocr_digit_homoglyphs(&candidate);

    // First pass: exact whole-phrase or full hero name contained in line
    let mut best: Option<(&'static str, usize)> = None;
    for hero in ALL_HEROES {
        let h_name = normalize_ocr_tokens(hero.name);
        let h_key = hero.key.replace('_', " ");

        let exact_short = matches!(h_name.as_str(), "io" | "axe" | "bex")
            && (words.contains(&h_name.as_str()) || words.contains(&h_key.as_str()));

        let matched_len = if hero.key == "bex"
            && (candidate.contains("bex bogg") || candidate.contains("бекс и богг"))
        {
            Some(10)
        } else if exact_short {
            Some(h_name.len())
        } else if h_name.len() >= 4
            && (candidate == h_name
                || candidate_homo == h_name
                || candidate.contains(&h_name)
                || candidate_homo.contains(&h_name))
        {
            Some(h_name.len())
        } else if h_key.len() >= 5
            && (candidate == h_key || candidate.contains(&h_key))
        {
            Some(h_key.len())
        } else {
            let mut alias_hit = None;
            for al in hero.aliases.split_whitespace() {
                let al_norm = normalize_ocr_tokens(al);
                let is_cyrillic = al_norm.chars().any(|c| ('а'..='я').contains(&c) || c == 'ё');
                let min_len = if is_cyrillic { 4 } else { 5 };
                if al_norm.chars().count() >= min_len
                    && (candidate == al_norm || words.iter().any(|w| *w == al_norm))
                {
                    alias_hit = Some(al_norm.chars().count());
                    break;
                }
            }
            alias_hit
        };

        if let Some(len) = matched_len {
            if best.map(|(_, bl)| len > bl).unwrap_or(true) {
                best = Some((hero.key, len));
            }
        }
    }
    if let Some((k, _)) = best {
        return Some(k);
    }

    // Second pass: fuzzy 1-char OCR typo tolerance on hero names >= 7 chars
    for hero in ALL_HEROES {
        let h_name = normalize_ocr_tokens(hero.name);
        if h_name.len() < 7 {
            continue;
        }
        if edit_distance_leq_one(&candidate_homo, &h_name) {
            return Some(hero.key);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_english_russian_and_ocr_glitched_hero_names_without_short_tag_false_positives() {
        assert_eq!(match_hero_in_ocr_line("Lv 18 Storm Spirit"), Some("storm_spirit"));
        assert_eq!(match_hero_in_ocr_line("14 ур. Ogre Magi"), Some("ogre_magi"));
        assert_eq!(match_hero_in_ocr_line("St0rm Spirlt"), Some("storm_spirit"));
        assert_eq!(match_hero_in_ocr_line("Shadow Shaman"), Some("shadow_shaman"));
        assert_eq!(match_hero_in_ocr_line("Lv 9 Io"), Some("wisp"));
        assert_eq!(match_hero_in_ocr_line("Пудж"), Some("pudge"));
        assert_eq!(match_hero_in_ocr_line("Lv 12 Bex & Bogg"), Some("bex"));
        assert_eq!(match_hero_in_ocr_line("Bex&Bogg"), Some("bex"));
        assert_eq!(match_hero_in_ocr_line("Бекс"), Some("bex"));
        assert_eq!(match_hero_in_ocr_line("Largo"), Some("largo"));
        // Steam clan/nicknames containing "am" or "sf" must NOT match heroes!
        assert_eq!(match_hero_in_ocr_line("[AM] ProGamer228"), None);
        assert_eq!(match_hero_in_ocr_line("SF_Player99"), None);
    }
}
