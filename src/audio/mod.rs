use std::sync::mpsc::{self, Sender};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioMode {
    Chime,
    Voice,
    Muted,
}

impl AudioMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Chime => "Сигнал",
            Self::Voice => "Голос",
            Self::Muted => "Тихо",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Chime => Self::Voice,
            Self::Voice => Self::Muted,
            Self::Muted => Self::Chime,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceVerbosity {
    Quiet,
    Normal,
    Detailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceNarrator {
    Vasiliy,
    Irina,
    Anime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueTone {
    Info,
    Timing,
    Warning,
}

enum AudioCmd {
    PlayChime(CueTone),
    Speak(String, CueTone),
    ConfigureTts {
        rate: i32,
        volume: i32,
        female: bool,
    },
}

/// Non-blocking audio dispatcher for gentle WAV chimes and Windows SAPI voice speech.
pub struct AudioEngine {
    tx: Sender<AudioCmd>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        std::thread::spawn(move || worker_loop(rx));
        Self { tx }
    }

    pub fn update_voice_config(&self, rate_pct: i32, volume_pct: i32, narrator: VoiceNarrator) {
        let base_rate = ((rate_pct - 100) as f32 / 10.0).round() as i32;
        let rate = match narrator {
            VoiceNarrator::Anime => (base_rate + 2).clamp(-10, 10),
            _ => base_rate.clamp(-10, 10),
        };
        let volume = volume_pct.clamp(0, 100);
        let female = narrator != VoiceNarrator::Vasiliy;
        let _ = self.tx.send(AudioCmd::ConfigureTts {
            rate,
            volume,
            female,
        });
    }

    pub fn speak_sample(&self, narrator: VoiceNarrator, rate_pct: i32, volume_pct: i32) {
        self.update_voice_config(rate_pct, volume_pct, narrator);
        let line = match narrator {
            VoiceNarrator::Vasiliy => "Василий на связи. Следи за рунами и крипами.",
            VoiceNarrator::Irina => "Ирина на связи. Подскажу все тайминги матча.",
            VoiceNarrator::Anime => "Вперёд к победе! Пора забирать карту.",
        };
        let _ = self.tx.send(AudioCmd::Speak(line.to_string(), CueTone::Info));
    }

    pub fn notify(&self, mode: AudioMode, tone: CueTone, text: &str) {
        match mode {
            AudioMode::Muted => {}
            AudioMode::Chime => {
                let _ = self.tx.send(AudioCmd::PlayChime(tone));
            }
            AudioMode::Voice => {
                let _ = self.tx.send(AudioCmd::Speak(text.to_string(), tone));
            }
        }
    }
}

fn worker_loop(rx: mpsc::Receiver<AudioCmd>) {
    let info_wav = build_chime_wav(&[(587.33, 0.14, 0.22), (880.0, 0.22, 0.18)]);
    let timing_wav = build_chime_wav(&[(523.25, 0.13, 0.20), (659.25, 0.14, 0.20), (783.99, 0.24, 0.18)]);
    let warn_wav = build_chime_wav(&[(440.0, 0.14, 0.24), (349.23, 0.26, 0.24)]);

    #[cfg(windows)]
    let mut tts: Option<WindowsTtsPipe> = None;

    for cmd in rx {
        match cmd {
            AudioCmd::PlayChime(tone) => {
                let buf = match tone {
                    CueTone::Info => &info_wav,
                    CueTone::Timing => &timing_wav,
                    CueTone::Warning => &warn_wav,
                };
                play_wav_memory(buf);
            }
            AudioCmd::ConfigureTts {
                rate,
                volume,
                female,
            } => {
                #[cfg(windows)]
                {
                    if tts.is_none() {
                        tts = WindowsTtsPipe::spawn().ok();
                    }
                    if let Some(ref mut engine) = tts {
                        let gender = if female { "Female" } else { "Male" };
                        let _ = engine.send_raw(&format!("__CFG__:{rate}:{volume}:{gender}"));
                    }
                }
                #[cfg(not(windows))]
                let _ = (rate, volume, female);
            }
            AudioCmd::Speak(text, tone) => {
                #[cfg(windows)]
                {
                    if tts.is_none() {
                        tts = WindowsTtsPipe::spawn().ok();
                    }
                    let spoken = tts
                        .as_mut()
                        .map(|engine| engine.speak(&text))
                        .unwrap_or(false);
                    if !spoken {
                        tts = None;
                        let buf = match tone {
                            CueTone::Info => &info_wav,
                            CueTone::Timing => &timing_wav,
                            CueTone::Warning => &warn_wav,
                        };
                        play_wav_memory(buf);
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = (text, tone);
                }
            }
        }
    }
}

/// Synthesizes a smooth 16-bit PCM WAV buffer in memory with soft exponential decay.
fn build_chime_wav(notes: &[(f32, f32, f32)]) -> Vec<u8> {
    const SAMPLE_RATE: u32 = 22050;
    let mut samples: Vec<i16> = Vec::new();

    for &(freq, duration_sec, amplitude) in notes {
        let count = (SAMPLE_RATE as f32 * duration_sec) as usize;
        for i in 0..count {
            let t = i as f32 / SAMPLE_RATE as f32;
            let attack = (t / 0.012).min(1.0);
            let decay = (-t * 7.5).exp();
            let fundamental = (2.0 * std::f32::consts::PI * freq * t).sin();
            let overtone = 0.25 * (2.0 * std::f32::consts::PI * freq * 2.0 * t).sin();
            let sample = (fundamental + overtone) * attack * decay * amplitude;
            samples.push((sample.clamp(-0.95, 0.95) * i16::MAX as f32) as i16);
        }
    }

    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36 + data_bytes;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM header size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for s in samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

#[cfg(windows)]
fn play_wav_memory(wav: &[u8]) {
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn PlaySoundW(psz_sound: *const u8, hmod: isize, fdw_sound: u32) -> i32;
    }
    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;

    // Wait briefly so PlaySoundW does not drop the buffer before reading async header,
    // or play synchronously inside the dedicated audio worker thread.
    let _ = unsafe { PlaySoundW(wav.as_ptr(), 0, SND_MEMORY | SND_NODEFAULT) };
    let _ = SND_ASYNC;
}

#[cfg(not(windows))]
fn play_wav_memory(_wav: &[u8]) {}

#[cfg(windows)]
struct WindowsTtsPipe {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
}

#[cfg(windows)]
impl WindowsTtsPipe {
    fn spawn() -> Result<Self, std::io::Error> {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let ps_script = concat!(
            "[Console]::InputEncoding = [System.Text.Encoding]::UTF8; ",
            "Add-Type -AssemblyName System.Speech; ",
            "$s = New-Object System.Speech.Synthesis.SpeechSynthesizer; ",
            "$s.Rate = 1; ",
            "$s.Volume = 80; ",
            "while (($line = [Console]::In.ReadLine()) -ne $null) { ",
            "  if ($line.StartsWith('__CFG__:')) { ",
            "    $p = $line.Split(':'); ",
            "    if ($p.Length -ge 4) { ",
            "      try { $s.Rate = [int]$p[1]; $s.Volume = [int]$p[2]; ",
            "        if ($p[3] -eq 'Female') { $s.SelectVoiceByHints([System.Speech.Synthesis.VoiceGender]::Female) } ",
            "        else { $s.SelectVoiceByHints([System.Speech.Synthesis.VoiceGender]::Male) } ",
            "      } catch {} ",
            "    } ",
            "  } elseif ($line.Trim().Length -gt 0) { $s.SpeakAsyncCancelAll(); $s.SpeakAsync($line) | Out-Null } ",
            "}"
        );

        let mut child = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", ps_script])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "no stdin"))?;

        Ok(Self { child, stdin })
    }

    fn speak(&mut self, text: &str) -> bool {
        let clean = text.replace(['\r', '\n'], " ");
        self.send_raw(&clean)
    }

    fn send_raw(&mut self, line: &str) -> bool {
        use std::io::Write;
        if let Ok(Some(_)) = self.child.try_wait() {
            return false;
        }
        writeln!(self.stdin, "{line}").is_ok() && self.stdin.flush().is_ok()
    }
}

#[cfg(windows)]
impl Drop for WindowsTtsPipe {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}
